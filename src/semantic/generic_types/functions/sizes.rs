use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(in crate::semantic) struct FunctionSizeLimits {
    named: HashMap<NamedTypeId, u64>,
    invalid: HashSet<NamedTypeId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::semantic) enum TypeArgumentState {
    Valid,
    Invalid,
    Deferred,
}

impl FunctionSizeLimits {
    pub(super) fn new(inputs: &GlobalInputs, named: HashMap<NamedTypeId, u64>) -> Self {
        let invalid = oversized_dependencies(&inputs.globals, &inputs.order, &named);
        Self { named, invalid }
    }

    pub(super) fn exceeded(&self, ty: &ResolvedType) -> bool {
        size_dependency(ty, &self.invalid) || known_oversized(ty, &self.named)
    }

    pub(in crate::semantic) fn argument_state(
        &self,
        ty: &ResolvedType,
        globals: &ResolvedGlobals,
        moves: &moves::MoveKinds,
    ) -> TypeArgumentState {
        if !moves.type_is_valid(ty) || self.exceeded(ty) {
            TypeArgumentState::Invalid
        } else if globals.depends_on_type_parameter(ty) {
            TypeArgumentState::Deferred
        } else {
            TypeArgumentState::Valid
        }
    }
}

fn known_oversized(ty: &ResolvedType, sizes: &HashMap<NamedTypeId, u64>) -> bool {
    match ty {
        ResolvedType::Struct(id) => sizes.get(&NamedTypeId::Struct(*id)) == Some(&OVERSIZED),
        ResolvedType::Enum(id) => sizes.get(&NamedTypeId::Enum(*id)) == Some(&OVERSIZED),
        ResolvedType::Tuple(_) => {
            size_is_known(ty, sizes) && object_size_lower_bound(ty, sizes) > OBJECT_SIZE_LIMIT
        }
        ResolvedType::Array { element, length } => {
            *length > 0
                && size_is_known(element, sizes)
                && object_size_lower_bound(ty, sizes) > OBJECT_SIZE_LIMIT
        }
        _ => false,
    }
}

fn oversized_dependencies(
    globals: &ResolvedGlobals,
    order: &[NamedTypeId],
    sizes: &HashMap<NamedTypeId, u64>,
) -> HashSet<NamedTypeId> {
    let mut invalid = HashSet::new();
    loop {
        let before = invalid.len();
        for &id in order {
            let bad =
                |ty: &ResolvedType| size_dependency(ty, &invalid) || known_oversized(ty, sizes);
            let bad_storage = match id {
                NamedTypeId::Struct(id) => globals.structs[id.0]
                    .fields
                    .iter()
                    .any(|field| bad(&field.ty)),
                NamedTypeId::Enum(id) => globals.enums[id.0]
                    .variants
                    .iter()
                    .flat_map(|variant| &variant.payload)
                    .any(|field| bad(&field.ty)),
            };
            if bad_storage
                || match id {
                    NamedTypeId::Struct(id) => &globals.struct_origins[id.0],
                    NamedTypeId::Enum(id) => &globals.enum_origins[id.0],
                }
                .arguments
                .iter()
                .any(bad)
            {
                invalid.insert(id);
            }
        }
        if invalid.len() == before {
            return invalid;
        }
    }
}

fn size_is_known(ty: &ResolvedType, sizes: &HashMap<NamedTypeId, u64>) -> bool {
    match ty {
        ResolvedType::Struct(id) => sizes.contains_key(&NamedTypeId::Struct(*id)),
        ResolvedType::Enum(id) => sizes.contains_key(&NamedTypeId::Enum(*id)),
        ResolvedType::Array { element, .. } => size_is_known(element, sizes),
        ResolvedType::Tuple(elements) => {
            elements.iter().all(|element| size_is_known(element, sizes))
        }
        ResolvedType::Unknown | ResolvedType::Unit => false,
        _ => true,
    }
}

fn size_dependency(ty: &ResolvedType, invalid: &HashSet<NamedTypeId>) -> bool {
    match ty {
        ResolvedType::Struct(id) => invalid.contains(&NamedTypeId::Struct(*id)),
        ResolvedType::Enum(id) => invalid.contains(&NamedTypeId::Enum(*id)),
        ResolvedType::Array { element, .. } => size_dependency(element, invalid),
        ResolvedType::Tuple(elements) => elements
            .iter()
            .any(|element| size_dependency(element, invalid)),
        _ => false,
    }
}
