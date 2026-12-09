use super::*;
use crate::semantic::moves::{MoveKinds, array_move_diagnostic};
use crate::types::TypeDefinition;

pub(in crate::semantic) struct FrozenTypes {
    pub(in crate::semantic) structs: Vec<StructSchema>,
    pub(in crate::semantic) enums: Vec<EnumSchema>,
    pub(in crate::semantic) struct_origins: Vec<ConcreteOrigin>,
    pub(in crate::semantic) enum_origins: Vec<ConcreteOrigin>,
    pub(in crate::semantic) singletons: Vec<Option<NamedTypeId>>,
    pub(in crate::semantic) source_uses: SourceTypeUses,
    pub(in crate::semantic::generic_types) provenance: TypeProvenance,
    pub(in crate::semantic) aggregate_uses: Vec<(Span, ResolvedType)>,
    pub(in crate::semantic) moves: MoveKinds,
    pub(in crate::semantic) order: Vec<NamedTypeId>,
    pub(in crate::semantic) definitions: Vec<TypeDefinition>,
}

impl FrozenTypes {
    pub(in crate::semantic) fn check_invariants(&self) {
        debug_assert_eq!(self.structs.len(), self.struct_origins.len());
        debug_assert_eq!(self.enums.len(), self.enum_origins.len());
        debug_assert_eq!(self.order.len(), self.structs.len() + self.enums.len());
        debug_assert!(
            self.order
                .iter()
                .all(|id| self.moves.type_is_valid(&id.resolved()))
        );
        debug_assert!(
            self.source_uses
                .entries
                .iter()
                .all(|(_, ty)| self.moves.type_is_valid(ty))
        );
        debug_assert!(self.definitions.len() >= self.order.len());
        for id in self.singletons.iter().flatten() {
            let origin = match id {
                NamedTypeId::Struct(id) => &self.struct_origins[id.0],
                NamedTypeId::Enum(id) => &self.enum_origins[id.0],
            };
            debug_assert!(origin.arguments.is_empty());
        }
    }
}

