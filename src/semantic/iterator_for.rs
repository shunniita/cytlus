use super::*;
use crate::ast::ForEachBinding;
use crate::source_map::SourceMap;
use crate::types::{BodyId, BodyOwner, ReferenceArgument, ResolvedMatchArm, VariantId};
use typing::TypingContext;

#[derive(Clone, Copy, Default)]
pub(super) struct Checking<'a> {
    sources: Option<&'a SourceMap>,
    pub(super) formats: Option<&'a crate::io_format::SharedFormats>,
    step_sites: Option<&'a HashSet<usize>>,
    declaration_bodies: Option<&'a bodies::BodyTable>,
}

impl<'a> Checking<'a> {
    pub(super) fn new(
        sources: Option<&'a SourceMap>,
        step_sites: Option<&'a HashSet<usize>>,
        formats: Option<&'a crate::io_format::SharedFormats>,
    ) -> Self {
        Self {
            sources,
            formats,
            step_sites,
            declaration_bodies: None,
        }
    }

    pub(super) fn bundled_io(self) -> Option<ModuleId> {
        self.sources?.bundled_io_module
    }

    pub(super) fn bundled_alloc(self) -> Option<ModuleId> {
        self.sources?.bundled_alloc_module
    }

    pub(super) fn bundled_string(self) -> Option<ModuleId> {
        self.sources?.bundled_string_module
    }

    pub(super) fn bundled_array(self) -> Option<ModuleId> {
        self.sources?.bundled_array_module
    }

    pub(super) fn has_errors(self, module: ModuleId, diagnostics: &[Diagnostic]) -> bool {
        self.sources
            .and_then(|sources| sources.files().get(module.0))
            .is_some_and(|file| {
                let range = file.base..=file.base + file.source.len();
                diagnostics.iter().any(|d| range.contains(&d.span.start))
            })
    }

    pub(super) fn has_deferred_step(self, start: usize) -> bool {
        self.step_sites.is_some_and(|sites| sites.contains(&start))
    }

    pub(super) fn with_declarations(mut self, bodies: &'a bodies::BodyTable) -> Self {
        self.declaration_bodies = Some(bodies);
        self
    }

