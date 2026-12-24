use super::*;
use crate::types::StringAccess;
impl ResolvedGlobals {
    pub(in crate::semantic) fn is_owned_string(&self, ty: &ResolvedType) -> bool {
        self.string
            .as_ref()
            .is_some_and(|binding| *ty == ResolvedType::Struct(binding.ty))
    }
}
impl SemanticModel {
    pub(crate) fn is_text_foreach_source(&self, ty: &ResolvedType) -> bool {
        matches!(ty, ResolvedType::Str | ResolvedType::StrView)
            || self
                .owned_string_binding()
                .is_some_and(|(_, id)| *ty == ResolvedType::Struct(id))
    }

    pub(crate) fn string_comparison_operand_types(&self, site: Span) -> Option<[&ResolvedType; 2]> {
        self.strings.comparison_at(site)?;
        self.evaluation_candidates
            .values
            .iter()
            .find_map(|(span, candidate)| {
                if *span == site
                    && let super::super::evaluation::ValueCandidate::Comparison { left, right } =
                        candidate
                {
                    Some([&left.ty, &right.ty])
                } else {
                    None
                }
            })
    }
    pub(crate) fn owned_string_views(
        &self,
    ) -> impl Iterator<Item = (Span, &crate::types::ReferenceArgument)> {
        self.references
            .arguments
            .iter()
            .filter_map(|(site, _, reference)| {
                (reference.kind == crate::types::ReferenceArgumentKind::OwnedStringView)
                    .then_some((*site, reference))
            })
    }
    pub(crate) fn owned_string_bytes(
        &self,
    ) -> impl Iterator<Item = (Span, &crate::types::ReferenceArgument)> {
        self.references
            .arguments
            .iter()
            .filter_map(|(site, _, reference)| {
                matches!(
                    reference.kind,
                    crate::types::ReferenceArgumentKind::OwnedStringBytes
                        | crate::types::ReferenceArgumentKind::Subslice {
                            source: crate::types::SubsliceSource::OwnedStringBytes
                        }
                )
                .then_some((*site, reference))
            })
    }
    pub(crate) fn owned_string_binding(&self) -> Option<(ModuleId, StructId)> {
        self.string
            .as_ref()
            .map(|binding| (binding.module, binding.ty))
    }
}
pub(in crate::semantic) fn record_access(
    site: Span,
    base: &Expression,
    access: StringAccess,
    cx: &mut TypingContext<'_>,
) -> bool {
    if cx.references.place_path(base).is_none() {
        cx.report(
            format!(
                "bind the `string.String` to a variable before reading its {}",
                access.quantity()
            ),
            base.span(),
        );
        return false;
    }
    if let TypingOwner::Body(body) = cx.owner {
        let accesses = &mut cx.body_analyses.get_mut(body).string_accesses;
        if let Some((_, recorded)) = accesses.iter().find(|(span, _)| *span == site) {
            assert_eq!(
                *recorded, access,
                "internal error: inconsistent owned string access"
            );
        } else {
            accesses.push((site, access));
        }
    }
    true
}
pub(in crate::semantic) fn external_access(
    place: &Expression,
    cx: &TypingContext<'_>,
) -> Option<StringAccess> {
    let TypingOwner::Body(body) = cx.owner else {
        return None;
    };
    cx.body_analyses
        .get(body)?
        .string_accesses
        .iter()
        .find_map(|&(span, access)| (span == place.span()).then_some(access))
}