pub(in crate::semantic) fn freeze(
    program: &Program,
    mut instances: Instances,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<FrozenTypes> {
    let (moves, order) = validate(program, &mut instances, false, diagnostics);
    if !diagnostics.is_empty() {
        return None;
    }
    assert!(
        instances
            .entries
            .iter()
            .all(|entry| entry.state == InstanceState::Ready)
    );
    assert!(
        instances
            .source_uses
            .entries
            .iter()
            .all(|(_, ty)| moves.type_is_valid(ty))
    );
    assert!(
        instances
            .closed_uses
            .iter()
            .all(|usage| moves.type_is_valid(&usage.ty))
    );
    let mut local_types: Vec<_> = instances.source_uses.entries.iter().collect();
    local_types.sort_by_key(|(span, _)| span.start);
    let definitions = crate::struct_graph::definition_order(
        &instances.structs,
        &instances.enums,
        &order,
        local_types.into_iter().map(|(_, ty)| ty),
    );
    instances.source_uses.complete = true;
    let frozen = into_frozen(instances, moves, order, definitions);
    frozen.check_invariants();
    Some(frozen)
}

pub(in crate::semantic::generic_types) fn freeze_for_function_check(
    program: &Program,
    mut instances: Instances,
    diagnostics: &mut Vec<Diagnostic>,
) -> FrozenTypes {
    let declaration_check = !instances.source_uses.concrete_check;
    let (moves, _) = validate(program, &mut instances, declaration_check, diagnostics);
    for entry in &instances.entries {
        if entry.state == InstanceState::Failed {
            match entry.id {
                NamedTypeId::Struct(id) => instances.structs[id.0].fields.clear(),
                NamedTypeId::Enum(id) => instances.enums[id.0].variants.clear(),
            }
        }
    }
    let order = crate::struct_graph::build(&instances.structs, &instances.enums)
        .expect("failed schemas no longer have containment edges")
        .into_iter()
        .filter(|id| moves.type_is_valid(&id.resolved()))
        .collect();
    instances
        .aggregate_uses
        .retain(|(_, ty)| moves.type_is_valid(ty));
    check_substituted_signatures(&mut instances, &moves);
    into_frozen(instances, moves, order, Vec::new())
}

fn check_substituted_signatures(instances: &mut Instances, moves: &MoveKinds) {
    for call in instances.source_uses.all_calls_mut() {
        let poison_invalid = |ty: &mut ResolvedType| {
            if !ty.contains_unknown() && !moves.type_is_valid(ty) {
                *ty = ResolvedType::Unknown;
            }
        };
        for ty in &mut call.type_arguments {
            poison_invalid(ty);
        }
        for parameter in &mut call.signature.params {
            poison_invalid(&mut parameter.ty);
        }
        poison_invalid(&mut call.signature.return_type);
        if call
            .type_arguments
            .iter()
            .any(ResolvedType::contains_unknown)
        {
            call.signature.return_type = ResolvedType::Unknown;
        }
    }
}

fn into_frozen(
    instances: Instances,
    moves: MoveKinds,
    order: Vec<NamedTypeId>,
    definitions: Vec<TypeDefinition>,
) -> FrozenTypes {
    FrozenTypes {
        structs: instances.structs,
        enums: instances.enums,
        struct_origins: instances.struct_origins,
        enum_origins: instances.enum_origins,
        singletons: instances.singletons,
        source_uses: instances.source_uses,
        aggregate_uses: instances.aggregate_uses,
        provenance: instances.provenance,
        moves,
        order,
        definitions,
    }
}

fn validate(
    program: &Program,
    instances: &mut Instances,
    declarations_only: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> (MoveKinds, Vec<NamedTypeId>) {
    let mut moves = if declarations_only {
        MoveKinds::for_declarations(
            instances
                .struct_origins
                .iter()
                .map(|origin| {
                    let NamedTypeDeclId::Struct(index) = origin.declaration else {
                        unreachable!()
                    };
                    program.structs[index].move_span.is_some()
                })
                .collect(),
            instances
                .enum_origins
                .iter()
                .map(|origin| {
                    let NamedTypeDeclId::Enum(index) = origin.declaration else {
                        unreachable!()
                    };
                    program.enums[index].move_span.is_some()
                })
                .collect(),
            &instances.structs,
            &instances.enums,
        )
    } else {
        MoveKinds::of(program, &instances.structs, &instances.enums)
    };
    let already_failed: HashSet<_> = instances
        .entries
        .iter()
        .filter(|entry| entry.state == InstanceState::Failed)
        .map(|entry| entry.id)
        .collect();
    refresh_validity(instances, &mut moves);
    check_opaque_fields(program, instances, &moves, diagnostics);
    let check_aggregate_storage = |span, ty: &ResolvedType| {
        if let ResolvedType::Tuple(elements) = ty {
            return (elements
                .iter()
                .any(|element| moves.aggregate_element_is_forbidden(element))
                && !depends_on_failed(ty, &already_failed))
            .then(|| Diagnostic::new("tuple element types cannot contain move types", span));
        }
        let (ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. }) = ty else {
            unreachable!()
        };
        (!contains_forbidden_aggregate(element, &moves)
            && moves.aggregate_element_is_forbidden(element)
            && !depends_on_failed(ty, &already_failed))
        .then(|| array_move_diagnostic(span))
    };
    let mut seen = HashSet::new();
    diagnostics.extend(instances.aggregate_uses.iter().filter_map(|(span, ty)| {
        check_aggregate_storage(*span, ty).filter(|error| seen.insert(error.key()))
    }));
    instances
        .provenance
        .check_aggregates(check_aggregate_storage);
    for entry in &mut instances.entries {
        let invalid_argument = entry
            .origin
            .arguments
            .iter()
            .any(|ty| contains_forbidden_aggregate(ty, &moves));
        let invalid_storage = match entry.id {
            NamedTypeId::Struct(id) => instances.structs[id.0].fields.iter().any(|field| {
                contains_forbidden_aggregate(&field.ty, &moves) || moves.contains_opaque(&field.ty)
            }),
            NamedTypeId::Enum(id) => instances.enums[id.0]
                .variants
                .iter()
                .flat_map(|variant| &variant.payload)
                .any(|payload| contains_forbidden_aggregate(&payload.ty, &moves)),
        };
        if invalid_argument || invalid_storage {
            entry.state = InstanceState::Failed;
        }
    }
    instances.settle_failures();
    for entry in &instances.entries {
        if entry.state == InstanceState::Failed {
            match entry.id {
                NamedTypeId::Struct(id) => instances.structs[id.0].fields.clear(),
                NamedTypeId::Enum(id) => instances.enums[id.0].variants.clear(),
            }
        }
    }
    let order = match crate::struct_graph::build_with_cycles(&instances.structs, &instances.enums) {
        Ok(order) => order,
        Err(cycles) => {
            for (id, error) in cycles {
                if instances.provenance.active.is_some() || instances.source_uses.concrete_check {
                    instances.provenance.named_error(id, error);
                } else {
                    diagnostics.push(error);
                }
            }
            Vec::new()
        }
    };
    refresh_validity(instances, &mut moves);
    for entry in &mut instances.entries {
        if !moves.type_is_valid(&entry.id.resolved())
            || entry
                .origin
                .arguments
                .iter()
                .any(|ty| !moves.type_is_valid(ty))
        {
            entry.state = InstanceState::Failed;
        }
    }
    instances.settle_failures();
    refresh_validity(instances, &mut moves);
    for (_, ty) in instances.source_uses.types_mut() {
        if !moves.type_is_valid(ty) {
            *ty = ResolvedType::Unknown;
        }
    }
    for usage in &mut instances.closed_uses {
        if !moves.type_is_valid(&usage.ty) {
            usage.ty = ResolvedType::Unknown;
        }
    }
    (moves, order)
}

fn check_opaque_fields(
    program: &Program,
    instances: &mut Instances,
    moves: &MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen = HashSet::new();
    for entry in &instances.entries {
        let (NamedTypeId::Struct(id), NamedTypeDeclId::Struct(source)) =
            (entry.id, entry.origin.declaration)
        else {
            continue;
        };
        for (field, syntax) in instances.structs[id.0]
            .fields
            .iter()
            .zip(&program.structs[source].fields)
        {
            if moves.contains_opaque(&field.ty)
                && moves.type_is_valid(&field.ty)
                && entry.state != InstanceState::Failed
            {
                let span = if entry.origin.arguments.is_empty() {
                    syntax.field_type.span()
                } else {
                    let requesters = type_requesters(instances, entry.id);
                    instances
                        .source_uses
                        .entries
                        .iter()
                        .chain(instances.source_uses.instance_types.values().flatten())
                        .filter(|(_, ty)| {
                            !ty.contains_unknown() && depends_on_failed(ty, &requesters)
                        })
                        .map(|(span, _)| *span)
                        .chain(
                            instances
                                .closed_uses
                                .iter()
                                .filter(|usage| {
                                    !usage.ty.contains_unknown()
                                        && depends_on_failed(&usage.ty, &requesters)
                                })
                                .map(|usage| usage.span),
                        )
                        .min_by_key(|span| span.start)
                        .unwrap_or(syntax.field_type.span())
                };
                let error = crate::semantic::moves::opaque_field_diagnostic(span);
                if !seen.insert((entry.id, error.key())) {
                    continue;
                }
                if instances.provenance.active.is_some() || instances.source_uses.concrete_check {
                    instances.provenance.named_error(entry.id, error);
                } else {
                    diagnostics.push(error);
                }
            }
        }
    }
}

fn type_requesters(instances: &Instances, target: NamedTypeId) -> HashSet<NamedTypeId> {
    let mut requesters = HashSet::from([target]);
    loop {
        let mut changed = false;
        for entry in &instances.entries {
            if requesters.contains(&entry.id) {
                continue;
            }
            let depends =
                |ty: &ResolvedType| !ty.contains_unknown() && depends_on_failed(ty, &requesters);
            let storage_requests = match entry.id {
                NamedTypeId::Struct(id) => instances.structs[id.0]
                    .fields
                    .iter()
                    .any(|field| depends(&field.ty)),
                NamedTypeId::Enum(id) => instances.enums[id.0]
                    .variants
                    .iter()
                    .flat_map(|variant| &variant.payload)
                    .any(|payload| depends(&payload.ty)),
            };
            if storage_requests || entry.origin.arguments.iter().any(depends) {
                requesters.insert(entry.id);
                changed = true;
            }
        }
        if !changed {
            return requesters;
        }
    }
}

fn contains_forbidden_aggregate(ty: &ResolvedType, moves: &MoveKinds) -> bool {
    match ty {
        ResolvedType::Tuple(elements) => elements
            .iter()
            .any(|element| moves.aggregate_element_is_forbidden(element)),
        ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
            moves.aggregate_element_is_forbidden(element)
        }
        _ => false,
    }
}

