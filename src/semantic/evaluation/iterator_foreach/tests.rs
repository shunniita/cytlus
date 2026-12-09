use super::*;
use crate::semantic::iterator_for::tests::{CURSOR, check_worklist};
use crate::types::PropagationAction;
use crate::types::{BodyId, BodyOwner, BoundsLength, FunctionId};

fn span(source: &str, text: &str) -> Span {
    let start = source.find(text).unwrap();
    Span::new(start, start + text.len())
}

#[test]
fn iterator_plans_and_typed_temporaries_belong_to_each_concrete_body() {
    let source = format!(
        "{CURSOR}
        fn scan<T>(argument: T) {{
            let mut cursor = make();
            for item in cursor {{ let value: i32 = item; }}
            let run = fn() -> i32 {{ for _ in make() {{}} return 0; }};
            run();
        }}
        fn main() {{ scan::<i32>(0); scan::<bool>(true); }}"
    );
    let (loaded, _, errors, mut checked) = check_worklist(&source);
    assert!(errors.is_empty(), "{errors:?}");
    let program = &loaded.program;
    let next = FunctionId(
        program
            .functions
            .iter()
            .position(|f| f.name.value == "next")
            .unwrap(),
    );
    let root_site = span(&source, "for item in cursor");
    let child_site = span(&source, "for _ in make()");
    let models = checked.plan_for_test(program);
    let first_instance = program.functions.len() + program.extern_functions.len();
    let mut checked_children = 0;
    for (&id, model) in models {
        if id.0 < first_instance {
            continue;
        }
        let model = model.as_ref().unwrap();
        let [root] = model.evaluation.iterator_foreach.as_slice() else {
            panic!("expected one plan in {id:?}");
        };
        assert_eq!(root.body, BodyId::Function(BodyOwner::Concrete(id)));
        assert_eq!(root.site, root_site);
        let IteratorReceiverPlan::Place(place) = &root.receiver else {
            panic!("expected a place plan");
        };
        assert_eq!(place.path.root_declaration, span(&source, "cursor"));
        assert!(place.projections.is_empty());
        assert!(place.root_storage.is_none());
        assert_eq!(root.pattern.bindings.len(), 1);
        let item_type = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };
        assert_eq!(root.pattern.bindings[0].ty, item_type);
        let [(&child_id, child)] = model.literal_models.iter().collect::<Vec<_>>()[..] else {
            panic!("expected one literal model");
        };
        let BodyId::Literal { owner, .. } = child_id else {
            panic!("expected a child body");
        };
        assert_eq!(owner, BodyOwner::Concrete(id));
        let [owned] = child.evaluation.iterator_foreach.as_slice() else {
            panic!("expected one child plan");
        };
        assert_eq!(owned.site, child_site);
        assert_eq!(owned.body, child_id);
        let IteratorReceiverPlan::Owned(value) = &owned.receiver else {
            panic!("expected an owned plan");
        };
        assert_eq!(value.ty, owned.address.ty);
        assert_eq!(value.kind, EvaluationTempKind::Value);
        assert!(owned.pattern.bindings.is_empty());
        assert_eq!(
            child
                .evaluation
                .temp_requests()
                .iter()
                .filter(|r| r.key.owner == child_site)
                .count(),
            3
        );
        assert_eq!(
            model
                .evaluation
                .temp_requests()
                .iter()
                .filter(|r| r.key.owner == root_site)
                .count(),
            2
        );
        assert!(
            !model
                .evaluation
                .temp_requests()
                .iter()
                .any(|request| request.key.owner == child_site)
        );
        for plan in [root, owned] {
            assert_eq!(plan.next, next);
            assert_eq!(plan.payload, item_type);
            assert_eq!(plan.result.ty, model.signatures[next.0].return_type);
            assert_eq!(plan.result.kind, EvaluationTempKind::Value);
            assert_eq!(plan.address.ty, model.signatures[next.0].params[0].ty);
            assert_eq!(plan.address.kind, EvaluationTempKind::PlacePointer);
            let ResolvedType::Enum(option) = plan.result.ty else {
                panic!("expected Option");
            };
            assert_eq!(
                model.enum_schema(option).variant("Some").unwrap().id,
                plan.some
            );
            assert_eq!(
                model.enum_schema(option).variant("None").unwrap().id,
                plan.none
            );
        }
        checked_children += 1;
    }
    assert_eq!(checked_children, 2);
}

