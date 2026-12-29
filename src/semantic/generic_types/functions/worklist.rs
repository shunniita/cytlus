use super::super::instances::TypeOwner;
use super::*;
use std::collections::{BTreeMap, VecDeque};

struct Instance {
    key: InstanceKey,
    signature: FunctionSignature,
    parent: FunctionId,
    request_site: Span,
}

#[derive(Clone, Copy)]
struct CallSite<'a> {
    span: Span,
    spelling: Option<CallSpelling<'a>>,
}

#[derive(Clone, Copy)]
enum CallSpelling<'a> {
    IteratorHeader,
    Method(&'a str),
    Associated {
        module: Option<&'a str>,
        ty: &'a str,
        name: &'a str,
    },
}

impl<'a> CallSite<'a> {
    fn new(expression: &'a Expression) -> Self {
        let spelling = match expression {
            Expression::MethodCall { name, .. } => Some(CallSpelling::Method(&name.value)),
            Expression::Call { function, .. } => match function.as_ref() {
                Expression::AssociatedFunction {
                    module,
                    type_name,
                    name,
                    ..
                } => Some(CallSpelling::Associated {
                    module: module.as_ref().map(|qualifier| qualifier.value.as_str()),
                    ty: &type_name.value,
                    name: &name.value,
                }),
                _ => None,
            },
            _ => None,
        };
        Self {
            span: expression.span(),
            spelling,
        }
    }

    fn describe(self, locate: Option<&dyn Fn(Span) -> String>) -> Option<String> {
        let position = locate.map(|locate| locate(self.span));
        let mut call = match self.spelling {
            Some(CallSpelling::IteratorHeader) => "for-each header".into(),
            Some(CallSpelling::Method(name)) => format!(".{name}(...)"),
            Some(CallSpelling::Associated {
                module: Some(module),
                ty,
                name,
            }) => {
                format!("{module}.{ty}::{name}(...)")
            }
            Some(CallSpelling::Associated {
                module: None,
                ty,
                name,
            }) => {
                format!("{ty}::{name}(...)")
            }
            None => return position,
        };
        if let Some(position) = position {
            call.push_str(" at ");
            call.push_str(&position);
        }
        Some(call)
    }
}

struct Edge<'a> {
    target: FunctionId,
    site: CallSite<'a>,
    candidate: Option<InstanceKey>,
}

struct Worklist<'a> {
    first_instance: usize,
    instances: Vec<Instance>,
    keys: HashMap<InstanceKey, FunctionId>,
    edges: BTreeMap<FunctionId, Vec<Edge<'a>>>,
    pending: VecDeque<FunctionId>,
}

impl<'a> Worklist<'a> {
    fn new(program: &Program) -> Self {
        let mut roots: Vec<_> = program
            .functions
            .iter()
            .enumerate()
            .filter(|(_, definition)| definition.type_parameters.is_empty())
            .map(|(index, definition)| {
                (
                    definition.module,
                    definition.token.span.start,
                    FunctionId(index),
                )
            })
            .collect();
        roots.sort_unstable();
        Self {
            first_instance: program.functions.len() + program.extern_functions.len(),
            instances: Vec::new(),
            keys: HashMap::new(),
            edges: BTreeMap::new(),
            pending: roots.into_iter().map(|(_, _, id)| id).collect(),
        }
    }

    fn instance(&self, id: FunctionId) -> Option<&Instance> {
        self.instances.get(id.0.checked_sub(self.first_instance)?)
    }

    fn reserve(
        &mut self,
        parent: FunctionId,
        key: &InstanceKey,
        signature: &FunctionSignature,
        site: Span,
    ) -> Option<FunctionId> {
        if let Some(id) = self.keys.get(key) {
            return Some(*id);
        }
        let mut ancestor = parent;
        while let Some(instance) = self.instance(ancestor) {
            if instance.key.conflicts_with(key) {
                return None;
            }
            ancestor = instance.parent;
        }
        let id = FunctionId(self.first_instance + self.instances.len());
        self.instances.push(Instance {
            key: key.clone(),
            signature: signature.clone(),
            parent,
            request_site: site,
        });
        self.keys.insert(key.clone(), id);
        self.pending.push_back(id);
        Some(id)
    }