fn refresh_validity(instances: &Instances, moves: &mut MoveKinds) {
    let mut structs = vec![false; instances.structs.len()];
    let mut enums = vec![false; instances.enums.len()];
    for entry in &instances.entries {
        let ready = entry.state == InstanceState::Ready;
        match entry.id {
            NamedTypeId::Struct(id) => structs[id.0] = ready,
            NamedTypeId::Enum(id) => enums[id.0] = ready,
        }
    }
    moves.refresh_validity_with_allowed(&instances.structs, &instances.enums, &structs, &enums);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn build(source: &str) -> (Program, Instances, Vec<Diagnostic>) {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let mut diagnostics = Vec::new();
        let declarations = crate::semantic::generic_types::collect(&program, &mut diagnostics);
        let instances = instantiate(&program, &declarations, &mut diagnostics);
        (program, instances, diagnostics)
    }

    fn parameter_type<'a>(
        program: &Program,
        instances: &'a Instances,
        index: usize,
    ) -> &'a ResolvedType {
        instances
            .source_uses
            .type_at(program.functions[0].params[index].param_type.span())
            .unwrap()
    }

    #[test]
    fn copy_move_and_phantom_instances_freeze_with_storage_based_classification() {
        let (program, instances, mut diagnostics) = build(concat!(
            "#[move] struct Owned {} struct Box<T> { value: T } struct Ph<T> {} ",
            "enum Maybe<T> { None, Some(T) } #[move] struct Mark<T> {} #[move] enum Marked<T> { Empty } ",
            "fn f(a: Box<i32>, b: Box<Owned>, c: Ph<Owned>, d: Maybe<bool>, e: Maybe<Owned>, f: Mark<bool>, g: Marked<i32>, h: [Ph<Owned>; 2]) {}",
        ));
        let spans: Vec<_> = program.functions[0]
            .params
            .iter()
            .map(|p| p.param_type.span())
            .collect();
        let frozen = freeze(&program, instances, &mut diagnostics).unwrap();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        for (span, expected) in spans
            .into_iter()
            .zip([false, true, false, false, true, true, true, false])
        {
            let ty = frozen.source_uses.type_at(span).unwrap();
            assert_eq!(frozen.moves.contains_move(ty), expected);
            assert!(frozen.moves.type_is_valid(ty));
        }
    }

    #[test]
    fn an_invalid_instance_does_not_invalidate_another_at_the_same_template_span() {
        let (program, mut instances, mut diagnostics) = build(concat!(
            "#[move] struct Owned {} struct Wrap<T> { values: [T; 1] } struct Ph<T> {} ",
            "fn f(a: Wrap<Owned>, b: Wrap<i32>, c: Wrap<Owned>, d: Ph<Wrap<Owned>>, e: Ph<Owned>) {}",
        ));
        let (moves, _) = validate(&program, &mut instances, false, &mut diagnostics);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "array element types cannot contain move types"
        );
        for index in [0, 2, 3] {
            assert_eq!(
                parameter_type(&program, &instances, index),
                &ResolvedType::Unknown
            );
        }
        for index in [1, 4] {
            let ty = parameter_type(&program, &instances, index);
            assert!(moves.type_is_valid(ty));
            assert!(!moves.contains_move(ty));
        }
    }

    #[test]
    fn cycles_are_diagnosed_before_validity_and_propagate_through_phantom_arguments() {
        let (program, mut instances, mut diagnostics) = build(concat!(
            "struct A<T> { value: A<T> } struct Ph<T> {} ",
            "fn f(a: Ph<A<i32>>, b: Ph<i32>) {}",
        ));
        let (moves, order) = validate(&program, &mut instances, false, &mut diagnostics);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("recursive value containment")
        );
        assert!(order.is_empty());
        assert_eq!(
            parameter_type(&program, &instances, 0),
            &ResolvedType::Unknown
        );
        assert!(moves.type_is_valid(parameter_type(&program, &instances, 1)));
        assert!(freeze(&program, instances, &mut diagnostics).is_none());
    }

    #[test]
    fn failed_expansion_does_not_add_a_derived_cycle_diagnostic() {
        let (program, instances, mut diagnostics) = build(concat!(
            "struct A<T> { b: B<T>, bad: G<T> } struct B<T> { a: A<T> } ",
            "struct G<T> { value: G<[T; 1]> } fn f(a: A<i32>) {}",
        ));
        assert!(freeze(&program, instances, &mut diagnostics).is_none());
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("unbounded generic type expansion")
        );
    }

    #[test]
    fn nested_arrays_report_the_innermost_source_and_keep_independent_errors() {
        let source = concat!(
            "#[move] struct Owned {} struct Ph<T> {} ",
            "fn f(a: Ph<[[Owned; 1]; 2]>, b: [Owned; 3], c: Ph<Owned>) {}",
        );
        let (program, mut instances, mut diagnostics) = build(source);
        let (moves, _) = validate(&program, &mut instances, false, &mut diagnostics);
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        let sites: Vec<_> = diagnostics
            .iter()
            .map(|d| &source[d.span.start..d.span.end])
            .collect();
        assert_eq!(sites, ["[Owned; 1]", "[Owned; 3]"]);
        assert_eq!(
            parameter_type(&program, &instances, 0),
            &ResolvedType::Unknown
        );
        assert_eq!(
            parameter_type(&program, &instances, 1),
            &ResolvedType::Unknown
        );
        assert!(moves.type_is_valid(parameter_type(&program, &instances, 2)));
    }

    #[test]
    fn array_and_value_cycles_are_not_silenced_by_phantom_failure_propagation() {
        for definitions in [
            "#[move] struct A<T> { values: [A<T>; 1] }",
            "struct A<T> { values: [Ph<A<T>>; 1] } #[move] struct Ph<T> {}",
        ] {
            let source = format!("{definitions} fn f(p: A<i32>) {{}}");
            let (program, instances, mut diagnostics) = build(&source);
            assert!(freeze(&program, instances, &mut diagnostics).is_none());
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(
                diagnostics[0].message,
                "array element types cannot contain move types"
            );
        }
    }

    #[test]
    fn finite_phantom_keys_and_array_definition_dependencies_freeze() {
        for source in [
            "struct A<T> { value: Ph<A<T>> } struct Ph<T> {} fn f(p: A<i32>) {}",
            "struct P<T,U> { value: Ph<P<U,T>> } struct Ph<T> {} fn f(p: P<i32,bool>) {}",
            "struct G<T> { value: G<[T;1]> } struct Box<T> { value: T } fn f(a:[Box<i32>;2],b:[Box<bool>;1]) {}",
        ] {
            let (program, instances, mut diagnostics) = build(source);
            let frozen = freeze(&program, instances, &mut diagnostics).unwrap();
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            for (index, definition) in frozen.definitions.iter().enumerate() {
                if let TypeDefinition::Array(ResolvedType::Array { element, .. }) = definition {
                    let ResolvedType::Struct(id) = **element else {
                        panic!("expected a struct element")
                    };
                    assert!(frozen.definitions[..index].contains(&TypeDefinition::Struct(id)));
                }
            }
        }
    }
}
