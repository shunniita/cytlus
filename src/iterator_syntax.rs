use std::collections::{HashMap, HashSet};

use crate::diagnostic::{Diagnostic, Span};
use crate::modules::{self, BundledStd, InMemoryModuleSource, LoadedProgram, ModuleSource};
use crate::parser::iterator_for::{Candidate, CandidateKind, Replay};
use crate::semantic::{SourceClassification, classify_provisional_sources};
use crate::{
    CompileInput, Lexer, Parser, ProgramFailure, SourceMap, TargetProfile, associated_paths,
    recover_single_syntax,
};

pub(crate) type Replays = HashMap<String, HashMap<usize, Replay>>;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LocatedCandidate {
    file: String,
    offset: usize,
    header_start: usize,
    kind: CandidateKind,
}

impl LocatedCandidate {
    pub(crate) fn new(file: &str, base: usize, candidate: Candidate) -> Self {
        Self {
            file: file.to_owned(),
            offset: candidate.offset,
            header_start: base + candidate.offset,
            kind: candidate.kind,
        }
    }
}

pub(crate) struct ProvisionalSyntax {
    pub(crate) loaded: LoadedProgram,
    pub(crate) bundled_std: Option<BundledStd>,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) candidates: Vec<LocatedCandidate>,
    pub(crate) value_if_let_sites: HashSet<Span>,
}

impl ProvisionalSyntax {
    pub(crate) fn step_sites(&self) -> HashSet<usize> {
        self.candidates
            .iter()
            .filter_map(|candidate| {
                matches!(candidate.kind, CandidateKind::Pattern(Some(_)))
                    .then_some(candidate.header_start)
            })
            .collect()
    }

    fn prepare_for_classification(
        &self,
        std: BundledStd,
    ) -> (
        LoadedProgram,
        crate::checked_operations::CheckedOperations,
        crate::io_format::SharedFormats,
    ) {
        let mut loaded = LoadedProgram {
            program: self.loaded.program.clone(),
            sources: self.loaded.sources.clone(),
            bundled_io_module: self.loaded.bundled_io_module,
        };
        let (checked, formats) = crate::attach_helpers(&mut loaded, std);
        (loaded, checked, formats)
    }

    fn classify_sources(&self) -> HashMap<usize, SourceClassification> {
        let prepared = self
            .bundled_std
            .map(|std| self.prepare_for_classification(std));
        let (loaded, checked, formats) = prepared
            .as_ref()
            .map_or((&self.loaded, None, None), |(loaded, checked, formats)| {
                (loaded, Some(*checked), Some(formats))
            });
        classify_provisional_sources(
            &loaded.program,
            checked,
            &loaded.sources,
            &self.step_sites(),
            formats,
        )
    }

    fn finish(mut self) -> Result<(LoadedProgram, Option<BundledStd>), ProgramFailure> {
        let gated =
            crate::text_feature_gate::diagnostics(&self.loaded.sources, &self.value_if_let_sites);
        if !gated.is_empty() {
            self.diagnostics = gated;
        }
        if self.diagnostics.is_empty() {
            Ok((self.loaded, self.bundled_std))
        } else {
            Err(ProgramFailure {
                sources: self.loaded.sources,
                diagnostics: self.diagnostics,
            })
        }
    }
}

pub(crate) fn resolve_single(
    input: CompileInput<'_>,
    profile: TargetProfile,
) -> Result<(LoadedProgram, Option<BundledStd>), ProgramFailure> {
    resolve_syntax(|replays| parse_single(&input, replays, profile))
}

pub(crate) fn resolve_modules(
    root_path: &str,
    sources: &dyn ModuleSource,
    profile: TargetProfile,
) -> Result<(LoadedProgram, Option<BundledStd>), ProgramFailure> {
    resolve_syntax(|replays| {
        modules::load_provisional_iterators(root_path, sources, replays, profile)
    })
}

pub(crate) fn resolve_syntax(
    mut parse: impl FnMut(&Replays) -> ProvisionalSyntax,
) -> Result<(LoadedProgram, Option<BundledStd>), ProgramFailure> {
    let mut replays = Replays::new();
    loop {
        let pass = parse(&replays);
        if record_classified_candidates(&pass, &mut replays) {
            continue;
        }

        // 復元で別の候補を調べられる可能性がなくなるまで、分類表に行がない候補を保留する。
        let mut restored = false;
        for replay in replays.values_mut().flat_map(|file| file.values_mut()) {
            if *replay == Replay::Unexamined {
                *replay = Replay::Legacy;
                restored = true;
            }
        }
        if !restored {
            return pass.finish();
        }
    }
}

fn record_classified_candidates(pass: &ProvisionalSyntax, replays: &mut Replays) -> bool {
    let unexamined: Vec<_> = pass
        .candidates
        .iter()
        .filter(|candidate| {
            replays
                .get(&candidate.file)
                .and_then(|file| file.get(&candidate.offset))
                .is_none_or(|replay| *replay == Replay::Unexamined)
        })
        .collect();
    if unexamined.is_empty() {
        return false;
    }

    let classifications = pass.classify_sources();
    let mut needs_replay = false;
    for candidate in &unexamined {
        if candidate.kind == CandidateKind::Underscore
            && matches!(
                classifications.get(&candidate.header_start),
                Some(SourceClassification::Eligible(_))
            )
        {
            replays
                .entry(candidate.file.clone())
                .or_default()
                .insert(candidate.offset, Replay::Keep);
            needs_replay = true;
        }
    }
    // ワイルドカードが隠さなくなった定数で配列長が決まり、内側の反復元を型付けできることがある
    if needs_replay {
        return true;
    }

    for candidate in unexamined {
        let CandidateKind::Pattern(step) = candidate.kind else {
            continue;
        };
        let replay = match classifications.get(&candidate.header_start) {
            Some(SourceClassification::Eligible(_)) if step.is_some() => Replay::RejectStep,
            Some(SourceClassification::Eligible(_)) => Replay::Keep,
            Some(SourceClassification::Ineligible(_) | SourceClassification::Unresolved) => {
                Replay::Legacy
            }
            None => Replay::Unexamined,
        };
        replays
            .entry(candidate.file.clone())
            .or_default()
            .insert(candidate.offset, replay);
        needs_replay |= matches!(replay, Replay::RejectStep | Replay::Legacy);
    }
    needs_replay
}

fn parse_single(
    input: &CompileInput<'_>,
    replays: &Replays,
    profile: TargetProfile,
) -> ProvisionalSyntax {
    let mut parser = Parser::new(Lexer::new(input.source.to_owned()));
    let (mut program, candidates) =
        parser.parse_with_iterator_replay(0, replays.get(input.source_name));
    if !program.imports.is_empty() || modules::program_needs_bundled_std(&program) {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(input.source_name, input.source);
        return modules::load_provisional_iterators_without_local_std_check(
            input.source_name,
            &sources,
            replays,
            profile,
        );
    }
    let matches = recover_single_syntax(&program, &mut parser);
    if parser.diagnostics.is_empty() || !candidates.is_empty() {
        associated_paths::classify(&mut program, &matches);
    }
    let mut sources = SourceMap::new();
    sources.push(input.source_name, input.source);
    ProvisionalSyntax {
        loaded: LoadedProgram {
            program,
            sources,
            bundled_io_module: None,
        },
        bundled_std: None,
        diagnostics: parser.diagnostics,
        value_if_let_sites: parser.value_if_let_sites,
        candidates: candidates
            .into_iter()
            .map(|candidate| LocatedCandidate::new(input.source_name, 0, candidate))
            .collect(),
    }
}

#[cfg(test)]
mod tests;
