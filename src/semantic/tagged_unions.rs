use super::evaluation::{AggregateCandidate, TypedOperand};
use super::patterns::{check_arm_pattern, check_coverage};
use super::type_names::{NameStatus, TypeName};
use super::typing::{
    Expectation, ExpressionUse, TypeResult, TypingContext, operand_type, recover_operand,
    resolve_input_type, resolve_value, type_reference_place,
};
use super::{
    Diagnostic, EnumSchema, GlobalLookup, HashSet, Identifier, ModuleId, NamedTypeResolver,
    Program, RawGlobalIndex, StructId, TypePosition, TypeSyntax, contains_non_pub_type_of,
    record_used_type, report_duplicate, resolve_type, validate_declaration_name,
};
use crate::ast::{EnumDef, Expression, MatchArm, Pattern};
use crate::diagnostic::Span;
use crate::types::{
    ConstructorSite, EnumId, ParameterPassing, ReferenceAccess, ResolvedBinding, ResolvedMatchArm,
    ResolvedMatchGuard, ResolvedPayload, ResolvedType, ResolvedVariant, VariantId,
};
pub(crate) use crate::types::{MatchMode, MatchSite};

pub(super) fn collect_enums(
    program: &Program,
    names: Vec<TypeName>,
    unindexed_types: &mut Vec<(ModuleId, TypeSyntax)>,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<EnumDef>, Vec<(ModuleId, String)>) {
    let mut definitions = Vec::new();
    let mut rejected = Vec::new();
    for (definition, name) in program.enums.iter().zip(names) {
        diagnostics.extend(name.diagnostics);
        let mut seen_variants = HashSet::new();
        for variant in &definition.variants {
            let unique = seen_variants.insert(variant.name.value.as_str());
            validate_variant_name(&variant.name, unique, diagnostics);
        }
        if name.status == NameStatus::Accepted {
            definitions.push(definition.clone());
        } else {
            unindexed_types.extend(definition.variants.iter().flat_map(|variant| {
                variant
                    .payload
                    .iter()
                    .cloned()
                    .map(|ty| (definition.module, ty))
            }));
            if name.status == NameStatus::ConstantConflict
                || (name.status == NameStatus::Rejected
                    && !rejected.contains(&(definition.module, definition.name.value.clone())))
            {
                rejected.push((definition.module, definition.name.value.clone()));
            }
        }
    }
    (definitions, rejected)
}

pub(super) fn validate_variant_name(
    name: &Identifier,
    unique: bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    validate_declaration_name(name, "variant", &HashSet::new(), unique, diagnostics);
    if !unique {
        report_duplicate(diagnostics, "variant", &name.value, name.token.span);
    }
}