#[test]
fn iterator_place_captures_each_field_and_index_in_order() {
    let source = format!(
        "{CURSOR}
        struct Cell {{ cursors: [Cursor; 2] }}
        fn scan(grid: &mut [Cell; 2], i: i32) {{
            for value in grid[i].cursors[0] {{}}
            for _ in grid[0].cursors {{}}
            for i in 0..2 {{}}
        }}
        fn main() {{}}"
    );
    let (loaded, _, errors, mut checked) = check_worklist(&source);
    assert!(errors.is_empty(), "{errors:?}");
    let program = &loaded.program;
    let scan = FunctionId(
        program
            .functions
            .iter()
            .position(|f| f.name.value == "scan")
            .unwrap(),
    );
    let model = checked.plan_for_test(program)[&scan].as_ref().unwrap();
    let table = &model.evaluation;
    let [plan] = table.iterator_foreach.as_slice() else {
        panic!("expected one iterator plan");
    };
    let IteratorReceiverPlan::Place(place) = &plan.receiver else {
        panic!("expected a place");
    };
    let reference = place.root_reference.unwrap();
    assert_eq!(reference.declaration, span(&source, "grid"));
    assert_eq!(reference.access, ReferenceAccess::Mutable);
    assert_eq!(place.path.root_declaration, reference.declaration);
    assert_eq!(place.root.start, plan.expression.start);
    assert_eq!(&source[place.root.start..place.root.end], "grid");
    let [outer, field, inner] = place.projections.as_slice() else {
        panic!("expected the three stages of grid[i].cursors[0]");
    };
    assert_eq!(outer.site, span(&source, "grid[i]"));
    assert_eq!(field.site, span(&source, "grid[i].cursors"));
    assert_eq!(inner.site, plan.expression);
    let base = place.root_storage.as_ref().unwrap();
    let ResolvedType::Array { element, length: 2 } = &base.ty else {
        panic!("expected the referenced array");
    };
    assert_eq!(*element.as_ref(), outer.address.ty);
    assert_eq!(
        field.kind,
        IteratorProjectionKind::Field("cursors".to_owned())
    );
    assert_eq!(
        field.address.ty,
        ResolvedType::Array {
            element: Box::new(plan.address.ty.clone()),
            length: 2
        }
    );
    assert_eq!(inner.address, plan.address);
    for (stage, subscript, bounds) in [
        (
            outer,
            "i",
            BoundsSite::Runtime {
                signed: true,
                length: BoundsLength::Fixed(2),
            },
        ),
        (inner, "0", BoundsSite::Constant),
    ] {
        let IteratorProjectionKind::Index {
            expression,
            value,
            bounds: actual,
        } = &stage.kind
        else {
            panic!("expected an index stage");
        };
        assert_eq!(&source[expression.start..expression.end], subscript);
        assert_eq!(*actual, bounds);
        assert!(value.ty.is_integer());
        assert_eq!(value.kind, EvaluationTempKind::Value);
        assert!(table.temp_requests().contains(value));
    }
    for request in [base, &outer.address, &field.address, &inner.address] {
        assert_eq!(request.kind, EvaluationTempKind::PlacePointer);
        assert!(table.temp_requests().contains(request));
    }
    assert!(
        !table
            .plans_at(plan.expression)
            .iter()
            .any(|plan| matches!(plan, EvaluationPlan::ReadAccess { .. }))
    );
    assert!(!table.temp_requests().iter().any(|request| {
        request.key.owner == plan.site
            && request.kind == EvaluationTempKind::Value
            && matches!(request.ty, ResolvedType::Array { .. })
    }));

    let [(_, array), (_, range)] = table.foreach.as_slice() else {
        panic!("expected the two legacy loops");
    };
    let ForEachSourcePlan::Array { ty, snapshot, .. } = &array.source else {
        panic!("expected an array plan");
    };
    assert_eq!(*ty, field.address.ty);
    assert!(table.temp_requests().contains(&EvaluationTempRequest {
        key: *snapshot,
        ty: ty.clone(),
        kind: EvaluationTempKind::Value,
    }));
    assert!(matches!(range.source, ForEachSourcePlan::Range { .. }));
}