    fn add_edges(
        &mut self,
        id: FunctionId,
        definition: &'a crate::ast::FunctionDef,
        target_of: impl Fn(&Expression, &SourceTypeUses) -> Option<FunctionId>,
        iterator_calls: &[(Span, FunctionId)],
        source: &mut SourceTypeUses,
        program: &Program,
    ) {
        let mut expressions = dependency_expressions(&definition.body);
        expressions.sort_unstable_by_key(|expression| {
            let site = expression.span();
            (site.start, site.end)
        });
        let mut edges = Vec::new();
        for expression in expressions {
            let Some(target) = target_of(expression, source) else {
                continue;
            };
            let site = CallSite::new(expression);
            if site.spelling.is_none()
                && let Some(call) = source.active_calls_mut().get_mut(&site.span)
            {
                if !call.can_instantiate() {
                    continue;
                }
                let key = InstanceKey {
                    declaration: target,
                    arguments: call.type_arguments.clone(),
                };
                call.instance = self.reserve(id, &key, &call.signature, site.span);
                edges.push(Edge {
                    site,
                    target,
                    candidate: Some(key),
                });
            } else if program
                .functions
                .get(target.0)
                .is_some_and(|function| function.type_parameters.is_empty())
            {
                edges.push(Edge {
                    site,
                    target,
                    candidate: None,
                });
            }
        }
        if !iterator_calls.is_empty() {
            edges.extend(iterator_calls.iter().map(|&(span, target)| Edge {
                target,
                site: CallSite {
                    span,
                    spelling: Some(CallSpelling::IteratorHeader),
                },
                candidate: None,
            }));
            edges.sort_by_key(|edge| (edge.site.span.start, edge.site.span.end));
        }
        self.edges.insert(id, edges);
    }

