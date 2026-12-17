use super::*;
use crate::TargetProfile;
use crate::ast::{Expression, ForEachBinding, ForEachSource, Statement};
use crate::diagnostic::Span;

const MODULE_ROOT: &str = "import support;\nfn main() {}\n";
const COMMA: &str = "expected `;` after the expression statement, found `,`";
const LET: &str = "expected a variable name after `let`, found `=`";
const STEP: &str = "`step` is only allowed after an integer range";

fn pattern_header(statement: &Statement) -> (Span, &Expression) {
    let Statement::ForEach {
        header,
        binding: ForEachBinding::Pattern(_),
        source,
        ..
    } = statement
    else {
        panic!("expected a provisional pattern, got {statement:?}");
    };
    let ForEachSource::Array { expression } = source.as_ref() else {
        panic!("expected an expression source, got {source:?}");
    };
    (*header, expression)
}

#[test]
fn iterator_syntax_single_pass_keeps_candidates_across_recovery() {
    let source = concat!(
        "fn dropped() { for (a, b) in first { let = ; } }\n",
        "fn kept() { for (c, d) in second {} }",
    );
    let input = CompileInput {
        source_name: "main.cyt",
        source,
    };
    let pass = parse_single(&input, &Replays::new(), TargetProfile::Hosted);
    let [dropped, kept] = pass.candidates.as_slice() else {
        panic!("{:?}", pass.candidates);
    };
    assert_eq!(dropped.file, "main.cyt");
    assert_eq!(dropped.offset, source.find("for").unwrap());
    assert_eq!(kept.offset, source.rfind("for").unwrap());
    assert!(pass.bundled_std.is_none());
    assert_eq!(pass.diagnostics.len(), 1);
    let [function] = pass.loaded.program.functions.as_slice() else {
        panic!("{:?}", pass.loaded.program.functions);
    };
    assert_eq!(function.name.value, "kept");
    assert_eq!(
        pattern_header(&function.body.statements[0]).0.start,
        kept.header_start
    );
}