pub(super) fn resolve_enums(
    raw: &RawGlobalIndex,
    declarations: &mut super::DeclarationTypes,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<EnumSchema> {
    raw.enum_definitions.iter().map(|definition| {
        let check_public = definition.public.is_some() && definition.module != ModuleId(0);
        EnumSchema {
            name: definition.name.value.clone(),
            name_span: definition.name.token.span,
            variants: definition.variants.iter().enumerate().map(|(index, variant)| ResolvedVariant {
                id: VariantId(index),
                name: variant.name.value.clone(),
                name_span: variant.name.token.span,
                payload: variant.payload.iter().map(|syntax| {
                    let ty = resolve_type(syntax, TypePosition::EnumPayload, definition.module, raw, diagnostics);
                    if check_public && let Some(id) = contains_non_pub_type_of(&ty, definition.module, raw) {
                        diagnostics.push(Diagnostic::new(
                            format!("{} `{}` is not public and cannot be used in a public declaration", id.kind(), raw.type_name(id)),
                            syntax.span(),
                        ));
                    }
                    declarations.register(syntax.span(), ty.clone());
                    ResolvedPayload { ty, span: syntax.span() }
                }).collect(),
            }).collect(),
        }
    }).collect()
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ConstructorTable {
    entries: Vec<(Span, ConstructorSite)>,
}

impl ConstructorTable {
    pub(crate) fn record(&mut self, site: Span, constructor: ConstructorSite) {
        assert!(
            self.constructor_at(site).is_none(),
            "constructor at {site:?} was recorded more than once"
        );
        self.entries.push((site, constructor));
    }

    pub(crate) fn constructor_at(&self, site: Span) -> Option<ConstructorSite> {
        self.entries
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, constructor)| *constructor)
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct MatchTable {
    entries: Vec<(Span, MatchSite)>,
    pub(crate) let_patterns: Vec<(Span, ResolvedMatchArm)>,
    pub(crate) let_else_sites: Vec<Span>,
    pub(super) coverage_diagnostics: Vec<Diagnostic>,
    pub(super) invalid_scrutinees: HashSet<Span>,
    pub(super) invalid_patterns: HashSet<Span>,
    pub(super) invalid_guards: HashSet<Span>,
}

impl MatchTable {
    pub(crate) fn record(&mut self, site: Span, matched: MatchSite) {
        assert!(
            self.match_at(site).is_none(),
            "match at {site:?} was recorded more than once"
        );
        self.entries.push((site, matched));
    }

    pub(crate) fn match_at(&self, site: Span) -> Option<&MatchSite> {
        self.entries
            .iter()
            .find(|(span, _)| *span == site)
            .map(|(_, matched)| matched)
    }

    pub(crate) fn entries(&self) -> &[(Span, MatchSite)] {
        &self.entries
    }

    pub(crate) fn record_let_pattern(&mut self, site: Span, arm: ResolvedMatchArm) {
        self.let_patterns.push((site, arm));
    }

    #[allow(dead_code)]
    pub(crate) fn let_pattern_at(&self, site: Span) -> Option<&ResolvedMatchArm> {
        self.let_patterns
            .iter()
            .find(|(span, arm)| *span == site || arm.span == site)
            .map(|(_, arm)| arm)
    }
}

pub(super) fn type_constructor(
    site: Span,
    type_name: &TypeSyntax,
    variant: &Identifier,
    arguments: &[Expression],
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let enum_id = resolve_constructor_enum(type_name, cx);
    let resolved_variant = enum_id.and_then(|id| {
        let resolved = resolve_enum_variant(id, variant, cx)?;
        let schema = &cx.globals.enums[id.0];
        if resolved.payload.len() != arguments.len() {
            cx.report(
                format!(
                    "`{}::{}` takes {} argument(s) but {} were supplied",
                    schema.name,
                    variant.value,
                    resolved.payload.len(),
                    arguments.len()
                ),
                variant.token.span,
            );
            return None;
        }
        Some(resolved)
    });

    let mut complete = resolved_variant.is_some();
    let mut typed_arguments = Vec::with_capacity(arguments.len());
    for (index, argument) in arguments.iter().enumerate() {
        let declared = resolved_variant
            .as_ref()
            .and_then(|variant| variant.payload.get(index))
            .map(|payload| &payload.ty);
        if cx.globals.source_types.concrete_check
            && (enum_id.is_none() || declared.is_some_and(ResolvedType::contains_unknown))
        {
            super::typing::check_without_array_context(argument, cx);
            complete = false;
            continue;
        }
        if declared.is_some_and(ResolvedType::contains_unknown) {
            operand_type(argument, None, cx);
            complete = false;
            continue;
        }
        let Some(actual) = operand_type(argument, declared, cx) else {
            complete = false;
            continue;
        };
        let Some(declared) = declared else {
            continue;
        };
        if actual != *declared {
            let expected = cx.show(declared);
            let found = cx.show(&actual);
            cx.report(
                format!("expected `{expected}`, found `{found}`"),
                argument.span(),
            );
            complete = false;
        } else {
            typed_arguments.push(TypedOperand {
                span: argument.span(),
                ty: actual,
            });
        }
    }

    match (enum_id, resolved_variant) {
        (Some(enum_id), Some(variant)) if complete => {
            let ty = ResolvedType::Enum(enum_id);
            cx.constructors.record(
                site,
                ConstructorSite {
                    enum_id,
                    variant_id: variant.id,
                },
            );
            cx.evaluation.aggregates.push((
                site,
                AggregateCandidate {
                    ty: ty.clone(),
                    members: typed_arguments,
                },
            ));
            TypeResult::Known(ty)
        }
        _ => TypeResult::Poisoned,
    }
}

pub(super) fn resolve_enum_variant(
    enum_id: EnumId,
    variant: &Identifier,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedVariant> {
    let schema = &cx.globals.enums[enum_id.0];
    if let Some(resolved) = schema.variant(&variant.value) {
        return Some(resolved.clone());
    }
    cx.report(
        format!("enum `{}` has no variant `{}`", schema.name, variant.value),
        variant.token.span,
    );
    None
}

fn resolve_constructor_enum(type_name: &TypeSyntax, cx: &mut TypingContext<'_>) -> Option<EnumId> {
    match resolve_type(
        type_name,
        TypePosition::ConstructorPath,
        cx.current_module,
        cx.globals,
        cx.diagnostics,
    ) {
        ResolvedType::Enum(id) => Some(id),
        ResolvedType::Unknown => None,
        ResolvedType::Struct(id) => {
            cx.report(
                format!(
                    "`{}` is a struct, not an enum",
                    cx.globals.structs[id.0].name
                ),
                type_name.span(),
            );
            None
        }
        other => {
            let name = cx.show(&other);
            cx.report(format!("`{name}` is not an enum"), type_name.span());
            None
        }
    }
}

pub(super) fn resolve_pattern_enum(
    type_name: &TypeSyntax,
    expected: Option<EnumId>,
    cx: &mut TypingContext<'_>,
) -> Option<EnumId> {
    let TypeSyntax::Named { name, module, .. } = type_name else {
        return resolve_constructor_enum(type_name, cx);
    };
    let trait_module = match module {
        Some(qualifier) => cx.globals.resolve_import(cx.current_module, qualifier),
        None => Some(cx.current_module),
    };
    if trait_module.is_some_and(|module| cx.globals.traits.named(module, name).is_some()) {
        cx.report(
            format!("trait `{name}` cannot be used in a pattern"),
            type_name.span(),
        );
        return None;
    }
    if module.is_none() && cx.globals.opaque_type_name(name, type_name.span()) {
        cx.report(
            format!("opaque type parameter `{name}` cannot name a match pattern"),
            type_name.span(),
        );
        return None;
    }
    if cx.globals.type_declarations.is_empty() {
        return resolve_constructor_enum(type_name, cx);
    }
    let target = match module {
        Some(qualifier) => {
            let Some(target) = cx.globals.resolve_import(cx.current_module, qualifier) else {
                cx.report(
                    format!("unknown module `{qualifier}`"),
                    Span::new(
                        type_name.span().start,
                        type_name.span().start + qualifier.len(),
                    ),
                );
                return None;
            };
            target
        }
        None => cx.current_module,
    };
    let Some(declaration) = cx
        .globals
        .type_declarations
        .iter()
        .find(|declaration| declaration.module == target && declaration.name == *name)
    else {
        if module.is_some() {
            cx.report(format!("undefined type name `{name}`"), type_name.span());
        } else {
            let ty = super::resolve_named(
                name,
                type_name.span(),
                TypePosition::ConstructorPath,
                cx.current_module,
                cx.globals,
                cx.diagnostics,
            );
            if ty != ResolvedType::Unknown {
                let name = cx.show(&ty);
                cx.report(format!("`{name}` is not an enum"), type_name.span());
            }
        }
        return None;
    };
    if let Some(qualifier) = module
        && !declaration.public
    {
        cx.report(
            format!(
                "{} `{}` is not public in module `{}`",
                declaration.id.kind(),
                name,
                qualifier
            ),
            type_name.span(),
        );
        return None;
    }
    if matches!(
        declaration.id,
        super::generic_types::NamedTypeDeclId::Struct(_)
    ) {
        cx.report(
            format!("`{name}` is a struct, not an enum"),
            type_name.span(),
        );
        return None;
    }
    if let Some(expected) = expected {
        if cx.globals.enum_origins[expected.0].declaration == declaration.id {
            return Some(expected);
        }
        let expected_name = cx.show(&ResolvedType::Enum(expected));
        let actual_name = module
            .as_ref()
            .map_or_else(|| name.clone(), |module| format!("{module}.{name}"));
        cx.report(
            format!("expected enum `{expected_name}`, found `{actual_name}`"),
            type_name.span(),
        );
    }
    None
}

pub(super) fn resolve_pattern_struct(
    type_name: &TypeSyntax,
    expected: StructId,
    cx: &mut TypingContext<'_>,
) -> Option<StructId> {
    let TypeSyntax::Named { name, module, .. } = type_name else {
        unreachable!("struct patterns name a declaration");
    };
    let span = type_name.span();
    let globals = cx.globals;
    if module.is_none() && globals.opaque_type_name(name, span) {
        cx.report(
            format!("opaque type parameter `{name}` cannot name a match pattern"),
            span,
        );
        return None;
    }
    let target = if let Some(module) = module {
        let Some(target) = globals.resolve_import(cx.current_module, module) else {
            cx.report(
                format!("unknown module `{module}`"),
                Span::new(span.start, span.start + module.len()),
            );
            return None;
        };
        target
    } else {
        cx.current_module
    };
    let (same_declaration, public) = if globals.type_declarations.is_empty() {
        match globals.lookup_module_struct(target, name) {
            GlobalLookup::Found(id) => (id == expected, globals.is_struct_public(id)),
            GlobalLookup::Rejected => return None,
            GlobalLookup::Missing => {
                cx.report(format!("undefined struct `{name}`"), span);
                return None;
            }
        }
    } else {
        let Some(declaration) = globals
            .type_declarations
            .iter()
            .find(|declaration| declaration.module == target && declaration.name == *name)
        else {
            cx.report(format!("undefined struct `{name}`"), span);
            return None;
        };
        (
            globals.struct_origins[expected.0].declaration == declaration.id,
            declaration.public,
        )
    };
    if let Some(module) = module
        && !public
    {
        cx.report(
            format!("struct `{name}` is not public in module `{module}`"),
            span,
        );
        return None;
    }
    if !same_declaration {
        let expected_name = cx.show(&ResolvedType::Struct(expected));
        let actual_name = module
            .as_ref()
            .map_or_else(|| name.clone(), |module| format!("{module}.{name}"));
        cx.report(
            format!("expected struct `{expected_name}`, found `{actual_name}`"),
            span,
        );
        return None;
    }
    Some(expected)
}

enum MatchSubject {
    Valid { ty: ResolvedType, mode: MatchMode },
    Invalid,
}

fn check_match_subject(scrutinee: &Expression, cx: &mut TypingContext<'_>) -> MatchSubject {
    let (ty, mode) = if let Expression::ReferenceArgument {
        token,
        access,
        place,
    } = scrutinee
    {
        if *access == ReferenceAccess::Mutable {
            recover_operand(place, cx);
            cx.report(
                "mutable reference cannot be used as an observed `match` subject; use `&place`"
                    .to_string(),
                token.span,
            );
            return MatchSubject::Invalid;
        }
        let ty =
            type_reference_place(token.span, ReferenceAccess::Shared, place, cx).map(|(ty, _)| ty);
        (ty, MatchMode::Observe)
    } else {
        let ty = resolve_input_type(scrutinee, cx);
        let observes_parameter = matches!(scrutinee, Expression::Identifier(_))
            && cx.references.place_path(scrutinee).is_some_and(|path| {
                matches!(
                    cx.references.parameter_passing_at(path.root_declaration),
                    Some(ParameterPassing::Reference(_))
                )
            });
        let mode = if observes_parameter {
            MatchMode::Observe
        } else {
            MatchMode::Owned
        };
        (ty, mode)
    };
    let site = scrutinee.span();
    if cx
        .globals
        .source_types
        .invalid_match_scrutinees
        .contains(&site)
    {
        return MatchSubject::Invalid;
    }
    let Some(ty) = ty.filter(|ty| !ty.contains_unknown()) else {
        return MatchSubject::Invalid;
    };
    if let Some(kind) = ty.first_c_int() {
        cx.matches.invalid_scrutinees.insert(site);
        cx.report(
            format!(
                "`match` cannot inspect C integer type `{}`; convert to a fixed-width integer with `as` first",
                kind.cytlus_name()
            ),
            site,
        );
        return MatchSubject::Invalid;
    }
    let error = match (&ty, mode) {
        (ResolvedType::Enum(_), _) => None,
        (
            ResolvedType::Tuple(_)
            | ResolvedType::Struct(_)
            | ResolvedType::Array { .. }
            | ResolvedType::Int { .. }
            | ResolvedType::Float(_)
            | ResolvedType::Bool
            | ResolvedType::Str,
            MatchMode::Owned,
        ) => None,
        (_, MatchMode::Observe) => Some("an observed `match` subject must be an enum"),
        _ => Some(
            "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `bool`, `str`, `f32`, or `f64`",
        ),
    };
    if let Some(error) = error {
        cx.matches.invalid_scrutinees.insert(site);
        cx.report(format!("{error}, found `{}`", cx.show(&ty)), site);
        return MatchSubject::Invalid;
    }
    record_used_type(cx.used_types, &ty);
    MatchSubject::Valid { ty, mode }
}

pub(super) struct MatchTyping {
    subject: MatchSubject,
    diagnostics_before: usize,
}

impl MatchTyping {
    pub(super) fn begin(scrutinee: &Expression, cx: &mut TypingContext<'_>) -> Self {
        let diagnostics_before = cx.diagnostics.len();
        let subject = check_match_subject(scrutinee, cx);
        Self {
            subject,
            diagnostics_before,
        }
    }

    pub(super) fn check_arm(
        &self,
        pattern: &Pattern,
        guard: Option<&Expression>,
        cx: &mut TypingContext<'_>,
    ) -> Option<ResolvedMatchArm> {
        let (ty, mode) = match &self.subject {
            MatchSubject::Valid { ty, mode } => (ty, *mode),
            MatchSubject::Invalid => (&ResolvedType::Unknown, MatchMode::Owned),
        };
        let mut arm = check_arm_pattern(pattern, ty, mode, cx);
        if let Some(guard) = guard {
            let span = guard.span();
            if cx.globals.source_types.invalid_match_guard_at(span) {
                return None;
            }
            let bindings = arm.as_ref().map_or(&[][..], |arm| arm.bindings.as_slice());
            let Some(resolved_guard) = check_guard(guard, bindings, cx) else {
                cx.matches.invalid_guards.insert(span);
                return None;
            };
            arm.as_mut()?.guard = Some(resolved_guard);
        }
        arm
    }

    pub(super) fn finish(
        self,
        match_span: Span,
        arms: Option<Vec<ResolvedMatchArm>>,
        result_type: Option<&ResolvedType>,
        cx: &mut TypingContext<'_>,
    ) -> Option<MatchSite> {
        let MatchSubject::Valid {
            ty: subject_type,
            mode,
        } = self.subject
        else {
            return None;
        };
        let arms = arms?;
        let types_checked = cx.diagnostics.len() == self.diagnostics_before;
        check_coverage(match_span, &subject_type, &arms, cx);
        let result_type = result_type.filter(|_| types_checked)?.clone();
        Some(MatchSite {
            subject_type,
            mode,
            arms,
            result_type,
        })
    }
}

fn check_guard(
    guard: &Expression,
    bindings: &[ResolvedBinding],
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedMatchGuard> {
    let before = cx.diagnostics.len();
    super::check_condition(guard, cx);
    if cx.diagnostics.len() != before {
        return None;
    }
    let span = guard.span();
    let uses: Vec<_> = cx.references.binding_uses_in(span).collect();
    let mut captures = Vec::new();
    for binding in bindings {
        let Some(&(usage, _)) = uses.iter().find(|(_, decl)| *decl == binding.declaration) else {
            continue;
        };
        if cx.move_kinds.contains_move(&binding.ty) {
            cx.report(
                "`match` guard cannot use a non-copy pattern binding".into(),
                usage,
            );
        } else {
            captures.push(binding.declaration);
        }
    }
    (cx.diagnostics.len() == before).then_some(ResolvedMatchGuard { span, captures })
}

fn report_mismatched_arms(
    expected: &ResolvedType,
    arm_results: &[(Span, Option<ResolvedType>)],
    cx: &mut TypingContext<'_>,
) -> bool {
    let mut mismatched = false;
    for (span, ty_opt) in arm_results {
        if let Some(ty) = ty_opt
            && !ty.contains_unknown()
            && ty != expected
        {
            cx.report(
                format!("expected `{}`, found `{}`", cx.show(expected), cx.show(ty)),
                *span,
            );
            mismatched = true;
        }
    }
    mismatched
}

fn unify_any_value_arms(
    expr_span: Span,
    arm_results: &[(Span, Option<ResolvedType>)],
    has_invalid_arm: bool,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let first_non_unit = arm_results.iter().find_map(|(_, ty)| {
        ty.as_ref()
            .filter(|resolved| !resolved.contains_unknown() && **resolved != ResolvedType::Unit)
    });
    let Some(expected) = first_non_unit else {
        if !has_invalid_arm
            && arm_results
                .iter()
                .all(|(_, ty)| matches!(ty, Some(ResolvedType::Unit)))
        {
            cx.report("expected a value, found `Unit`".to_string(), expr_span);
        }
        return None;
    };
    let mut rejected = has_invalid_arm;
    for (span, ty_opt) in arm_results {
        match ty_opt {
            Some(ty) if *ty == ResolvedType::Unit => {
                cx.report("expected a value, found `Unit`".to_string(), *span);
                rejected = true;
            }
            Some(ty) if !ty.contains_unknown() && ty != expected => {
                cx.report(
                    format!("expected `{}`, found `{}`", cx.show(expected), cx.show(ty)),
                    *span,
                );
                rejected = true;
            }
            _ => {}
        }
    }
    (!rejected).then(|| expected.clone())
}

fn unify_inferred_match_arms(
    expr_span: Span,
    arm_results: &[(Span, Option<ResolvedType>)],
    usage: ExpressionUse<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    let any_unknown = arm_results
        .iter()
        .any(|(_, ty_opt)| ty_opt.as_ref().is_some_and(ResolvedType::contains_unknown));
    let any_missing = arm_results.iter().any(|(_, ty_opt)| ty_opt.is_none());

    if matches!(usage, ExpressionUse::Checked(Expectation::AnyValue)) {
        return unify_any_value_arms(expr_span, arm_results, any_unknown || any_missing, cx);
    }

    let first_ty = arm_results
        .iter()
        .find_map(|(_, ty)| ty.as_ref().filter(|resolved| !resolved.contains_unknown()))?;
    let mismatched = report_mismatched_arms(first_ty, arm_results, cx);
    let expected_unknown =
        matches!(usage.expectation(), Expectation::Value(expected) if expected.contains_unknown());
    if any_unknown || any_missing || mismatched || expected_unknown {
        return None;
    }
    Some(first_ty.clone())
}

fn branch_expectation(expectation: Expectation<'_>) -> Expectation<'_> {
    match expectation {
        Expectation::Statement => Expectation::Statement,
        Expectation::Value(expected) if !expected.contains_unknown() => {
            Expectation::Value(expected)
        }
        _ => Expectation::AnyValue,
    }
}

pub(super) fn resolve_branch(
    branch: &Expression,
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    match branch_expectation(expectation) {
        Expectation::AnyValue => resolve_input_type(branch, cx),
        other => resolve_value(branch, other, cx),
    }
}

pub(super) fn unify_branch_types(
    expr_span: Span,
    results: &[(Span, Option<ResolvedType>)],
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    unify_results(expr_span, results, ExpressionUse::Checked(expectation), cx)
}

pub(super) fn unify_results(
    expr_span: Span,
    results: &[(Span, Option<ResolvedType>)],
    usage: ExpressionUse<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedType> {
    match branch_expectation(usage.expectation()) {
        Expectation::Value(expected) => {
            let any_invalid = results
                .iter()
                .any(|(_, ty)| ty.as_ref().is_none_or(ResolvedType::contains_unknown));
            let mismatched = report_mismatched_arms(expected, results, cx);
            (!any_invalid && !mismatched).then(|| expected.clone())
        }
        _ => unify_inferred_match_arms(expr_span, results, usage, cx),
    }
}

pub(super) fn type_match_expression(
    expr_span: Span,
    scrutinee: &Expression,
    arms: &[MatchArm<Box<Expression>>],
    usage: ExpressionUse<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult {
    let matched = MatchTyping::begin(scrutinee, cx);

    let mut arm_results = Vec::with_capacity(arms.len());
    let mut resolved_arms = Vec::with_capacity(arms.len());
    for arm in arms {
        cx.scopes.enter_scope();
        cx.defer_names.push_frame();
        resolved_arms.push(matched.check_arm(&arm.pattern, arm.guard.as_deref(), cx));
        let body_ty = resolve_branch(&arm.body, usage.expectation(), cx);
        arm_results.push((arm.body.span(), body_ty));
        cx.defer_names.pop_frame();
        cx.scopes.leave_scope();
    }
    let resolved_arms = resolved_arms.into_iter().collect::<Option<Vec<_>>>();

    let result = unify_results(expr_span, &arm_results, usage, cx);

    let Some(site) = matched.finish(expr_span, resolved_arms, result.as_ref(), cx) else {
        return TypeResult::Poisoned;
    };
    let ty = site.result_type.clone();
    if ty != ResolvedType::Unit {
        for arm in arms {
            if matches!(&*arm.body, Expression::ArrayLiteral { .. }) {
                cx.array_literal_values.record(arm.body.span(), ty.clone());
            }
        }
    }
    cx.matches.record(expr_span, site);
    TypeResult::Known(ty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Span;
    use crate::lexer::Lexer;
    use crate::modules::{InMemoryModuleSource, load_program};
    use crate::parser::Parser;
    use crate::semantic::{
        DeclarationTypes, GlobalLookup, ResolvedGlobals, collect_globals, resolve_globals,
    };
    use crate::types::{EnumId, NamedTypeId, ResolvedType, TypeDefinition};

    fn resolve(program: &Program) -> (ResolvedGlobals, DeclarationTypes, Vec<Diagnostic>) {
        let mut diagnostics = Vec::new();
        let raw = collect_globals(program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, _) = resolve_globals(program, &raw, &mut declarations, &mut diagnostics);
        (globals, declarations, diagnostics)
    }

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    fn checked(source: &str) -> (ResolvedGlobals, DeclarationTypes) {
        let (globals, declarations, diagnostics) = resolve(&parse(source));
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        (globals, declarations)
    }

    #[test]
    fn forward_named_types_and_payload_positions_are_resolved_in_both_orders() {
        for source in [
            "struct Holder { value: E } enum E { None, Value(Leaf, F, [bool; 2], str, f64, i32) } struct Leaf {} enum F { None }",
            "enum F { None } struct Leaf {} enum E { None, Value(Leaf, F, [bool; 2], str, f64, i32) } struct Holder { value: E }",
        ] {
            let (globals, declarations) = checked(source);
            let e = globals
                .enums
                .iter()
                .position(|schema| schema.name == "E")
                .unwrap();
            let f = globals
                .enums
                .iter()
                .position(|schema| schema.name == "F")
                .unwrap();
            assert_ne!(e, f);
            let holder = globals
                .structs
                .iter()
                .find(|schema| schema.name == "Holder")
                .unwrap();
            assert_eq!(holder.fields[0].ty, ResolvedType::Enum(EnumId(e)));
            let payload = &globals.enums[e].variants[1].payload;
            assert_eq!(globals.enums[e].variants[1].id, VariantId(1));
            assert_eq!(payload[1].ty, ResolvedType::Enum(EnumId(f)));
            for item in payload {
                assert_eq!(
                    declarations
                        .entries
                        .iter()
                        .find(|(span, _)| *span == item.span)
                        .map(|(_, ty)| ty),
                    Some(&item.ty)
                );
            }
            assert!(crate::struct_graph::build(&globals.structs, &globals.enums).is_ok());
        }
    }

    #[test]
    fn all_variant_payloads_participate_in_cycles_including_arrays_and_empty_variants() {
        for source in [
            "enum E { Value(E) }",
            "enum E { None, Value(E) }",
            "enum E { None, Value([E; 1]) }",
            "enum E { Value(F) } enum F { None, Value(E) }",
            "struct S { value: E } enum E { None, Value([S; 2]) }",
            "enum E { Value(S) } struct S { value: [E; 2] }",
        ] {
            let (globals, _) = checked(source);
            let diagnostics =
                crate::struct_graph::build(&globals.structs, &globals.enums).unwrap_err();
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert!(diagnostics[0].message.contains("infinite size"));
            assert!(
                globals
                    .enums
                    .iter()
                    .flat_map(|schema| &schema.variants)
                    .flat_map(|variant| &variant.payload)
                    .any(|payload| payload.span == diagnostics[0].span),
                "cycle must point to an enum payload: {source}: {diagnostics:?}"
            );
        }
        let source = "enum E { Empty, Payload([E; 1]) }";
        let (globals, _) = checked(source);
        let diagnostics = crate::struct_graph::build(&globals.structs, &globals.enums).unwrap_err();
        let start = source.find("[E; 1]").unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + 6));

        let source = "enum Outside { Value(S) } struct S { value: S }";
        let (globals, _) = checked(source);
        let diagnostics = crate::struct_graph::build(&globals.structs, &globals.enums).unwrap_err();
        assert_eq!(diagnostics.len(), 1);
        let start = source.find("value:").unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + 5));
    }

    #[test]
    fn complete_type_order_interleaves_enum_payload_and_struct_field_wrappers() {
        let (globals, _) = checked(
            "struct Holder { values: [E; 2] } enum E { Value([Leaf; 3]) } struct Leaf {} enum Independent { None }",
        );
        let order = crate::struct_graph::build(&globals.structs, &globals.enums).unwrap();
        assert_eq!(
            order,
            vec![
                NamedTypeId::Struct(StructId(1)),
                NamedTypeId::Enum(EnumId(0)),
                NamedTypeId::Struct(StructId(0)),
                NamedTypeId::Enum(EnumId(1))
            ]
        );
        let definitions = crate::struct_graph::definition_order(
            &globals.structs,
            &globals.enums,
            &order,
            std::iter::empty(),
        );
        assert_eq!(
            definitions,
            vec![
                TypeDefinition::Struct(StructId(1)),
                TypeDefinition::Array(ResolvedType::Array {
                    element: Box::new(ResolvedType::Struct(StructId(1))),
                    length: 3
                }),
                TypeDefinition::Enum(EnumId(0)),
                TypeDefinition::Array(ResolvedType::Array {
                    element: Box::new(ResolvedType::Enum(EnumId(0))),
                    length: 2
                }),
                TypeDefinition::Struct(StructId(0)),
                TypeDefinition::Enum(EnumId(1)),
            ]
        );
    }

    #[test]
    fn invalid_payloads_have_one_diagnostic_without_cycle_cascades() {
        for (source, message) in [
            ("enum E { Value(Unit) }", "holds no value"),
            ("enum E { Value(&i32) }", "reference types are only allowed"),
            ("enum E { Value(Missing) }", "undefined type name `Missing`"),
            (
                "enum E { Value([Missing; 2]) }",
                "undefined type name `Missing`",
            ),
            ("enum E { Value([i32; 0]) }", "zero elements"),
        ] {
            let (globals, _, diagnostics) = resolve(&parse(source));
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
            assert_eq!(
                globals.enums[0].variants[0].payload[0].ty,
                ResolvedType::Unknown
            );
            assert!(crate::struct_graph::build(&globals.structs, &globals.enums).is_ok());
        }
    }

    #[test]
    fn duplicate_reserved_and_colliding_names_are_diagnosed_once() {
        for (source, message) in [
            ("enum E { A, A }", "duplicate variant"),
            ("enum E { A } enum E { B }", "duplicate enum"),
            ("struct E {} enum E { A }", "conflicts with struct name"),
            ("enum E { A } struct E {}", "conflicts with struct name"),
            ("enum E { A } fn E() {}", "conflicts with enum name"),
            ("fn E() {} enum E { A }", "conflicts with enum name"),
            ("enum Unit { A }", "reserved type name"),
            ("enum E { Unit }", "reserved type name"),
            (
                "enum checked_bad { A } enum E { Value(checked_bad) }",
                "reserved for an explicit overflow",
            ),
        ] {
            let (_, _, diagnostics) = resolve(&parse(source));
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
        }
        let (_, _, diagnostics) = resolve(&parse("enum E { A, A(Missing) }"));
        assert_eq!(diagnostics.len(), 2);
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("undefined type name `Missing`"))
        );
    }

    fn modules(files: &[(&str, &str)]) -> Program {
        let mut sources = InMemoryModuleSource::new();
        for &(path, text) in files {
            sources.add_file(path, text);
        }
        load_program("root.cyt", &sources).unwrap().program
    }

    #[test]
    fn module_enum_identity_publicity_and_import_collisions_are_preserved() {
        let program = modules(&[
            (
                "root.cyt",
                "import a; import b; enum E { A } struct S { left: a.E, right: b.E }",
            ),
            ("a.cyt", "pub enum E { A }"),
            ("b.cyt", "pub enum E { A }"),
        ]);
        let (globals, _, diagnostics) = resolve(&program);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_ne!(
            globals.structs[0].fields[0].ty,
            globals.structs[0].fields[1].ty
        );
        assert_eq!(
            globals.lookup_named_type(ModuleId(0), "E"),
            GlobalLookup::Found(NamedTypeId::Enum(EnumId(0)))
        );
        for (root, imported, message) in [
            (
                "import a; struct S { value: a.E }",
                "enum E { A }",
                "enum `E` is not public in module `a`",
            ),
            (
                "import a;",
                "enum Hidden { A } pub enum E { Value(Hidden) }",
                "enum `Hidden` is not public",
            ),
            (
                "import a;",
                "enum Hidden { A } pub struct S { value: Hidden }",
                "enum `Hidden` is not public",
            ),
            (
                "import a;",
                "struct Hidden {} pub enum E { Value(Hidden) }",
                "struct `Hidden` is not public",
            ),
            (
                "import a;",
                "enum Hidden { A } pub fn f(value: Hidden) {}",
                "enum `Hidden` is not public",
            ),
            (
                "import a;",
                "enum Hidden { A } pub fn f() -> Hidden {}",
                "enum `Hidden` is not public",
            ),
            (
                "import a; enum a { A }",
                "",
                "conflicts with imported module",
            ),
        ] {
            let (_, _, diagnostics) = resolve(&modules(&[("root.cyt", root), ("a.cyt", imported)]));
            assert_eq!(diagnostics.len(), 1, "{root} / {imported}: {diagnostics:?}");
            assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
        }
    }

    #[test]
    fn enum_name_does_not_forbid_same_named_parameters() {
        let (globals, _) =
            checked("enum E { A } fn consume(E: E) -> E {} fn use_type(value: E) {}");
        assert_eq!(
            globals.signatures[0].params[0].ty,
            ResolvedType::Enum(EnumId(0))
        );
        assert_eq!(
            globals.signatures[0].return_type,
            ResolvedType::Enum(EnumId(0))
        );
    }

    #[test]
    fn coverage_diagnostics_keep_typed_statement_and_expression_match_sites() {
        let program = modules(&[
            (
                "root.cyt",
                "import m; fn f(e: m.Choice) -> i32 {
                    match (e) { m.Choice::A() => {} }
                    return match (e) { m.Choice::A() => 1, m.Choice::A() => 2, _ => 3 };
                }",
            ),
            ("m.cyt", "pub enum Choice { A, B(i32) }"),
        ]);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, kinds) = resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        let bodies = crate::semantic::analyze_bodies(
            &program,
            &globals,
            &kinds,
            &mut declarations,
            &mut crate::semantic::references::ReferenceTable::default(),
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(bodies.matches.entries().len(), 2);
        let coverage = bodies
            .matches
            .coverage_diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            coverage,
            [
                "non-exhaustive `match` on enum `Choice`: missing variant(s): B; `m.Choice::B(_)` is not covered",
                "unreachable pattern: variant `Choice::A` is already covered",
            ]
        );
    }

    #[test]
    fn constructor_sites_used_types_and_aggregate_candidates_are_recorded_for_valid_constructors() {
        let program = modules(&[
            (
                "root.cyt",
                "import m; enum E { A, Pair(i64, m.Other) } fn f(E: i32) { if true { let E = 1; let first = E::A(); let second = E::Pair(E as i64, m.Other::One(2)); } }",
            ),
            ("m.cyt", "pub enum Other { Zero, One(u8) }"),
        ]);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, mut kinds) =
            resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        kinds.refresh_validity(&program, &globals.structs, &globals.enums, &diagnostics);
        let mut references = crate::semantic::references::ReferenceTable::default();
        let crate::semantic::AnalyzedBodies {
            literals,
            constructors,
            evaluation_candidates: evaluation,
            used_types,
            ..
        } = crate::semantic::analyze_bodies(
            &program,
            &globals,
            &kinds,
            &mut declarations,
            &mut references,
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        let expressions = crate::semantic::body_expressions(&program.functions[0].body);
        let constructor_spans: Vec<Span> = expressions
            .into_iter()
            .filter(|expr| matches!(expr, Expression::Constructor { .. }))
            .map(Expression::span)
            .collect();
        assert_eq!(constructor_spans.len(), 3);
        assert_eq!(
            constructors.constructor_at(constructor_spans[0]),
            Some(ConstructorSite {
                enum_id: EnumId(0),
                variant_id: VariantId(0),
            })
        );
        assert_eq!(
            constructors.constructor_at(constructor_spans[1]),
            Some(ConstructorSite {
                enum_id: EnumId(0),
                variant_id: VariantId(1),
            })
        );
        assert_eq!(
            constructors.constructor_at(constructor_spans[2]),
            Some(ConstructorSite {
                enum_id: EnumId(1),
                variant_id: VariantId(1),
            })
        );
        assert_eq!(evaluation.aggregates.len(), 3);
        assert_eq!(evaluation.aggregates[1].1.members.len(), 1);
        assert_eq!(evaluation.aggregates[2].1.members.len(), 2);
        assert!(used_types[0].1.contains(&ResolvedType::Enum(EnumId(0))));
        assert!(used_types[0].1.contains(&ResolvedType::Enum(EnumId(1))));
        assert_eq!(
            literals.emission_at(evaluation.aggregates[1].1.members[0].span),
            Some(crate::types::IntegerEmission::LegacyDecimal)
        );
    }
}