    fn reentries(&self) -> Reentries<'a> {
        let mut result = Reentries::default();
        let mut pending = VecDeque::new();
        for (index, _) in self.instances.iter().enumerate() {
            let id = FunctionId(self.first_instance + index);
            pending.push_back((id, id));
            result.paths.insert((id, id), None);
        }
        let mut rejected = HashSet::new();
        while let Some((from, ancestor)) = pending.pop_front() {
            let key = &self.instance(ancestor).unwrap().key;
            for edge in &self.edges[&from] {
                #[cfg(test)]
                {
                    result.scans += 1;
                }
                let to = if let Some(candidate) = &edge.candidate {
                    if key.conflicts_with(candidate) {
                        if rejected.insert((candidate, edge.site.span)) {
                            result.violations.push(Reentry {
                                from,
                                ancestor,
                                site: edge.site,
                                key: candidate.clone(),
                            });
                        }
                        continue;
                    }
                    let Some(&id) = self.keys.get(candidate) else {
                        continue;
                    };
                    id
                } else {
                    edge.target
                };
                if let std::collections::hash_map::Entry::Vacant(entry) =
                    result.paths.entry((to, ancestor))
                {
                    entry.insert(Some((from, edge.site)));
                    pending.push_back((to, ancestor));
                }
            }
        }
        result
    }

    fn describe_key(key: &InstanceKey, globals: &ResolvedGlobals, program: &Program) -> String {
        let arguments: Vec<_> = key
            .arguments
            .iter()
            .map(|ty| typing::display_type_in(ty, globals, true))
            .collect();
        format!(
            "{}::<{}>",
            program.functions[key.declaration.0].name.value,
            arguments.join(", ")
        )
    }

    fn describe_function(id: FunctionId, globals: &ResolvedGlobals, program: &Program) -> String {
        let function = &program.functions[id.0];
        let name = &function.name.value;
        let FunctionOwner::Impl(implementation) = function.owner else {
            return name.clone();
        };
        let implementation = &program.impls[implementation.0];
        let ty = globals
            .source_types
            .type_at(implementation.self_type.span())
            .expect("a selected impl has a collected implementation type");
        let ty = typing::display_type_in(ty, globals, true);
        match &implementation.trait_ref {
            Some(trait_ref) => format!("{}::<{ty}>::{name}", trait_ref.name.value),
            None => format!("{ty}.{name}"),
        }
    }

    fn reentry_diagnostics(
        &self,
        result: &Reentries<'_>,
        globals: &ResolvedGlobals,
        program: &Program,
        locate: Option<&dyn Fn(Span) -> String>,
    ) -> Vec<Diagnostic> {
        result
            .violations
            .iter()
            .map(|reentry| {
                let mut cursor = reentry.from;
                let mut incoming = Some(reentry.site);
                let mut path = vec![Self::describe_key(&reentry.key, globals, program)];
                loop {
                    let step = self.instance(cursor).map_or_else(
                        || Self::describe_function(cursor, globals, program),
                        |instance| Self::describe_key(&instance.key, globals, program),
                    );
                    let step = if cursor == reentry.ancestor {
                        if let Some(locate) = locate {
                            let ancestor = self.instance(cursor).unwrap();
                            format!("{step} (requested at {})", locate(ancestor.request_site))
                        } else {
                            step
                        }
                    } else {
                        step
                    };
                    let step = match incoming.and_then(|site| site.describe(locate)) {
                        Some(call) => format!("{step} --[{call}]"),
                        None => step,
                    };
                    path.push(step);
                    let Some((previous, site)) = result.paths[&(cursor, reentry.ancestor)] else {
                        break;
                    };
                    incoming = Some(site);
                    cursor = previous;
                }
                path.reverse();
                Diagnostic::new(
                    format!(
                        "generic function re-entry with different type arguments: {}",
                        path.join(" -> ")
                    ),
                    reentry.site.span,
                )
            })
            .collect()
    }
}

struct Reentry<'a> {
    from: FunctionId,
    ancestor: FunctionId,
    site: CallSite<'a>,
    key: InstanceKey,
}

#[derive(Default)]
struct Reentries<'a> {
    paths: HashMap<(FunctionId, FunctionId), Option<(FunctionId, CallSite<'a>)>>,
    violations: Vec<Reentry<'a>>,
    #[cfg(test)]
    scans: usize,
}

#[derive(Default)]
pub(in crate::semantic) struct InstanceAnalysis {
    pub(in crate::semantic) body_analyses: bodies::BodyTable,
    bodies: BTreeMap<FunctionId, Option<SemanticModel>>,
    inputs: Option<GlobalInputs>,
    instance_declarations: Vec<FunctionId>,
    pub(in crate::semantic) diagnostics: Vec<Diagnostic>,
    #[cfg(test)]
    scans: usize,
    #[cfg(test)]
    facts: usize,
    #[cfg(test)]
    edges: usize,
    #[cfg(test)]
    signature_counts: HashMap<FunctionId, (usize, usize)>,
}

impl InstanceAnalysis {
    pub(in crate::semantic) fn check_borrow_completion(
        &self,
        program: &Program,
    ) -> Vec<Diagnostic> {
        if !self.diagnostics.is_empty() {
            return Vec::new();
        }
        let mut diagnostics = Vec::new();
        let first_instance = program.functions.len() + program.extern_functions.len();
        for (&id, model) in &self.bodies {
            let declaration =
                id.0.checked_sub(first_instance)
                    .map_or(id, |index| self.instance_declarations[index]);
            let empty = moves::MoveCheck::default();
            let moves = model.as_ref().map_or(&empty, |model| &model.moves);
            let mut body_diagnostics = Vec::new();
            moves::check_completion(
                &program.functions[declaration.0].body,
                crate::types::BodyOwner::Concrete(id),
                moves,
                &self.body_analyses,
                &mut body_diagnostics,
            );
            diagnostics.extend(body_diagnostics);
        }
        diagnostics.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
        diagnostics
    }
    fn plan_evaluations(&mut self, program: &Program) {
        let first_instance = program.functions.len() + program.extern_functions.len();
        for (&id, body) in &mut self.bodies {
            let declaration =
                id.0.checked_sub(first_instance)
                    .map_or(id, |index| self.instance_declarations[index]);
            let body = body
                .as_mut()
                .expect("validated function must have a body model");
            evaluation::plan_bodies(
                std::slice::from_ref(&program.functions[declaration.0]),
                crate::semantic::extern_buffers::external_ids(program),
                Some(id),
                body,
                &mut self.body_analyses,
            );
        }
    }

