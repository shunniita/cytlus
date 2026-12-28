use super::instances::{Builder, freeze_for_function_check};
use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(in crate::semantic) struct GenericCallTarget {
    pub(in crate::semantic) function: FunctionId,
    pub(in crate::semantic) deferred_after_error: Option<Vec<bool>>,
    pub(in crate::semantic) inferred: Option<InferredTypeArguments>,
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::semantic) struct GenericCall {
    pub(in crate::semantic) target: FunctionId,
    pub(in crate::semantic) instance: Option<FunctionId>,
    pub(in crate::semantic) explicit_span: Span,
    pub(in crate::semantic) inferred: Option<InferredTypeArguments>,
    pub(in crate::semantic) type_arguments: Vec<ResolvedType>,
    pub(in crate::semantic) bound_failed: bool,
    pub(in crate::semantic) invalid_position: bool,
    pub(in crate::semantic) declaration_rejected: bool,
    pub(in crate::semantic) argument_states: Option<Vec<TypeArgumentState>>,
    pub(in crate::semantic) signature: FunctionSignature,
}

impl GenericCall {
    pub(in crate::semantic) fn can_instantiate(&self) -> bool {
        !self.declaration_rejected
            && !self.bound_failed
            && !self.invalid_position
            && self.arguments_ready()
    }

    pub(in crate::semantic) fn arguments_ready(&self) -> bool {
        self.argument_states.as_ref().is_none_or(|states| {
            states
                .iter()
                .all(|state| *state == TypeArgumentState::Valid)
        }) && !self
            .type_arguments
            .iter()
            .any(ResolvedType::contains_unknown)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::semantic) struct InstanceKey {
    pub(in crate::semantic) declaration: FunctionId,
    pub(in crate::semantic) arguments: Vec<ResolvedType>,
}

impl InstanceKey {
    fn conflicts_with(&self, other: &Self) -> bool {
        self.declaration == other.declaration && self != other
    }
}

pub(super) struct FunctionTypeScope<'a> {
    pub(super) module: ModuleId,
    pub(super) declaration: FunctionId,
    pub(super) parameters: &'a [Identifier],
    pub(super) concrete: Option<&'a [ResolvedType]>,
}

impl FunctionTypeScope<'_> {
    pub(super) fn arguments(&self) -> Vec<ResolvedType> {
        if let Some(arguments) = self.concrete {
            return arguments.to_vec();
        }
        (0..self.parameters.len())
            .map(|index| ResolvedType::OpaqueParameter {
                declaration: self.declaration,
                index,
            })
            .collect()
    }
}

pub(in crate::semantic) fn check_function_parameters(
    name: &Identifier,
    parameters: &[Identifier],
    module: ModuleId,
    imports: &HashSet<&str>,
    abi: Option<FunctionAbi>,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let before = diagnostics.len();
    let mut seen = HashSet::new();
    for parameter in parameters {
        let unique = seen.insert(parameter.value.as_str());
        validate_type_declaration_name(
            parameter,
            "type parameter",
            &HashSet::new(),
            unique,
            diagnostics,
        );
        if !unique {
            report_duplicate(
                diagnostics,
                "type parameter",
                &parameter.value,
                parameter.token.span,
            );
        }
        if parameter.value == name.value || imports.contains(parameter.value.as_str()) {
            diagnostics.push(Diagnostic::new(
                format!(
                    "type parameter `{}` conflicts with its function or an imported module",
                    parameter.value
                ),
                parameter.token.span,
            ));
        }
    }
    if module == ModuleId(0) && name.value == "main" {
        diagnostics.push(Diagnostic::new(
            "entry function `main` cannot declare type parameters",
            parameters[0].token.span,
        ));
    }
    if abi == Some(FunctionAbi::Exported) {
        diagnostics.push(Diagnostic::new(
            "generic functions cannot be exported",
            name.token.span,
        ));
    }
    diagnostics.len() == before
}

pub(in crate::semantic) type SignatureErrors = HashMap<Span, Vec<Diagnostic>>;

#[cfg(test)]
pub(in crate::semantic) fn check_function_bodies(
    program: &Program,
    checked: Option<CheckedOperations>,
) -> (AnalyzedBodies, Vec<Diagnostic>, SignatureErrors) {
    check_function_bodies_with_constants(program, checked, &Default::default())
}