#[test]
fn iterator_statement_coverage_checks_plans_and_typed_requests() {
    let source = format!("{CURSOR} fn main() {{ for _ in make() {{}} }}");
    let (loaded, _, errors, mut checked) = check_worklist(&source);
    assert!(errors.is_empty(), "{errors:?}");
    let program = &loaded.program;
    let facts = checked.body_analyses.clone();
    let main = program
        .functions
        .iter()
        .position(|f| f.name.value == "main")
        .unwrap();
    let root = BodyId::Function(BodyOwner::Concrete(FunctionId(main)));
    let roots = [(root, &program.functions[main].body)];
    let model = checked.plan_for_test(program)[&FunctionId(main)]
        .as_ref()
        .unwrap();
    let valid = &model.evaluation;
    valid.validate_blocks(&roots, model, &facts);
    for change in 0..6 {
        let mut table = valid.clone();
        let address = &valid.iterator_foreach[0].address;
        match change {
            0 => table.iterator_foreach.clear(),
            1 => table
                .iterator_foreach
                .push(valid.iterator_foreach[0].clone()),
            2 => table.requests.retain(|request| request.key != address.key),
            3 => table.requests.push(address.clone()),
            4 => {
                let mut extra = address.clone();
                extra.key.ordinal += 1;
                table.requests.push(extra);
            }
            _ => {
                table
                    .requests
                    .iter_mut()
                    .find(|request| request.key == address.key)
                    .unwrap()
                    .ty = ResolvedType::Bool
            }
        }
        assert!(
            std::panic::catch_unwind(|| table.validate_blocks(&roots, model, &facts)).is_err(),
            "{change}"
        );
    }
}