#[cfg(test)]
mod match_tests {
    use crate::diagnostic::Diagnostic;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::semantic::analyze_semantics;

    fn analyze_diagnostics(source: &str) -> Vec<Diagnostic> {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}: {:?}",
            parser.diagnostics
        );
        match analyze_semantics(&program) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics,
        }
    }

    fn messages(source: &str) -> Vec<String> {
        analyze_diagnostics(source)
            .into_iter()
            .map(|diag| diag.message)
            .collect()
    }

    #[test]
    fn match_guard_rejects_non_boolean_conditions() {
        assert_eq!(
            messages("fn f(b: bool) -> i32 { return match (b) { true if 42 => 0, _ => 1 }; }"),
            ["expected `bool`, found `i32`"],
        );
    }

    #[test]
    fn invalid_pattern_recovers_to_check_its_guard() {
        for (guard, expected) in [
            (
                "42",
                &[
                    "a tuple pattern cannot match `bool`",
                    "expected `bool`, found `i32`",
                ][..],
            ),
            ("x", &["a tuple pattern cannot match `bool`"][..]),
        ] {
            let source = format!(
                "fn f(b: bool) -> i32 {{ return match (b) {{ (x, y) if {guard} => 0, _ => 1 }}; }}"
            );
            assert_eq!(messages(&source), expected, "{source}");
        }
    }

    #[test]
    fn match_guard_rejects_borrowing_move_bindings() {
        let source = "#[move] struct Ticket { number: i32 }
            enum Envelope { Has(Ticket), Empty }
            fn probe(value: &Ticket) -> bool { return value.number > 0; }
            fn f(value: Envelope) -> i32 {
                return match (value) { Envelope::Has(ticket) if probe(&ticket) => 1, _ => 0 };
            }";
        let diagnostics = analyze_diagnostics(source);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        let diagnostic = &diagnostics[0];
        assert_eq!(
            diagnostic.message,
            "`match` guard cannot use a non-copy pattern binding"
        );
        assert_eq!(
            &source[diagnostic.span.start..diagnostic.span.end],
            "ticket"
        );
    }

    #[test]
    fn match_guard_captures_only_used_pattern_bindings() {
        use crate::diagnostic::Span;
        use crate::semantic::references::ReferenceTable;
        use crate::semantic::{DeclarationTypes, analyze_bodies, collect_globals, resolve_globals};

        let source = "fn f(x: bool) -> i32 {
            return match ((true, false)) { (x, unused) if x => 1, _ => 0 };
        }";
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, kinds) = resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        let bodies = analyze_bodies(
            &program,
            &globals,
            &kinds,
            &mut declarations,
            &mut ReferenceTable::default(),
            &mut diagnostics,
        );
        let [(_, site)] = bodies.matches.entries() else {
            panic!("expected one typed match: {diagnostics:?}");
        };
        let arm = &site.arms[0];
        let guard = arm.guard.as_ref().expect("typed guard");
        let declaration = source.find("(x, unused)").unwrap() + 1;
        assert_eq!(guard.captures, [Span::new(declaration, declaration + 1)],);
    }

    #[test]
    fn match_checks_scrutinee_and_all_arms_without_missing_enum_cascades() {
        let non_enum = messages(
            "enum E { A, B } fn f(flag: bool) -> i32 { return match (flag) { E::A() => 1, E::Missing() => 2, _ => 3 }; }",
        );
        assert_eq!(non_enum, ["a variant pattern cannot match `bool`"; 2]);

        let unknown_scrutinee = messages(
            "enum E { A, B } fn f() -> i32 { return match (missing) { E::Missing() => 1, E::A() => true }; }",
        );
        assert!(
            unknown_scrutinee.iter().any(|m| m.contains("missing")),
            "{unknown_scrutinee:?}"
        );
        assert!(
            unknown_scrutinee.iter().any(|m| m.contains("Missing")),
            "{unknown_scrutinee:?}"
        );
        assert!(
            unknown_scrutinee
                .iter()
                .any(|m| m.contains("expected `i32`, found `bool`")),
            "{unknown_scrutinee:?}"
        );
        assert!(
            !unknown_scrutinee
                .iter()
                .any(|m| m.contains("non-exhaustive") || m.contains("not yet supported")),
            "{unknown_scrutinee:?}"
        );

        let wrong_enum_missing_variant = messages(
            "enum E { A, B } enum F { A } fn main() -> i32 { return match (E::A()) { F::Z() => 1, E::A() => 2 }; }",
        );
        assert_eq!(
            wrong_enum_missing_variant,
            vec![
                "expected enum `E`, found `F`".to_string(),
                "enum `F` has no variant `Z`".to_string(),
            ]
        );

        let wrong_enum = messages(
            "enum A { One, Two } enum B { One } fn f(a: A) -> i32 { return match (a) { A::One() => 1, B::One() => 2 }; }",
        );
        assert_eq!(wrong_enum, ["expected enum `A`, found `B`"]);

        let dup_and_arity = messages(
            "enum E { Pair(i32, i32), Empty } fn f(e: E) -> i32 { return match (e) { E::Pair(x) => 1, E::Pair(a, b) => a + b, E::Empty() => 0 }; }",
        );
        assert_eq!(
            dup_and_arity,
            ["pattern for `E::Pair` expects 2 binding(s), found 1"]
        );

        let missing_variants =
            messages("enum E { A, B, C } fn f(e: E) -> i32 { return match (e) { E::A() => 1 }; }");
        assert_eq!(missing_variants.len(), 1, "{missing_variants:?}");
        assert!(
            missing_variants[0].contains("non-exhaustive")
                && missing_variants[0].contains("B")
                && missing_variants[0].contains("C"),
            "{missing_variants:?}"
        );

        let after_wildcard = messages(
            "enum E { A, B } fn f(e: E) -> i32 { return match (e) { _ => 1, E::A() => 2, _ => 3 }; }",
        );
        assert_eq!(after_wildcard.len(), 2, "{after_wildcard:?}");
        assert!(
            after_wildcard.iter().all(|m| m.contains("unreachable")),
            "{after_wildcard:?}"
        );
    }

    #[test]
    fn match_pattern_bindings_enforce_immutability_shadowing_and_scope_isolation() {
        let dup_binder = messages(
            "enum E { Pair(i32, i32), Empty } fn f(e: E) -> i32 { return match (e) { E::Pair(x, x) => x, E::Empty() => 0 }; }",
        );
        assert!(!dup_binder.is_empty(), "{dup_binder:?}");
        assert!(
            !dup_binder.iter().any(|m| m.contains("not yet supported")),
            "{dup_binder:?}"
        );

        let mutate_binder = messages(
            "enum E { Boxed(i32), Empty } fn f(e: E) { match (e) { E::Boxed(x) => { x = 2; }, E::Empty() => {}, } }",
        );
        assert_eq!(
            mutate_binder,
            vec!["cannot assign to immutable variable `x`"],
            "{mutate_binder:?}"
        );

        let leak_to_sibling_and_after = messages(
            "enum E { Boxed(i32), Empty } fn f(e: E) -> i32 { let res: i32 = match (e) { E::Boxed(x) => x, E::Empty() => x }; return x; }",
        );
        assert!(
            leak_to_sibling_and_after.len() >= 2
                && leak_to_sibling_and_after
                    .iter()
                    .all(|m| !m.contains("not yet supported")),
            "{leak_to_sibling_and_after:?}"
        );

        let defer_shadow = messages(
            "enum E { Boxed(i32), Empty } fn sink(v: i32) {} fn f(e: E) { let x: i32 = 1; defer { sink(x); } match (e) { E::Boxed(x) => { sink(x); }, E::Empty() => {}, } }",
        );
        assert!(
            defer_shadow
                .iter()
                .any(|m| m.contains("used by an earlier `defer`")),
            "{defer_shadow:?}"
        );
        assert!(
            !defer_shadow.iter().any(|m| m.contains("not yet supported")),
            "{defer_shadow:?}"
        );
    }

    #[test]
    fn match_result_typing_and_return_analysis_work_with_expected_and_unit_types() {
        let arm_mismatch = messages(
            "enum E { A, B } fn f(e: E) -> i32 { return match (e) { E::A() => 1, E::B() => true }; }",
        );
        assert_eq!(
            arm_mismatch,
            vec!["expected `i32`, found `bool`"],
            "{arm_mismatch:?}"
        );

        let unit_in_value = messages(
            "enum E { A, B } fn u() {} fn f(e: E) -> i32 { return match (e) { E::A() => u(), E::B() => 1 }; }",
        );
        assert!(
            !unit_in_value
                .iter()
                .any(|m| m.contains("not yet supported")),
            "{unit_in_value:?}"
        );

        let mixed_stmt_expr = messages(
            "enum E { A, B } fn u() {} fn f(e: E) { match (e) { E::A() => u(), E::B() => 1 }; }",
        );
        assert_eq!(
            mixed_stmt_expr,
            vec!["expected `Unit`, found `i32`"],
            "{mixed_stmt_expr:?}"
        );

        let valid_returning_stmt = messages(
            "enum E { A, B } fn f(e: E) -> i32 { match (e) { E::A() => { return 1; }, E::B() => { return 2; }, } }",
        );
        assert!(valid_returning_stmt.is_empty(), "{valid_returning_stmt:?}");

        let non_returning_stmt = messages(
            "enum E { A, B } fn f(e: E) -> i32 { match (e) { E::A() => { return 1; }, E::B() => { let x: i32 = 2; }, } }",
        );
        assert!(
            non_returning_stmt
                .iter()
                .any(|m| m.contains("does not return a value on every path")),
            "{non_returning_stmt:?}"
        );
    }

    #[test]
    fn nonexhaustive_array_match_suppresses_index_bounds_diagnostic() {
        assert_eq!(
            messages(
                "enum E { A, B } fn f(e: E, arr: [i32; 2]) -> i32 {
                    return (match (e) { E::A() => arr })[99];
                }",
            ),
            ["non-exhaustive `match` on enum `E`: missing variant(s): B; `E::B()` is not covered"]
        );
    }

    #[test]
    fn valid_match_records_pattern_declarations_references_and_expected_literal_types() {
        let source = "enum E { Boxed(i32), Empty } fn f(e: E) -> i64 { let x: i64 = 10; let small: u8 = match (e) { E::Boxed(_) => 4, E::Empty() => 9 }; let keep: i64 = match (e) { E::Boxed(x) => x as i64, E::Empty() => x }; return keep + (small as i64); }";
        let inspection = crate::semantic::inspect_bodies_for_test(source);
        assert!(
            inspection.diagnostics.is_empty(),
            "{:?}",
            inspection.diagnostics
        );

        let outer_x_start = source.find("let x: i64").unwrap() + 4;
        let outer_x_decl = crate::diagnostic::Span::new(outer_x_start, outer_x_start + 1);
        let pat_x_start = source.find("Boxed(x)").unwrap() + "Boxed(".len();
        let pat_x_decl = crate::diagnostic::Span::new(pat_x_start, pat_x_start + 1);
        assert_eq!(
            *inspection.declarations.resolved_type_at(pat_x_decl),
            crate::types::ResolvedType::Int {
                width: crate::types::IntWidth::W32,
                signed: true,
            }
        );

        let arm1_use_start = source.find("=> x as").unwrap() + "=> ".len();
        let arm2_use_start = source.find("Empty() => x").unwrap() + "Empty() => ".len();
        assert_eq!(
            inspection
                .references
                .recorded_declaration(crate::diagnostic::Span::new(
                    arm1_use_start,
                    arm1_use_start + 1
                )),
            Some(pat_x_decl)
        );
        assert_eq!(
            inspection
                .references
                .recorded_declaration(crate::diagnostic::Span::new(
                    arm2_use_start,
                    arm2_use_start + 1
                )),
            Some(outer_x_decl)
        );

        let lit4_start = source.find("=> 4").unwrap() + "=> ".len();
        let lit9_start = source.find("=> 9").unwrap() + "=> ".len();
        let expected_u8 = crate::types::ResolvedType::Int {
            width: crate::types::IntWidth::W8,
            signed: false,
        };
        assert_eq!(
            inspection
                .literals
                .type_at(crate::diagnostic::Span::new(lit4_start, lit4_start + 1)),
            Some(&expected_u8)
        );
        assert_eq!(
            inspection
                .literals
                .type_at(crate::diagnostic::Span::new(lit9_start, lit9_start + 1)),
            Some(&expected_u8)
        );
    }

    #[test]
    fn match_edge_cases_enforce_trailing_wildcard_and_suppress_unknown_cascades() {
        let redundant_wildcard = messages(
            "enum E { A, B } fn f(e: E) -> i32 { return match (e) { E::A() => 1, E::B() => 2, _ => 3 }; }",
        );
        assert_eq!(
            redundant_wildcard,
            vec!["unreachable `match` arm"],
            "{redundant_wildcard:?}"
        );

        let typo_variant = messages(
            "enum E { A, B } fn f(e: E) -> i32 { return match (e) { E::A() => 1, E::Typo() => 2 }; }",
        );
        assert_eq!(
            typo_variant,
            vec!["enum `E` has no variant `Typo`"],
            "{typo_variant:?}"
        );

        let typo_with_wildcard = messages(
            "enum E { A, B } fn f(e: E) -> i32 { return match (e) { E::A() => 1, E::Typo() => 2, _ => 3 }; }",
        );
        assert_eq!(
            typo_with_wildcard,
            vec!["enum `E` has no variant `Typo`"],
            "{typo_with_wildcard:?}"
        );

        let unknown_call_in_inferred = messages(
            "enum E { A, B } fn broken() -> Missing { return 0; } fn f(e: E) { match (e) { E::A() => broken(), E::B() => 1 }; }",
        );
        assert!(
            !unknown_call_in_inferred
                .iter()
                .any(|m| m.contains("expected `") || m.contains("not yet supported")),
            "{unknown_call_in_inferred:?}"
        );

        let any_value_unit_and_int = messages(
            "enum E { A, B } fn u() {} fn f(e: E) { let ok: bool = match (e) { E::A() => u(), E::B() => 1 } == 1; }",
        );
        assert_eq!(
            any_value_unit_and_int,
            vec!["expected a value, found `Unit`"],
            "{any_value_unit_and_int:?}"
        );
    }
}