#[test]
fn iterator_syntax_module_pass_replays_only_the_named_file_and_offset() {
    let root = "import support; import missing;\nfn main() { let = ; }";
    let support = concat!(
        "import std;\n",
        "struct Cursor {}\n",
        "impl Cursor {\n",
        "    fn make() -> Self { return Cursor {}; }\n",
        "    fn scan() { for (a, b) in Self::make() {} }\n",
        "}\n",
        "fn dropped() { for (u, v) in [1] { let = ; } }\n",
        "fn kept(x: std.Option<i32>) {}",
    );
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    sources.add_file("support.cyt", support);
    let pass = modules::load_provisional_iterators(
        "main.cyt",
        &sources,
        &Replays::new(),
        TargetProfile::Hosted,
    );
    let [live, recovered] = pass.candidates.as_slice() else {
        panic!("{:?}", pass.candidates);
    };
    assert_eq!(live.file, "support.cyt");
    assert_eq!(recovered.file, live.file);
    assert_eq!(live.offset, support.find("for").unwrap());
    assert_eq!(recovered.offset, support.rfind("for").unwrap());
    let [_, support_file, bundled] = pass.loaded.sources.files() else {
        panic!("{:?}", pass.loaded.sources);
    };
    assert_eq!(bundled.display_path, "<cytlus:std>");
    let std_module = pass.bundled_std.unwrap().module;
    assert_eq!(std_module.0, 2);
    assert_eq!(live.header_start, support_file.base + live.offset);
    assert_eq!(recovered.header_start, support_file.base + recovered.offset);
    let user_functions: Vec<_> = pass
        .loaded
        .program
        .functions
        .iter()
        .filter(|function| function.module != std_module)
        .collect();
    let [_, scan, kept] = user_functions.as_slice() else {
        panic!("{user_functions:?}");
    };
    assert_eq!(scan.name.value, "scan");
    assert_eq!(kept.name.value, "kept");
    let (header, expr) = pattern_header(&scan.body.statements[0]);
    assert_eq!(header.start, live.header_start);
    assert!(matches!(expr, Expression::Call { function, .. }
        if matches!(function.as_ref(), Expression::AssociatedFunction { .. })));

    let replay = Replays::from([(
        live.file.clone(),
        HashMap::from([(live.offset, Replay::Legacy)]),
    )]);
    let pass =
        modules::load_provisional_iterators("main.cyt", &sources, &replay, TargetProfile::Hosted);
    assert_eq!(
        pass.candidates,
        [LocatedCandidate {
            file: recovered.file.clone(),
            ..*recovered
        }]
    );
    let compiled = crate::compile_program("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    assert_eq!(pass.loaded.sources, compiled.sources);
    assert_eq!(pass.diagnostics[..2], compiled.diagnostics[..2]);
    assert_eq!(
        pass.diagnostics[0].message,
        "module file `missing.cyt` was not found"
    );
    assert_eq!(
        pass.diagnostics[2],
        at(&compiled, true, "(a, b)", ",", COMMA)
    );
    assert_eq!(
        compiled.diagnostics[2],
        at(&compiled, true, "(u, v)", ",", COMMA)
    );
}

fn sources_for(source: &str) -> InMemoryModuleSource {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", MODULE_ROOT);
    sources.add_file("support.cyt", source);
    sources
}

fn resolve_case(
    source: &str,
    with_import: bool,
) -> Result<(LoadedProgram, Option<BundledStd>), ProgramFailure> {
    if with_import {
        resolve_modules("main.cyt", &sources_for(source), TargetProfile::Hosted)
    } else {
        resolve_single(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            TargetProfile::Hosted,
        )
    }
}

fn compile_failure(source: &str, with_import: bool, profile: TargetProfile) -> ProgramFailure {
    if with_import {
        crate::compile_program("main.cyt", &sources_for(source), profile).unwrap_err()
    } else {
        let failure = crate::compile_with_profile(
            CompileInput {
                source_name: "main.cyt",
                source,
            },
            profile,
        )
        .unwrap_err();
        let mut sources = SourceMap::new();
        sources.push(failure.source_name, source);
        ProgramFailure {
            sources,
            diagnostics: failure.diagnostics,
        }
    }
}

fn at(
    failure: &ProgramFailure,
    with_import: bool,
    marker: &str,
    token: &str,
    message: &str,
) -> Diagnostic {
    let file = &failure.sources.files()[usize::from(with_import)];
    let start = file.base + file.source.find(marker).unwrap() + marker.find(token).unwrap();
    Diagnostic::new(message, Span::new(start, start + token.len()))
}

#[test]
fn iterator_syntax_mixed_candidates_keep_the_first_classification_after_recovery() {
    const SOURCE: &str = concat!(
        "struct Cursor {}\n",
        "fn scan(cursor: &mut Cursor, array: [i32; 1]) {\n",
        "    for (a, b) in cursor {}\n",
        "    for (u, v) in array {}\n",
        "}\n",
        "fn later() { let = ; }\n",
    );
    let first_loop = "    for (a, b) in cursor {}";
    let control = SOURCE.replace(first_loop, &" ".repeat(first_loop.len()));
    for with_import in [false, true] {
        let failure = resolve_case(SOURCE, with_import).unwrap_err();
        assert_eq!(
            failure.diagnostics,
            [
                at(&failure, with_import, "(u, v)", ",", COMMA),
                at(&failure, with_import, "let =", "=", LET),
            ]
        );
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            assert_eq!(
                failure.diagnostics,
                compile_failure(SOURCE, with_import, profile).diagnostics
            );
            assert_eq!(
                failure.diagnostics,
                compile_failure(&control, with_import, profile).diagnostics
            );
        }
        assert_eq!(
            failure.diagnostics,
            resolve_case(&control, with_import).unwrap_err().diagnostics
        );
    }
}

#[test]
fn iterator_syntax_non_range_step_precedes_semantics_only_for_eligible_sources() {
    for with_import in [false, true] {
        for next in [
            "",
            "impl Cursor { fn next(c: &mut Self) -> i32 { return 0; } }\n",
        ] {
            for source in ["cursor", "array"] {
                let program = format!(
                    concat!(
                        "struct Cursor {{}}\n",
                        "{}fn scan(cursor: &mut Cursor, array: [i32; 1]) {{\n",
                        "    for (a, b) in {} step missing() {{}}\n",
                        "}}\n",
                    ),
                    next, source
                );
                let failure = resolve_case(&program, with_import).unwrap_err();
                let comma = at(&failure, with_import, "(a, b)", ",", COMMA);
                let expected = if source == "cursor" {
                    at(&failure, with_import, "step missing", "step", STEP)
                } else {
                    comma.clone()
                };
                assert_eq!(
                    failure.diagnostics.as_slice(),
                    std::slice::from_ref(&expected)
                );
                for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                    let compiled = compile_failure(&program, with_import, profile);
                    assert_eq!(
                        compiled.diagnostics.as_slice(),
                        std::slice::from_ref(&expected)
                    );
                }
            }
        }
    }
}