#[test]
fn iterator_index_propagation_uses_the_address_after_the_previous_bounds_check() {
    let source = format!(
        "{CURSOR}
        fn bad() -> i32 {{ return 2; }}
        fn fallible() -> std.Result<i32, i32> {{ return std.Result::<i32, i32>::Err(1); }}
        fn make_result() -> std.Result<Cursor, i32> {{ return std.Result::<Cursor, i32>::Ok(make()); }}
        fn scan(grid: &mut [[Cursor; 2]; 2], indices: &[i32; 2]) -> std.Result<i32, i32> {{
            for _ in grid[bad()][fallible()?] {{}}
            for _ in grid[bad()][indices[fallible()?]] {{}}
            for _ in make_result()? {{}}
            return std.Result::<i32, i32>::Ok(0);
        }}
        fn main() {{}}"
    );
    let (loaded, _, errors, mut checked) = check_worklist(&source);
    assert!(errors.is_empty(), "{errors:?}");
    let program = &loaded.program;
    let scan = FunctionId(
        program
            .functions
            .iter()
            .position(|f| f.name.value == "scan")
            .unwrap(),
    );
    let model = checked.plan_for_test(program)[&scan].as_ref().unwrap();
    let table = &model.evaluation;
    let [direct, nested, owned] = table.iterator_foreach.as_slice() else {
        panic!("expected three iterator plans");
    };
    for plan in [direct, nested] {
        let IteratorReceiverPlan::Place(place) = &plan.receiver else {
            panic!("expected a place");
        };
        let [first, second] = place.projections.as_slice() else {
            panic!("expected two index stages");
        };
        let IteratorProjectionKind::Index {
            expression: first_index,
            bounds,
            ..
        } = &first.kind
        else {
            panic!("expected the first index stage");
        };
        assert_eq!(&source[first_index.start..first_index.end], "bad()");
        assert_eq!(
            *bounds,
            BoundsSite::Runtime {
                signed: true,
                length: BoundsLength::Fixed(2)
            }
        );
        let IteratorProjectionKind::Index {
            expression: second_index,
            value,
            ..
        } = &second.kind
        else {
            panic!("expected the second index stage");
        };
        let PropagationAction::Index { base, index } =
            &table.propagation_at(second.site).unwrap().action
        else {
            panic!("expected a propagation index action");
        };
        assert_eq!(base.expression, first.site);
        assert_eq!(base.storage.as_ref(), Some(&first.address));
        assert_eq!(first.address.kind, EvaluationTempKind::PlacePointer);
        assert_eq!(*index, *second_index);
        assert_eq!(second.address, plan.address);
        assert_eq!(plan.address.kind, EvaluationTempKind::PlacePointer);
        assert_eq!(plan.address.ty, model.signatures[plan.next.0].params[0].ty);
        assert!(table.temp_requests().contains(value));
        assert_eq!(
            table
                .temp_requests()
                .iter()
                .filter(|request| request.key == first.address.key)
                .count(),
            1
        );
        assert!(
            !table
                .plans_at(second.site)
                .iter()
                .any(|plan| matches!(plan, EvaluationPlan::ReadAccess { .. }))
        );
    }

    let question = table.propagation_at(span(&source, "fallible()?")).unwrap();
    assert_eq!(question.body, direct.body);
    assert!(matches!(question.action, PropagationAction::Input { .. }));
    let read = table
        .propagation_at(span(&source, "indices[fallible()?]"))
        .unwrap();
    let PropagationAction::Index { base, index } = &read.action else {
        panic!("expected a separate read within the iterator index");
    };
    assert_eq!(
        base.storage.as_ref().unwrap().kind,
        EvaluationTempKind::ReadOnlyPlacePointer
    );
    assert!(matches!(
        table.propagation_at(*index).unwrap().action,
        PropagationAction::Input { .. }
    ));
    let IteratorReceiverPlan::Owned(value) = &owned.receiver else {
        panic!("expected an owned value");
    };
    assert_eq!(value.kind, EvaluationTempKind::Value);
    assert!(matches!(
        table.propagation_at(owned.expression).unwrap().action,
        PropagationAction::Input { .. }
    ));
}

#[test]
fn iterator_index_of_mutable_slice_keeps_the_descriptor_and_element_address() {
    let source = format!(
        "{CURSOR}
        fn fallible() -> std.Result<i32, i32> {{ return std.Result::<i32, i32>::Ok(0); }}
        fn scan(cursors: &mut [Cursor]) -> std.Result<i32, i32> {{
            for _ in cursors[fallible()?] {{}}
            return std.Result::<i32, i32>::Ok(0);
        }}
        fn main() {{}}"
    );
    let (loaded, _, errors, mut checked) = check_worklist(&source);
    assert!(errors.is_empty(), "{errors:?}");
    let program = &loaded.program;
    let scan = FunctionId(
        program
            .functions
            .iter()
            .position(|f| f.name.value == "scan")
            .unwrap(),
    );
    let model = checked.plan_for_test(program)[&scan].as_ref().unwrap();
    let table = &model.evaluation;
    let plan = &table.iterator_foreach[0];
    let IteratorReceiverPlan::Place(place) = &plan.receiver else {
        panic!("expected a place");
    };
    let base = place.root_storage.as_ref().unwrap();
    assert_eq!(base.kind, EvaluationTempKind::Value);
    assert_eq!(
        base.ty,
        ResolvedType::Slice {
            element: Box::new(plan.address.ty.clone()),
            access: ReferenceAccess::Mutable,
        }
    );
    let [stage] = place.projections.as_slice() else {
        panic!("expected one index stage");
    };
    assert!(matches!(stage.kind, IteratorProjectionKind::Index {
        bounds: BoundsSite::Runtime { length: BoundsLength::Slice(slice), .. }, ..
    } if slice == place.root));
    assert_eq!(stage.address.kind, EvaluationTempKind::PlacePointer);
    let PropagationAction::Index {
        base: propagated, ..
    } = &table.propagation_at(stage.site).unwrap().action
    else {
        panic!("expected an index action");
    };
    assert_eq!(propagated.storage.as_ref(), Some(base));
}