    pub(super) fn source_selection(
        self,
        (header, deferred_step): (Span, bool),
        expression: &Expression,
        ty: Option<&ResolvedType>,
        cx: &mut TypingContext<'_>,
    ) -> Option<HeaderSelection> {
        if let Some(bodies) = self.declaration_bodies {
            let mut body = cx.body();
            if let Some(instance) = cx.instance_typing {
                let owner = BodyOwner::Declaration(instance.key.declaration);
                body = match body {
                    BodyId::Function(_) => BodyId::Function(owner),
                    BodyId::Literal { site, .. } => BodyId::Literal { owner, site },
                };
            }
            return bodies.iterator_selections.get(&(body, header)).cloned();
        }
        let source = classify_source(expression, ty, cx);
        let next = match &source {
            SourceClassification::Eligible(receiver) if !deferred_step => {
                lookup_next(receiver, expression.span(), cx)
            }
            _ => None,
        };
        Some(HeaderSelection { source, next })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SourceClassification {
    Eligible(ResolvedType),
    Ineligible(ResolvedType),
    Unresolved,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct HeaderSelection {
    pub(super) source: SourceClassification,
    pub(super) next: Option<FunctionId>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Headers {
    pub(super) resolved: HashMap<Span, ResolvedHeader>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ResolvedHeader {
    pub(super) body: BodyId,
    pub(super) selected: Selected,
    pub(super) pattern: ResolvedMatchArm,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Selected {
    pub(super) next: Next,
    pub(super) receiver_type: ResolvedType,
    pub(super) receiver: Receiver,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Receiver {
    Place(ReferenceArgument),
    Owned,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Next {
    pub(super) function: FunctionId,
    pub(super) option: EnumId,
    pub(super) some: VariantId,
    pub(super) none: VariantId,
    pub(super) payload: ResolvedType,
}

impl Headers {
    pub(super) fn valid_calls<'a>(
        &'a self,
        moves: &'a moves::MoveCheck,
        diagnostics: &'a [Diagnostic],
    ) -> impl Iterator<Item = (BodyId, Span, FunctionId)> + 'a {
        self.resolved.iter().filter_map(move |(&site, header)| {
            (!moves.invalid_iterator_headers.contains(&site)
                && !diagnostics
                    .iter()
                    .any(|error| site.start <= error.span.start && error.span.end <= site.end))
            .then_some((header.body, site, header.selected.next.function))
        })
    }
}

fn classify_source(
    expression: &Expression,
    ty: Option<&ResolvedType>,
    cx: &TypingContext<'_>,
) -> SourceClassification {
    let Some(ty) = ty.filter(|ty| !ty.contains_unknown()) else {
        // A slice parameter has a resolved type even though value typing rejected its use.
        if let Expression::Identifier(name) = expression
            && let Some(ty @ ResolvedType::Slice { .. }) =
                cx.scopes.resolved_binding_type(&name.value)
            && !ty.contains_unknown()
        {
            return SourceClassification::Ineligible(ty.clone());
        }
        return SourceClassification::Unresolved;
    };
    let origin = match ty {
        ResolvedType::Struct(id) => cx.globals.struct_origins.get(id.0),
        ResolvedType::Enum(id) => cx.globals.enum_origins.get(id.0),
        _ => None,
    };
    if !cx.globals.is_owned_string(ty) && origin.is_some_and(|origin| origin.arguments.is_empty()) {
        SourceClassification::Eligible(ty.clone())
    } else {
        SourceClassification::Ineligible(ty.clone())
    }
}

pub(super) fn select_receiver(
    function: FunctionId,
    receiver_type: &ResolvedType,
    expression: &Expression,
    checking: Checking<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<Selected> {
    let next = check_next(function, receiver_type, expression.span(), checking, cx)?;
    let receiver = typing::check_iterator_receiver(expression, receiver_type, cx)?;
    Some(Selected {
        next,
        receiver_type: receiver_type.clone(),
        receiver,
    })
}

fn lookup_next(
    receiver: &ResolvedType,
    site: Span,
    cx: &mut TypingContext<'_>,
) -> Option<FunctionId> {
    let globals = cx.globals;
    let Some(&function) = globals
        .traits
        .type_functions
        .by_type
        .get(receiver)
        .and_then(|members| members.get("next"))
    else {
        let name = typing::display_type_in(receiver, globals, true);
        cx.report(format!("`{name}` has no type function `next`"), site);
        return None;
    };
    Some(function)
}

fn check_next(
    function: FunctionId,
    receiver: &ResolvedType,
    site: Span,
    checking: Checking<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<Next> {
    if !typing::check_type_function_visibility(receiver, ("next", site), function, cx) {
        return None;
    }
    let globals = cx.globals;
    let signature = &globals.signatures[function.0];
    if !matches!(&signature.params[..], [parameter]
        if parameter.ty == *receiver
            && parameter.passing == ParameterPassing::Reference(ReferenceAccess::Mutable))
    {
        cx.report(
            "iterator `next` must take exactly one `&mut Self` parameter".into(),
            site,
        );
        return None;
    }
    let returned = &signature.return_type;
    if returned.contains_unknown() {
        return None;
    }
    let option = cx
        .checked_operations
        .and_then(|checked| globals.standard_enum(returned, checked.standard_module));
    let Some((option, "Option", schema)) = option else {
        let name = cx.show(returned);
        let origin = match returned {
            ResolvedType::Enum(id) => {
                Some((&globals.enums[id.0].name, globals.enums[id.0].name_span))
            }
            ResolvedType::Struct(id) => {
                Some((&globals.structs[id.0].name, globals.structs[id.0].name_span))
            }
            _ => None,
        };
        let (required, actual) = match origin {
            Some((declared, span)) if declared == "Option" => {
                let path = checking.sources.map_or("<input>", |sources| {
                    sources.locate(span).0.display_path.as_str()
                });
                (
                    "`std.Option<T>` from `<cytlus:std>`",
                    format!("`{name}` from `{path}`"),
                )
            }
            _ => ("`std.Option<T>`", format!("`{name}`")),
        };
        cx.report(
            format!("iterator `next` must return bundled {required}, found {actual}"),
            site,
        );
        return None;
    };
    let some = schema.variant("Some")?;
    let none = schema.variant("None")?;
    let [payload] = some.payload.as_slice() else {
        return None;
    };
    (!payload.ty.contains_unknown()).then(|| Next {
        function,
        option,
        some: some.id,
        none: none.id,
        payload: payload.ty.clone(),
    })
}

pub(super) fn bind_payload(
    header: Span,
    binding: &ForEachBinding,
    selected: Option<Selected>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedHeader> {
    let pattern = binding.iterator_pattern();
    let Some(selected) = selected else {
        recover_pattern_bindings(&pattern, cx);
        return None;
    };
    let pattern = patterns::check_iterator_binding(header, &pattern, &selected.next.payload, cx)?;
    Some(ResolvedHeader {
        body: cx.body(),
        selected,
        pattern,
    })
}

pub(super) fn recover_pattern_bindings(pattern: &Pattern, cx: &mut TypingContext<'_>) {
    let mut identifiers = Vec::new();
    pattern.collect_binding_identifiers(&mut identifiers);
    let mut seen = HashSet::new();
    for identifier in identifiers {
        if seen.insert(&identifier.value) {
            typing::declare_immutable_binding(identifier, ResolvedType::Unknown, cx);
        }
    }
}

pub(crate) fn classify_provisional_sources(
    program: &Program,
    checked: Option<CheckedOperations>,
    sources: &SourceMap,
    step_sites: &HashSet<usize>,
    formats: Option<&crate::io_format::SharedFormats>,
) -> HashMap<usize, SourceClassification> {
    let preparation = const_eval::prepare_with_alloc(program, sources.bundled_alloc_module);
    let (bodies, _, _, _) = generic_types::type_declaration_bodies(
        program,
        checked,
        &preparation.facts,
        Checking::new(Some(sources), Some(step_sites), formats),
    );
    bodies
        .body_analyses
        .iterator_selections
        .into_iter()
        .map(|((_, header), selection)| (header.start, selection.source))
        .collect()
}

#[cfg(test)]
fn check_declarations(
    program: &Program,
    checked: Option<CheckedOperations>,
    sources: &SourceMap,
    step_sites: &HashSet<usize>,
    formats: Option<&crate::io_format::SharedFormats>,
) -> (AnalyzedBodies, Vec<Diagnostic>) {
    let preparation = const_eval::prepare(program);
    let (bodies, mut diagnostics, _) = generic_types::check_declaration_bodies(
        program,
        checked,
        &preparation.facts,
        Checking::new(Some(sources), Some(step_sites), formats),
    );
    diagnostics.extend(preparation.diagnostics);
    diagnostics.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
    (bodies, diagnostics)
}

#[cfg(test)]
pub(super) mod tests;