    pub(in crate::semantic) fn into_codegen(mut self, program: &Program) -> FunctionInstances {
        self.plan_evaluations(program);
        let mut inputs = self.inputs.expect("instance checking prepares globals");
        let bodies: BTreeMap<_, _> = self
            .bodies
            .into_iter()
            .map(|(id, body)| (id, body.expect("validated function must have a body model")))
            .collect();
        let mut source_types: Vec<_> = inputs.globals.source_types.entries.iter().collect();
        source_types.sort_by_key(|(span, _)| span.start);
        let body_types = bodies.iter().flat_map(|(&id, body)| {
            body.used_types_of_id(id)
                .iter()
                .chain(body.evaluation_temp_requests().iter().map(|temp| &temp.ty))
        });
        inputs.definitions = crate::struct_graph::definition_order(
            &inputs.globals.structs,
            &inputs.globals.enums,
            &inputs.order,
            source_types
                .into_iter()
                .map(|(_, ty)| ty)
                .chain(body_types)
                .chain(self.body_analyses.concrete_literal_used_types()),
        );
        let mut semantic = build_body_model(inputs, AnalyzedBodies::default(), Default::default());
        semantic.body_analyses = self.body_analyses;
        FunctionInstances {
            semantic,
            bodies,
            declarations: self.instance_declarations,
        }
    }

    #[cfg(test)]
    pub(in crate::semantic) fn plan_for_test(
        &mut self,
        program: &Program,
    ) -> &BTreeMap<FunctionId, Option<SemanticModel>> {
        assert!(self.diagnostics.is_empty(), "{:?}", self.diagnostics);
        self.plan_evaluations(program);
        &self.bodies
    }
}

#[cfg(test)]
pub(in crate::semantic) fn check_instances(
    program: &Program,
    checked: Option<CheckedOperations>,
    static_bodies: &AnalyzedBodies,
    declaration_errors: &[Diagnostic],
    signature_errors: &SignatureErrors,
    locate: Option<&dyn Fn(Span) -> String>,
) -> InstanceAnalysis {
    check_instances_with_constants(
        program,
        checked,
        static_bodies,
        declaration_errors,
        signature_errors,
        locate,
        &Default::default(),
    )
}

#[cfg(test)]
pub(in crate::semantic) fn check_instances_with_constants(
    program: &Program,
    checked: Option<CheckedOperations>,
    static_bodies: &AnalyzedBodies,
    declaration_errors: &[Diagnostic],
    signature_errors: &SignatureErrors,
    locate: Option<&dyn Fn(Span) -> String>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
) -> InstanceAnalysis {
    check_instances_with_context(
        program,
        BodyCheckContext {
            checked_operations: checked,
            instance_typing: None,
            iterator_check: Default::default(),
        },
        static_bodies,
        declaration_errors,
        signature_errors,
        locate,
        facts,
    )
}

