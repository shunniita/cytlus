use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(in crate::semantic::generic_types) enum TypeOwner {
    Declaration,
    DeferredSignature,
    Call(Span),
    CallSignatureAggregate(Span),
    Function(FunctionId),
    Signature(super::super::functions::InstanceKey),
    Named(NamedTypeId),
}

#[derive(Debug, Default, Clone)]
pub(in crate::semantic) struct TypeProvenance {
    pub(in crate::semantic::generic_types) active: Option<TypeOwner>,
    uses: HashMap<TypeOwner, TypeUses>,
    order: Vec<TypeOwner>,
}

#[derive(Debug, Default, Clone)]
struct TypeUses {
    requests: Vec<NamedTypeId>,
    aggregates: Vec<(Span, ResolvedType)>,
    errors: Vec<Diagnostic>,
}

impl TypeProvenance {
    fn uses(&mut self, owner: TypeOwner) -> &mut TypeUses {
        self.uses.entry(owner.clone()).or_insert_with(|| {
            self.order.push(owner);
            TypeUses::default()
        })
    }

    pub(super) fn record_request(&mut self, id: NamedTypeId) {
        if let Some(owner) = self.active.clone() {
            self.uses(owner).requests.push(id);
        }
    }

    pub(super) fn record_aggregate(&mut self, usage: &(Span, ResolvedType)) -> bool {
        let Some(owner) = self.active.clone() else {
            return false;
        };
        if owner == TypeOwner::Declaration {
            return false;
        }
        self.uses(owner).aggregates.push(usage.clone());
        true
    }

    pub(super) fn capture(&mut self, errors: &mut Vec<Diagnostic>, start: usize) {
        if errors.len() > start
            && let Some(owner) = self.active.clone()
        {
            self.uses(owner).errors.extend(errors.drain(start..));
        }
    }

    pub(in crate::semantic::generic_types) fn named_error(
        &mut self,
        id: NamedTypeId,
        error: Diagnostic,
    ) {
        self.uses(TypeOwner::Named(id)).errors.push(error);
    }

    pub(in crate::semantic::generic_types) fn check_aggregates(
        &mut self,
        check: impl Fn(Span, &ResolvedType) -> Option<Diagnostic>,
    ) {
        for uses in self.uses.values_mut() {
            uses.errors.extend(
                uses.aggregates
                    .iter()
                    .filter_map(|(span, ty)| check(*span, ty)),
            );
        }
    }

    pub(in crate::semantic::generic_types) fn report(
        self,
        mut emit: impl FnMut(&TypeOwner, Diagnostic),
    ) {
        if self.uses.values().all(|uses| uses.errors.is_empty()) {
            return;
        }
        let mut reached = HashSet::new();
        for owner in &self.order {
            if matches!(owner, TypeOwner::Named(_)) {
                continue;
            }
            let mut seen = HashSet::new();
            let mut pending = vec![owner.clone()];
            while let Some(step) = pending.pop() {
                if !seen.insert(step.clone()) {
                    continue;
                }
                reached.insert(step.clone());
                let Some(uses) = self.uses.get(&step) else {
                    continue;
                };
                pending.extend(uses.requests.iter().rev().copied().map(TypeOwner::Named));
                for error in &uses.errors {
                    emit(owner, error.clone());
                }
            }
        }
        for owner in self.order {
            if !reached.contains(&owner) {
                for error in &self.uses[&owner].errors {
                    emit(&TypeOwner::Declaration, error.clone());
                }
            }
        }
    }
}