#[cfg(test)]
pub(in crate::semantic) fn check_function_bodies_with_constants(
    program: &Program,
    checked: Option<CheckedOperations>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
) -> (AnalyzedBodies, Vec<Diagnostic>, SignatureErrors) {
    check_declaration_bodies(program, checked, facts, Default::default())
}

pub(in crate::semantic) fn check_declaration_bodies(
    program: &Program,
    checked: Option<CheckedOperations>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
    iterator_check: iterator_for::Checking<'_>,
) -> (AnalyzedBodies, Vec<Diagnostic>, SignatureErrors) {
    let (mut bodies, inputs, mut diagnostics, signature_errors) =
        type_declaration_bodies(program, checked, facts, iterator_check);
    inputs
        .references
        .check_full_expressions(program, &mut diagnostics);
    let moves = moves::check(
        program,
        &moves::FlowInputs {
            body_analyses: &bodies.body_analyses,
            body_facts: None,
            kinds: &inputs.moves,
            globals: &inputs.globals,
            declarations: &inputs.declarations,
            references: &inputs.references,
            calls: &bodies.call_functions,
            literals: &bodies.struct_literals,
            constructors: &bodies.constructors,
            matches: &bodies.matches,
            iterator_headers: &bodies.iterator_headers,
            arithmetic: &bodies.arithmetic,
            used_types: &bodies.used_types,
            standard_results: &bodies.standard_results,
        },
        &mut diagnostics,
    );
    diagnostics.append(&mut bodies.matches.coverage_diagnostics);
    let table = &mut bodies.body_analyses;
    let calls = bodies.iterator_headers.valid_calls(&moves, &diagnostics);
    let literal_calls = table.typed_literals.values().flat_map(|literal| {
        literal
            .results
            .iterator_headers
            .valid_calls(&literal.moves, &diagnostics)
    });
    for (body, site, target) in calls.chain(literal_calls) {
        table
            .iterator_calls
            .entry(body)
            .or_default()
            .push((site, target));
    }
    diagnostics.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
    let mut seen = HashSet::new();
    diagnostics.retain(|diagnostic| seen.insert(diagnostic.key()));
    (bodies, diagnostics, signature_errors)
}

pub(in crate::semantic) fn type_declaration_bodies(
    program: &Program,
    checked: Option<CheckedOperations>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
    iterator_check: iterator_for::Checking<'_>,
) -> (
    AnalyzedBodies,
    GlobalInputs,
    Vec<Diagnostic>,
    SignatureErrors,
) {
    let mut diagnostics = Vec::new();
    let declarations = collect_prepared(program, facts, &mut diagnostics);
    let raw = collect_function_declarations_with_constants(
        program,
        &declarations,
        &facts.index,
        &mut diagnostics,
    );
    let mut builder = Builder::new(program, &declarations, &mut diagnostics);
    builder.output.source_uses.bundled_io = iterator_check.bundled_io();
    builder.output.source_uses.bundled_alloc = iterator_check.bundled_alloc();
    builder.output.source_uses.bundled_string = iterator_check.bundled_string();
    builder.output.source_uses.bundled_array = iterator_check.bundled_array();
    builder.output.source_uses.formats = iterator_check.formats.cloned();
    builder.output.standard_module = checked.map(|checked| checked.standard_module);
    builder.output.provenance.active = Some(instances::TypeOwner::Declaration);
    super::uses::collect(program, &mut builder, &mut diagnostics);
    builder
        .output
        .source_uses
        .set_function_scopes(program, &raw);
    let checking = BodyCheckContext {
        checked_operations: checked,
        instance_typing: None,
        iterator_check,
    };
    if has_generic_calls(program) {
        prepare_calls(
            program,
            &declarations,
            &raw,
            &mut builder,
            &checking,
            &mut diagnostics,
        );
    }
    let mut inputs = function_check_inputs(program, &declarations, raw, builder, &mut diagnostics);
    let sizes = function_size_limits(&mut inputs, &mut diagnostics);
    if has_builtin_bounds(program, &inputs.globals) {
        inputs.globals.source_types.argument_sizes =
            Some(FunctionSizeLimits::new(&inputs, sizes.clone()));
    }
    if inputs.globals.array.is_some() {
        inputs.globals.source_types.fixed_element_sizes =
            Some(FunctionSizeLimits::new(&inputs, sizes.clone()));
    }
    let mut signature_errors = SignatureErrors::new();
    let mut elements = Vec::new();
    std::mem::take(&mut inputs.provenance).report(|owner, error| match (owner, error) {
        (instances::TypeOwner::DeferredSignature, _) => {}
        (_, instances::TypeError::Element(element)) => elements.push((owner.clone(), element)),
        (
            instances::TypeOwner::CallSignatureAggregate(site),
            instances::TypeError::Located(mut error),
        ) => {
            signature_errors
                .entry(*site)
                .or_default()
                .push(error.clone());
            error.diagnostic.span = *site;
            diagnostics.push(error);
        }
        (_, instances::TypeError::Located(error)) => diagnostics.push(error),
    });
    report_elements(
        program,
        &mut inputs,
        elements,
        &mut signature_errors,
        &mut diagnostics,
    );
    let bodies = check_bodies(program, &mut inputs, &checking, &mut diagnostics);
    let aggregates = std::mem::take(&mut inputs.declarations.aggregate_uses);
    diagnostics.extend(aggregates.into_iter().filter_map(|(span, ty)| {
        aggregate_size_exceeds_limit(&ty, &sizes).then(|| object_size_diagnostic(span))
    }));
    (bodies, inputs, diagnostics, signature_errors)
}

