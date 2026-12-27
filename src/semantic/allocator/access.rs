use super::*;
use crate::types::BufferAccess;

impl ResolvedGlobals {
    /// 所有する連続領域なら、その要素の型を返します。
    pub(in crate::semantic) fn buffer_element(&self, ty: &ResolvedType) -> Option<ResolvedType> {
        self.alloc.as_ref()?.buffer_element(ty)
    }
}

impl SemanticModel {
    pub(crate) fn buffer_element(&self, ty: &ResolvedType) -> Option<ResolvedType> {
        self.alloc.as_ref()?.buffer_element(ty)
    }
}

impl AllocBindings {
    fn buffer_element(&self, ty: &ResolvedType) -> Option<ResolvedType> {
        (*ty == ResolvedType::Struct(self.block))
            .then(|| primitive_type("u8").expect("u8 is a primitive type"))
    }
}

/// 所有元の場所が決まる基底なら種別を記録し、一時値なら診断して `false` を返します。
pub(in crate::semantic) fn record_buffer_access(
    site: Span,
    base: &Expression,
    access: BufferAccess,
    cx: &mut TypingContext<'_>,
) -> bool {
    if cx.references.place_path(base).is_none() {
        let purpose = match access {
            BufferAccess::Length => "reading its length",
            BufferAccess::Element => "accessing its bytes",
            BufferAccess::Range => "borrowing its bytes",
        };
        cx.report(
            format!("bind the `alloc.Block` to a variable before {purpose}"),
            base.span(),
        );
        return false;
    }
    if let TypingOwner::Body(body) = cx.owner {
        let facts = cx.body_analyses.get_mut(body);
        facts.buffer_accesses.insert(site, access);
    }
    true
}

pub(in crate::semantic) fn is_buffer_length(site: Span, cx: &TypingContext<'_>) -> bool {
    let TypingOwner::Body(body) = cx.owner else {
        return false;
    };
    cx.body_analyses
        .get(body)
        .is_some_and(|facts| facts.buffer_accesses.get(&site) == Some(&BufferAccess::Length))
}