#[test]
fn iterator_syntax_restores_unresolved_and_unvisited_headers() {
    let source = concat!(
        "fn unresolved() { for (a, b) in absent {} }\n",
        "fn unvisited() { for (u, v) in [1] { let = ; } }\n",
    );
    for with_import in [false, true] {
        let failure = resolve_case(source, with_import).unwrap_err();
        assert_eq!(
            failure.diagnostics,
            [
                at(&failure, with_import, "(a, b)", ",", COMMA),
                at(&failure, with_import, "(u, v)", ",", COMMA),
            ]
        );
        assert_eq!(
            failure.diagnostics,
            compile_failure(source, with_import, TargetProfile::Hosted).diagnostics
        );
    }

    let source = concat!(
        "import missing;\n",
        "struct Cursor {}\n",
        "pub fn make() -> Cursor { return Cursor {}; }\n",
        "fn scan() { for (a, b) in missing.make() {} }\n",
    );
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    let failure = resolve_modules("main.cyt", &sources, TargetProfile::Hosted).unwrap_err();
    assert_eq!(
        failure.diagnostics,
        [
            at(
                &failure,
                false,
                "import missing",
                "missing",
                "module file `missing.cyt` was not found"
            ),
            at(&failure, false, "(a, b)", ",", COMMA),
        ]
    );
}

#[test]
fn iterator_syntax_returns_the_final_ast_for_semantic_analysis() {
    let scan = "fn scan(cursor: &mut Cursor) { for Pair { first: a, second: b } in cursor {} }";
    let single = format!("struct Cursor {{}}\n{scan}");
    let module = format!(
        concat!(
            "import std;\n",
            "struct Cursor {{}}\n",
            "struct Pair {{ first: i32, second: i32 }}\n",
            "impl Cursor {{ fn next(c: &mut Self) -> std.Option<Pair> {{ return std.Option::<Pair>::None(); }} }}\n",
            "{}",
        ),
        scan
    );
    for (source, with_import) in [(&single, false), (&module, true)] {
        let (mut loaded, std) = resolve_case(source, with_import).unwrap();
        assert_eq!(std.is_some(), with_import);
        let function = loaded
            .program
            .functions
            .iter()
            .find(|f| f.name.value == "scan")
            .unwrap();
        let (header, _) = pattern_header(&function.body.statements[0]);
        let (file, span) = loaded.sources.locate(header);
        assert_eq!(
            &file.source[span.start..span.end],
            "for Pair { first: a, second: b } in cursor"
        );
        let (checked, formats) = std
            .map(|std| crate::synthesize_helpers(&mut loaded, std))
            .unzip();
        let result = crate::validated::analyze_program_with_sources(
            &loaded.program,
            checked,
            None,
            Some(&loaded.sources),
            formats.as_ref(),
        );
        if with_import {
            let validated = result.unwrap();
            let (scan, _) = validated
                .defined_functions()
                .find(|(_, f)| f.name.value == "scan")
                .unwrap();
            let body = crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(scan));
            assert!(validated.iterator_foreach_at(body, header).is_some());
        } else {
            let diagnostics = result.unwrap_err();
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(
                diagnostics[0].message,
                "`Cursor` has no type function `next`"
            );
            let (file, span) = loaded.sources.locate(diagnostics[0].span);
            assert_eq!(&file.source[span.start..span.end], "cursor");
        }

        let (legacy, _) = resolve_case("fn kept() -> i32 { return 42; }", with_import).unwrap();
        assert!(crate::validated::analyze_program(&legacy.program, None, None).is_ok());
    }
}

#[test]
fn provisional_iterator_analysis_attaches_format_helpers_to_the_copy() {
    let source = r#"import io; fn scan(cursor: &mut Cursor) {
        for (a, b) in cursor { io.printf("%d", a); }
    }"#;
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let pass = modules::load_provisional_iterators(
        "main.cyt",
        &files,
        &Replays::new(),
        TargetProfile::Hosted,
    );
    assert_eq!(pass.candidates.len(), 1);
    let std = pass.bundled_std.unwrap();
    let (loaded, _, calls) = pass.prepare_for_classification(std);
    let call = r#"io.printf("%d", a)"#;
    let start = source.find(call).unwrap();
    let helper = calls
        .get(Span::new(start, start + call.len()))
        .unwrap()
        .unwrap();
    assert!(
        loaded
            .program
            .functions
            .iter()
            .any(|f| f.module == std.next_module && f.name.value == helper.name)
    );
    assert!(
        !pass
            .loaded
            .program
            .functions
            .iter()
            .any(|f| f.module == std.next_module)
    );
}