/// 要素型の違反を報告します。型仮引数の境界不足は、型仮引数ごとに1件だけです。
fn report_elements(
    program: &Program,
    inputs: &mut GlobalInputs,
    elements: Vec<(instances::TypeOwner, ResolvedType)>,
    signature_errors: &mut SignatureErrors,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let globals = &inputs.globals;
    let locator = owned_array::Locator { program, globals };
    let mut parameters = HashSet::new();
    let mut reported = HashSet::new();
    for (owner, element) in elements {
        let site = match owner {
            instances::TypeOwner::Call(site) => Some(site),
            _ => None,
        };
        let mut calls = globals.source_types.calls.values();
        let call = calls.find(|call| Some(call.explicit_span) == site);
        // 同じ呼び出しを具体化したときに、同じ違反をもう一度報告しない。
        if let Some(call) = call {
            let repeated = locator.in_function(call.target, &call.signature, &[], &element);
            let site = call.explicit_span;
            signature_errors.entry(site).or_default().push(repeated);
        }
        let error = match (&element, call) {
            (ResolvedType::OpaqueParameter { .. }, _) => {
                let error = locator.in_declarations(&element, site);
                parameters.insert(element).then_some(error)
            }
            (_, Some(call)) => locator.in_call(call, &element),
            (_, None) => Some(locator.in_declarations(&element, site)),
        };
        diagnostics.extend(error.filter(|error| reported.insert(error.key())));
    }
    inputs.globals.source_types.reported_elements = parameters;
}

fn has_builtin_bounds(program: &Program, globals: &ResolvedGlobals) -> bool {
    (0..program.functions.len()).any(|index| globals.has_builtin_bounds(FunctionId(index)))
}