pub(in crate::semantic) fn check_instances_with_context(
    program: &Program,
    checking: BodyCheckContext<'_>,
    static_bodies: &AnalyzedBodies,
    declaration_errors: &[Diagnostic],
    signature_errors: &SignatureErrors,
    locate: Option<&dyn Fn(Span) -> String>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
) -> InstanceAnalysis {
    let mut result = InstanceAnalysis::default();
    let diagnostics = &mut result.diagnostics;
    let declarations = collect_prepared(program, facts, diagnostics);
    let raw = collect_function_declarations_with_constants(
        program,
        &declarations,
        &facts.index,
        diagnostics,
    );
    let mut builder = Builder::new(program, &declarations, diagnostics);
    builder.output.source_uses.bundled_io = checking.iterator_check.bundled_io();
    builder.output.source_uses.bundled_alloc = checking.iterator_check.bundled_alloc();
    builder.output.source_uses.bundled_string = checking.iterator_check.bundled_string();
    builder.output.source_uses.bundled_array = checking.iterator_check.bundled_array();
    builder.output.source_uses.formats = checking.iterator_check.formats.cloned();
    builder.output.standard_module = checking
        .checked_operations
        .map(|checked| checked.standard_module);
    builder.output.source_uses.concrete_check = true;
    builder
        .output
        .source_uses
        .set_function_scopes(program, &raw);
    builder.output.source_uses.invalid_match_scrutinees =
        static_bodies.matches.invalid_scrutinees.clone();
    builder.output.source_uses.invalid_match_patterns =
        static_bodies.matches.invalid_patterns.clone();
    builder.output.source_uses.invalid_match_guards = static_bodies.matches.invalid_guards.clone();
    let static_calls = static_bodies.direct_call_targets();
    let generic_targets = static_bodies.generic_call_targets();
    let trait_targets = static_bodies.deferred_trait_call_targets();
    let methods = static_bodies.method_call_resolutions();
    let mut iterator_calls: HashMap<FunctionId, Vec<_>> = HashMap::new();
    for (&body, calls) in &static_bodies.body_analyses.iterator_calls {
        let (crate::types::BodyOwner::Declaration(owner)
        | crate::types::BodyOwner::Concrete(owner)) = body.owner();
        iterator_calls.entry(owner).or_default().extend(calls);
    }
    builder.output.provenance.active = Some(TypeOwner::Declaration);
    super::super::uses::collect(program, &mut builder, diagnostics);
    if !program.traits.is_empty()
        || program
            .functions
            .iter()
            .flat_map(|function| &function.bounds)
            .any(|bounds| !bounds.is_empty())
    {
        // 実装型の ID は走査前に割り当て済みで、以後の型の追加でも変わらない。
        let mut discarded = Vec::new();
        builder.bound_globals = Some(
            function_check_inputs(
                program,
                &declarations,
                raw.clone(),
                builder.clone(),
                &mut discarded,
            )
            .globals,
        );
    }
    let mut worklist = Worklist::new(program);
    let mut concrete_errors = Vec::new();
    while let Some(id) = worklist.pending.pop_front() {
        let key = worklist.instance(id).map(|instance| instance.key.clone());
        let declaration = key.as_ref().map_or(id, |key| key.declaration);
        let definition = &program.functions[declaration.0];
        let scope = FunctionTypeScope {
            declaration,
            module: definition.module,
            parameters: &definition.type_parameters,
            concrete: key.as_ref().map(|key| key.arguments.as_slice()),
        };
        let active = key.as_ref().map(|_| id);
        builder.output.source_uses.active = active;
        builder.output.provenance.active =
            Some(active.map_or(TypeOwner::Declaration, TypeOwner::Function));
        let start = diagnostics.len();
        if key.is_some() {
            super::super::uses::collect_body(definition, &scope, &mut builder, diagnostics);
        }
        #[cfg(test)]
        let before = (builder.signature_builds, builder.signature_reuses);
        let deferred = super::super::uses::collect_body_calls(
            definition,
            &scope,
            &raw,
            &generic_targets,
            &mut builder,
            diagnostics,
        );
        if !deferred.is_empty() {
            let mut discarded = Vec::new();
            let mut schema_builder = builder.clone();
            schema_builder.output.source_uses.active = None;
            let mut snapshot = function_check_inputs(
                program,
                &declarations,
                raw.clone(),
                schema_builder,
                &mut discarded,
            );
            let named_sizes = function_size_limits(&mut snapshot, &mut discarded);
            let sizes = FunctionSizeLimits::new(&snapshot, named_sizes);
            for call in deferred {
                super::super::uses::prepare_call(
                    &mut builder,
                    &scope,
                    &raw,
                    call,
                    Some((&snapshot, &sizes)),
                    diagnostics,
                );
            }
        }
        #[cfg(test)]
        result.signature_counts.insert(
            id,
            (
                builder.signature_builds - before.0,
                builder.signature_reuses - before.1,
            ),
        );
        if let Some(id) = active {
            concrete_errors.extend(diagnostics.drain(start..).map(|error| (id, error)));
        }
        worklist.add_edges(
            id,
            definition,
            |expression, source| {
                if let Expression::MethodCall { name, .. } = expression {
                    return methods.get(&expression.span())?.target(
                        key.as_ref(),
                        &name.value,
                        builder.bound_globals.as_ref(),
                    );
                }
                static_calls.get(&expression.span()).copied().or_else(|| {
                    let trait_id = *trait_targets.get(&expression.span())?;
                    trait_call_dependency(
                        expression,
                        trait_id,
                        source,
                        builder.bound_globals.as_ref()?,
                    )
                })
            },
            iterator_calls.get(&declaration).map_or(&[], Vec::as_slice),
            &mut builder.output.source_uses,
            program,
        );
    }
    builder.output.source_uses.active = None;
    builder.output.provenance.active = None;
    let mut inputs = function_check_inputs(program, &declarations, raw, builder, diagnostics);
    register_signatures(&mut inputs, program, &worklist);
    let globals = &inputs.globals;
    for (offset, instance) in worklist.instances.iter().enumerate() {
        let signature = &globals.signatures[worklist.first_instance + offset];
        if let Some(bindings) = &globals.string
            && !bindings.valid_instance(&instance.key, signature, globals)
        {
            diagnostics.push(owned_string::invalid_bindings(program, bindings.module));
            return result;
        }
        if let Some(bindings) = &globals.array
            && !bindings.valid_instance(&instance.key, signature, globals)
        {
            diagnostics.push(owned_array::invalid_bindings(program, bindings.module));
            return result;
        }
    }
    let reentries = worklist.reentries();
    let oversized = check_sizes(&mut inputs, diagnostics);
    if inputs.globals.array.is_some() {
        inputs.globals.source_types.fixed_element_sizes = Some(oversized.clone());
    }
    let locator = owned_array::Locator {
        program,
        globals: &inputs.globals,
    };
    std::mem::take(&mut inputs.provenance).report(|owner, error| {
        let id = match owner {
            TypeOwner::Function(id) => Some(*id),
            TypeOwner::Signature(key) => worklist.keys.get(key).copied(),
            _ => None,
        };
        let error = match error {
            instances::TypeError::Located(error) => error,
            instances::TypeError::Element(element) => {
                match id.and_then(|id| Some((id, worklist.instance(id)?))) {
                    Some((id, instance)) => {
                        let body = locator.globals.source_types.instance_types.get(&id);
                        locator.in_function(
                            instance.key.declaration,
                            &instance.signature,
                            body.map_or(&[], Vec::as_slice),
                            &element,
                        )
                    }
                    None => locator.in_declarations(&element, None),
                }
            }
        };
        if let Some(id) = id {
            concrete_errors.push((id, error));
        } else {
            diagnostics.push(error);
        }
    });
    let mut declared: HashSet<_> = declaration_errors.iter().map(Diagnostic::key).collect();
    diagnostics.retain(|error| declared.insert(error.key()));
    inputs.globals.has_prior_diagnostics =
        !declaration_errors.is_empty() || !diagnostics.is_empty() || !concrete_errors.is_empty();
    let mut reported = HashSet::new();
    if !signature_errors.is_empty() {
        for call in inputs.globals.source_types.all_calls_mut() {
            if let Some(id) = call.instance
                && let Some(errors) = signature_errors.get(&call.explicit_span)
            {
                reported.extend(errors.iter().map(|error| (id, error.key())));
            }
        }
    }
    for (&id, edges) in &worklist.edges {
        let instance = worklist.instance(id);
        let declaration = instance.map_or(id, |instance| instance.key.declaration);
        let definition = &program.functions[declaration.0];
        let invalid_arguments = instance.is_some_and(|instance| {
            instance
                .key
                .arguments
                .iter()
                .any(|ty| !inputs.moves.type_is_valid(ty) || oversized.exceeded(ty))
        });
        let blocked = invalid_arguments
            || edges.iter().any(|edge| {
                edge.candidate
                    .as_ref()
                    .is_some_and(|key| !worklist.keys.contains_key(key))
            });
        let (body, errors, body_analyses) = check_body(
            id,
            definition,
            &inputs,
            blocked,
            BodyCheckContext {
                checked_operations: checking.checked_operations,
                instance_typing: instance.map(|instance| typing::InstanceTyping {
                    key: &instance.key,
                    resolutions: &methods,
                    declaration_bodies: &static_bodies.body_analyses,
                }),
                iterator_check: checking
                    .iterator_check
                    .with_declarations(&static_bodies.body_analyses),
            },
        );
        result.body_analyses.append(body_analyses);
        result.bodies.insert(id, body);
        if instance.is_some() {
            concrete_errors.extend(errors.into_iter().map(|error| (id, error)));
        } else {
            diagnostics.extend(
                errors
                    .into_iter()
                    .filter(|error| declared.insert(error.key())),
            );
        }
    }
    for (id, mut error) in concrete_errors {
        if declared.contains(&error.key()) || !reported.insert((id, error.key())) {
            continue;
        }
        let instance = worklist
            .instance(id)
            .expect("concrete error has an instance");
        let description = Worklist::describe_key(&instance.key, &inputs.globals, program);
        let request = locate.map_or_else(String::new, |locate| {
            format!(", requested at {}", locate(instance.request_site))
        });
        error.diagnostic.message = format!("{} (in {description}{request})", error.message);
        diagnostics.push(error);
    }
    diagnostics.extend(worklist.reentry_diagnostics(&reentries, &inputs.globals, program, locate));
    #[cfg(test)]
    {
        result.scans = reentries.scans;
        result.facts = reentries.paths.len();
        result.edges = worklist.edges.values().map(Vec::len).sum();
    }
    result.inputs = Some(inputs);
    result.instance_declarations = worklist
        .instances
        .into_iter()
        .map(|instance| instance.key.declaration)
        .collect();
    result
}

