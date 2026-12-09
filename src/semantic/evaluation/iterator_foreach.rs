use super::*;
use crate::semantic::iterator_for::{Receiver, ResolvedHeader};
use crate::types::{
    IteratorPlacePlan, IteratorProjection, IteratorProjectionKind, ReferencePlacePath,
};

pub(super) fn plan(
    site: Span,
    expression: &Expression,
    typed: &ResolvedHeader,
    model: &super::super::SemanticModel,
) -> IteratorForEachPlan {
    let selected = &typed.selected;
    let request = |role, ty, kind| EvaluationTempRequest {
        key: key(site, role, 0),
        ty,
        kind,
    };
    let address = request(
        TempRole::IteratorPlace,
        selected.receiver_type.clone(),
        EvaluationTempKind::PlacePointer,
    );
    let receiver = match &selected.receiver {
        Receiver::Place(reference) => {
            assert_eq!(reference.access, ReferenceAccess::Mutable);
            IteratorReceiverPlan::Place(place_plan(expression, &reference.path, &address, model))
        }
        Receiver::Owned => IteratorReceiverPlan::Owned(request(
            TempRole::IteratorOwned,
            selected.receiver_type.clone(),
            EvaluationTempKind::Value,
        )),
    };
    IteratorForEachPlan {
        body: typed.body,
        site,
        expression: expression.span(),
        receiver,
        address,
        next: selected.next.function,
        result: request(
            TempRole::IteratorResult,
            ResolvedType::Enum(selected.next.option),
            EvaluationTempKind::Value,
        ),
        some: selected.next.some,
        none: selected.next.none,
        payload: selected.next.payload.clone(),
        pattern: typed.pattern.clone(),
    }
}

fn place_plan(
    expression: &Expression,
    path: &ReferencePlacePath,
    address: &EvaluationTempRequest,
    model: &super::super::SemanticModel,
) -> IteratorPlacePlan {
    assert_eq!(model.references.place_path(expression).as_ref(), Some(path));
    let mut reversed = Vec::new();
    let mut root = expression;
    loop {
        let base = match root {
            Expression::IndexAccess { array, .. } => array,
            Expression::MemberAccess { object, .. } => object,
            Expression::Identifier(_) => break,
            _ => unreachable!("iterator place must have a binding as its root"),
        };
        reversed.push(root);
        root = base;
    }

    let site = address.key.owner;
    let mut base_ty = model.resolved_type_at(path.root_declaration).clone();
    let root_storage = (!reversed.is_empty()).then(|| EvaluationTempRequest {
        key: key(site, TempRole::IteratorProjectionBase, 0),
        kind: if matches!(base_ty, ResolvedType::Slice { .. }) {
            EvaluationTempKind::Value
        } else {
            EvaluationTempKind::PlacePointer
        },
        ty: base_ty.clone(),
    });
    let count = reversed.len();
    let mut projections = Vec::with_capacity(count);
    for (ordinal, projection) in reversed.into_iter().rev().enumerate() {
        let access = projection.span();
        let (kind, ty) = match projection {
            Expression::MemberAccess { member, .. } => {
                let ty = match &base_ty {
                    ResolvedType::Struct(id) => {
                        &model.struct_schema(*id).field(&member.value).unwrap().ty
                    }
                    ResolvedType::Tuple(elements) => {
                        &elements[member.value.parse::<usize>().unwrap()]
                    }
                    _ => unreachable!("iterator field must belong to a struct or tuple"),
                };
                (
                    IteratorProjectionKind::Field(member.value.clone()),
                    ty.clone(),
                )
            }
            Expression::IndexAccess { index, .. } => {
                let candidate = unique_at(&model.evaluation_candidates.accesses, access);
                assert_eq!(candidate.array.ty, base_ty);
                assert_eq!(candidate.index.span, index.span());
                (
                    IteratorProjectionKind::Index {
                        expression: index.span(),
                        value: EvaluationTempRequest {
                            key: key(site, TempRole::IteratorIndex, ordinal),
                            ty: candidate.index.ty.clone(),
                            kind: EvaluationTempKind::Value,
                        },
                        bounds: *model
                            .bounds_site_at(access)
                            .expect("typed iterator index has a bounds decision"),
                    },
                    candidate.result.clone(),
                )
            }
            _ => unreachable!("iterator projection must be a field or an index"),
        };
        base_ty = ty.clone();
        let address = if ordinal + 1 == count {
            address.clone()
        } else {
            EvaluationTempRequest {
                key: key(site, TempRole::IteratorProjection, ordinal),
                ty,
                kind: EvaluationTempKind::PlacePointer,
            }
        };
        projections.push(IteratorProjection {
            site: access,
            kind,
            address,
        });
    }
    assert_eq!(base_ty, address.ty);
    IteratorPlacePlan {
        path: path.clone(),
        root: root.span(),
        root_reference: model.reference_parameter_use_at(root.span()),
        root_storage,
        projections,
    }
}

pub(super) fn requests(plan: &IteratorForEachPlan) -> Vec<EvaluationTempRequest> {
    let mut requests = vec![plan.address.clone(), plan.result.clone()];
    match &plan.receiver {
        IteratorReceiverPlan::Owned(value) => requests.push(value.clone()),
        IteratorReceiverPlan::Place(place) => {
            requests.extend(place.root_storage.clone());
            for projection in &place.projections {
                if projection.address.key != plan.address.key {
                    requests.push(projection.address.clone());
                }
                if let IteratorProjectionKind::Index { value, .. } = &projection.kind {
                    requests.push(value.clone());
                }
            }
        }
    }
    requests
}

pub(super) fn index_base_at(table: &EvaluationTable, site: Span) -> Option<&EvaluationTempRequest> {
    table.iterator_foreach.iter().find_map(|plan| {
        let IteratorReceiverPlan::Place(place) = &plan.receiver else {
            return None;
        };
        let bases = place
            .root_storage
            .iter()
            .chain(place.projections.iter().map(|stage| &stage.address));
        place
            .projections
            .iter()
            .zip(bases)
            .find_map(|(stage, base)| {
                (stage.site == site && matches!(stage.kind, IteratorProjectionKind::Index { .. }))
                    .then_some(base)
            })
    })
}

#[cfg(test)]
mod tests;