fn function_size_limits(
    inputs: &mut GlobalInputs,
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<NamedTypeId, u64> {
    let globals = &inputs.globals;
    let (sizes, named_violations) = measure_named_sizes(globals, &inputs.order);
    for (id, span) in named_violations {
        inputs
            .provenance
            .named_error(id, object_size_diagnostic(span));
    }
    inputs.provenance.check_aggregates(|span, ty| {
        (inputs.moves.type_is_valid(ty) && aggregate_size_exceeds_limit(ty, &sizes))
            .then(|| object_size_diagnostic(span))
    });
    let aggregates = std::mem::take(&mut inputs.declarations.aggregate_uses);
    diagnostics.extend(aggregates.into_iter().filter_map(|(span, ty)| {
        aggregate_size_exceeds_limit(&ty, &sizes).then(|| object_size_diagnostic(span))
    }));
    sizes
}

pub(in crate::semantic) fn suppress_aggregate_size_diagnostics_on_other_errors(
    diagnostics: &mut Vec<Diagnostic>,
) {
    // 開始版は他の検査に通った場合だけ集約サイズを検査する。同じ文面の別規則は残す。
    let (_, size_rule) = object_size_diagnostic(Span::new(0, 0)).key();
    let is_other_error = |diagnostic: &Diagnostic| diagnostic.key().1 != size_rule;
    if diagnostics.iter().any(is_other_error) {
        diagnostics.retain(is_other_error);
    }
}

pub(crate) fn has_generic_calls(program: &Program) -> bool {
    let mut generic_functions = HashMap::new();
    for function in &program.functions {
        if function.owner == FunctionOwner::TopLevel && !function.type_parameters.is_empty() {
            let key = (function.module, function.name.value.as_str());
            *generic_functions.entry(key).or_insert(false) |= function.public.is_some();
        }
    }
    program.functions.iter().any(|caller| {
        has_generic_body_calls(&caller.body, &|callee| match callee {
            Expression::Identifier(name) => {
                generic_functions.contains_key(&(caller.module, name.value.as_str()))
            }
            Expression::QualifiedName { module, name } => {
                crate::ast::Import::resolve(&program.imports, caller.module, &module.value)
                    .is_some_and(|target| {
                        generic_functions.get(&(target, name.value.as_str())) == Some(&true)
                    })
            }
            _ => false,
        })
    })
}

fn has_generic_body_calls(
    body: &BlockStatement,
    is_generic: &impl Fn(&Expression) -> bool,
) -> bool {
    body_expressions(body)
        .into_iter()
        .any(|expression| match expression {
            Expression::Call {
                function,
                type_arguments,
                ..
            } => type_arguments.is_some() || is_generic(function),
            Expression::FunctionLiteral { body, .. } => has_generic_body_calls(body, is_generic),
            _ => false,
        })
}

fn prepare_calls(
    program: &Program,
    declarations: &TypeDeclarations<'_>,
    raw: &RawFunctions,
    builder: &mut Builder<'_, '_>,
    checking: &BodyCheckContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    loop {
        // ローカル値に隠れた汎用関数の置換署名から診断が出ないように、本体の名前解決を先に行う
        let targets = probe_call_targets(
            program,
            declarations,
            raw,
            builder,
            checking,
            &mut Vec::new(),
        );
        let prepared = builder.output.source_uses.calls.len();
        super::uses::collect_calls(program, raw, &targets, builder, diagnostics);
        // 外側の置換署名が配列リテラルの期待型を与えると、内側の呼び出しを検査できる
        if builder.output.source_uses.calls.len() == prepared {
            break;
        }
    }
}

fn probe_call_targets(
    program: &Program,
    declarations: &TypeDeclarations<'_>,
    raw: &RawFunctions,
    builder: &Builder<'_, '_>,
    checking: &BodyCheckContext<'_>,
    discarded: &mut Vec<Diagnostic>,
) -> HashMap<Span, GenericCallTarget> {
    let mut probe = function_check_inputs(
        program,
        declarations,
        raw.clone(),
        builder.clone(),
        discarded,
    );
    if has_builtin_bounds(program, &probe.globals) {
        let sizes = function_size_limits(&mut probe, discarded);
        probe.globals.source_types.argument_sizes = Some(FunctionSizeLimits::new(&probe, sizes));
    }
    probe.globals.source_types.probing_calls = true;
    check_bodies(program, &mut probe, checking, discarded).generic_call_targets()
}

fn function_check_inputs(
    program: &Program,
    declarations: &TypeDeclarations<'_>,
    raw: RawFunctions,
    builder: Builder<'_, '_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> GlobalInputs {
    let instances = builder.finish();
    let functions = check_globals(program, declarations, &instances, raw, diagnostics);
    let frozen = freeze_for_function_check(program, instances, diagnostics);
    finish_globals(program, declarations, frozen, functions, diagnostics)
}

fn check_bodies(
    program: &Program,
    inputs: &mut GlobalInputs,
    checking: &BodyCheckContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> AnalyzedBodies {
    analyze_body_group(
        (FunctionId(0), &program.functions),
        &inputs.globals,
        &inputs.moves,
        &mut inputs.declarations,
        &mut inputs.references,
        diagnostics,
        *checking,
    )
}

mod sizes;
pub(super) use sizes::FunctionSizeLimits;
pub(in crate::semantic) use sizes::TypeArgumentState;
mod worklist;
pub(in crate::semantic) use worklist::check_instances_with_context;
#[cfg(test)]
pub(in crate::semantic) use worklist::{
    InstanceAnalysis, check_instances, check_instances_with_constants,
};

#[cfg(test)]
mod tests;

#[cfg(test)]
mod builtin_bounds_tests;