fn trait_call_dependency(
    expression: &Expression,
    trait_id: traits::TraitId,
    source: &SourceTypeUses,
    globals: &ResolvedGlobals,
) -> Option<FunctionId> {
    source.active?;
    let Expression::Call { function, .. } = expression else {
        unreachable!("deferred trait targets are recorded only on calls");
    };
    let Expression::TraitFunction {
        type_arguments,
        name,
        ..
    } = function.as_ref()
    else {
        unreachable!("deferred trait targets have a trait callee");
    };
    let ty = source.type_at(type_arguments[0].span())?;
    globals
        .traits
        .lookup(trait_id, ty)?
        .functions
        .get(&name.value)
        .copied()
}

fn check_sizes(inputs: &mut GlobalInputs, diagnostics: &mut Vec<Diagnostic>) -> FunctionSizeLimits {
    let sizes = function_size_limits(inputs, diagnostics);
    let oversized = FunctionSizeLimits::new(inputs, sizes);
    let globals = &mut inputs.globals;
    let poison = |ty: &mut ResolvedType| {
        if oversized.exceeded(ty) {
            *ty = ResolvedType::Unknown;
        }
    };
    for (_, ty) in globals.source_types.types_mut() {
        poison(ty);
    }
    for (_, ty) in &mut inputs.declarations.entries {
        poison(ty);
    }
    for signature in &mut globals.signatures {
        for parameter in &mut signature.params {
            poison(&mut parameter.ty);
        }
        poison(&mut signature.return_type);
    }
    for call in globals.source_types.all_calls_mut() {
        for ty in &mut call.type_arguments {
            poison(ty);
        }
        for parameter in &mut call.signature.params {
            poison(&mut parameter.ty);
        }
        poison(&mut call.signature.return_type);
        if call
            .type_arguments
            .iter()
            .any(ResolvedType::contains_unknown)
        {
            call.signature.return_type = ResolvedType::Unknown;
        }
    }
    oversized
}

