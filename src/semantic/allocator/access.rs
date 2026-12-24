use super::*;
use crate::types::BlockAccess;

impl ResolvedGlobals {
    pub(in crate::semantic) fn is_block(&self, ty: &ResolvedType) -> bool {
        self.alloc
            .as_ref()
            .is_some_and(|alloc| *ty == ResolvedType::Struct(alloc.block))
    }
}

/// 所有元の場所が決まる基底なら種別を記録し、一時値なら診断して `false` を返します。
pub(in crate::semantic) fn record_block_access(
    site: Span,
    base: &Expression,
    access: BlockAccess,
    cx: &mut TypingContext<'_>,
) -> bool {
    if cx.references.place_path(base).is_none() {
        let purpose = match access {
            BlockAccess::Length => "reading its length",
            BlockAccess::Element => "accessing its bytes",
            BlockAccess::Range => "borrowing its bytes",
        };
        cx.report(
            format!("bind the `alloc.Block` to a variable before {purpose}"),
            base.span(),
        );
        return false;
    }
    if let TypingOwner::Body(body) = cx.owner {
        let facts = cx.body_analyses.get_mut(body);
        facts.block_accesses.insert(site, access);
    }
    true
}

pub(in crate::semantic) fn is_block_length(site: Span, cx: &TypingContext<'_>) -> bool {
    let TypingOwner::Body(body) = cx.owner else {
        return false;
    };
    cx.body_analyses
        .get(body)
        .is_some_and(|facts| facts.block_accesses.get(&site) == Some(&BlockAccess::Length))
}