fn register_signatures(inputs: &mut GlobalInputs, program: &Program, worklist: &Worklist<'_>) {
    for instance in &worklist.instances {
        let mut signature = instance.signature.clone();
        for ty in signature
            .params
            .iter_mut()
            .map(|parameter| &mut parameter.ty)
            .chain(std::iter::once(&mut signature.return_type))
        {
            if !inputs.moves.type_is_valid(ty) {
                *ty = ResolvedType::Unknown;
            }
        }
        inputs.globals.signatures.push(signature);
        inputs.globals.signature_spans.push(
            program.functions[instance.key.declaration.0]
                .name
                .token
                .span,
        );
    }
}

fn check_body(
    id: FunctionId,
    definition: &crate::ast::FunctionDef,
    inputs: &GlobalInputs,
    blocked: bool,
    checking: BodyCheckContext<'_>,
) -> (Option<SemanticModel>, Vec<Diagnostic>, bodies::BodyTable) {
    let mut inputs = inputs.clone();
    let is_instance = checking.instance_typing.is_some();
    if is_instance {
        inputs.globals.source_types.active = Some(id);
        inputs.declarations = DeclarationTypes::default();
        inputs.references = references::ReferenceTable::default();
        let signature = &inputs.globals.signatures[id.0];
        inputs
            .declarations
            .register(definition.name.token.span, signature.return_type.clone());
        for (parameter, ty) in definition.params.iter().zip(&signature.params) {
            if let Some(name) = parameter.binding_name() {
                inputs.declarations.register(name.token.span, ty.ty.clone());
                inputs
                    .references
                    .parameters
                    .push((name.token.span, ty.passing));
            }
        }
    }
    let mut diagnostics = Vec::new();
    let functions = std::slice::from_ref(definition);
    let mut bodies = analyze_body_group(
        (id, functions),
        &inputs.globals,
        &inputs.moves,
        &mut inputs.declarations,
        &mut inputs.references,
        &mut diagnostics,
        checking,
    );
    inputs
        .references
        .check_block(&definition.body, &mut diagnostics);
    let moves = moves::check_functions(
        (id, functions),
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
    let source_types = &inputs.globals.source_types;
    let source_ready = if is_instance {
        source_types
            .instance_types
            .get(&id)
            .is_none_or(|types| types.iter().all(|(_, ty)| !ty.contains_unknown()))
    } else {
        source_types.entries.iter().all(|(span, ty)| {
            span.start < definition.body.token.span.start
                || span.end > definition.body.close.end
                || !ty.contains_unknown()
        })
    };
    let ready = source_ready
        && !inputs
            .globals
            .source_types
            .active_calls()
            .is_some_and(|calls| {
                calls.iter().any(|(span, _)| {
                    definition.body.token.span.start <= span.start
                        && span.end <= definition.body.close.end
                        && !bodies.has_typed_call(*span)
                })
            })
        && bodies
            .used_types
            .iter()
            .flat_map(|(_, types)| types)
            .all(|ty| inputs.moves.type_is_valid(ty));
    let body_analyses = std::mem::take(&mut bodies.body_analyses);
    let model = (diagnostics.is_empty() && ready && !blocked)
        .then(|| build_body_model(inputs, bodies, moves));
    (model, diagnostics, body_analyses)
}

#[cfg(test)]
mod tests;
