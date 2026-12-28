use super::*;
use crate::types::{ArrayType, BufferAccess};

impl ResolvedGlobals {
    /// 所有する連続領域なら、その要素の型を返します。
    pub(in crate::semantic) fn buffer_element(&self, ty: &ResolvedType) -> Option<ResolvedType> {
        self.alloc.as_ref()?.buffer_element(ty)
    }

    /// 所有する連続領域が公開する、読み取り専用の値の名前なら種別を返します。
    pub(in crate::semantic) fn buffer_quantity(
        &self,
        ty: &ResolvedType,
        member: &str,
    ) -> Option<BufferAccess> {
        quantity(
            self.buffer_element(ty).is_some(),
            self.is_owned_array(ty),
            member,
        )
    }

    fn is_owned_array(&self, ty: &ResolvedType) -> bool {
        matches!(ty, ResolvedType::Struct(id)
            if self.array_type(*id).is_some_and(|(kind, _)| kind == ArrayType::Array))
    }
}

fn quantity(block: bool, array: bool, member: &str) -> Option<BufferAccess> {
    match member {
        "len" if block || array => Some(BufferAccess::Length),
        "capacity" if array => Some(BufferAccess::Capacity),
        _ => None,
    }
}

impl SemanticModel {
    pub(crate) fn buffer_quantity(&self, ty: &ResolvedType, member: &str) -> Option<BufferAccess> {
        let array = matches!(ty, ResolvedType::Struct(id)
            if self.array_type(*id).is_some_and(|(kind, _)| kind == ArrayType::Array));
        quantity(self.buffer_element(ty).is_some(), array, member)
    }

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
    ty: &ResolvedType,
    access: BufferAccess,
    cx: &mut TypingContext<'_>,
) -> bool {
    if cx.references.place_path(base).is_none() {
        let array = cx.globals.is_owned_array(ty);
        let contents = if array { "elements" } else { "bytes" };
        let purpose = match access {
            BufferAccess::Length => "reading its length".to_owned(),
            BufferAccess::Capacity => "reading its capacity".to_owned(),
            BufferAccess::Element => format!("accessing its {contents}"),
            BufferAccess::Range => format!("borrowing its {contents}"),
        };
        let name = if array { "array.Array" } else { "alloc.Block" };
        cx.report(
            format!("bind the `{name}` to a variable before {purpose}"),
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

/// `place` が長さか容量なら、「長さは `alloc.Block` のもの」のように診断で使う句と、変更の手段を返します。
pub(in crate::semantic) fn read_only_quantity(
    place: &Expression,
    cx: &TypingContext<'_>,
) -> Option<(&'static str, &'static str)> {
    let (Expression::MemberAccess { object, .. }, TypingOwner::Body(body)) = (place, &cx.owner)
    else {
        return None;
    };
    let facts = cx.body_analyses.get(*body)?;
    let access = facts.buffer_accesses.get(&place.span())?;
    let mut types = facts.expression_types.iter().rev();
    let (_, ty) = types.find(|(site, _)| *site == object.span())?;
    match (access, cx.globals.is_owned_array(ty)) {
        (BufferAccess::Length, false) => Some(("length of an `alloc.Block`", "`resize`")),
        (BufferAccess::Length, true) => {
            Some(("length of an `array.Array`", "the operations of `array`"))
        }
        (BufferAccess::Capacity, _) => {
            Some(("capacity of an `array.Array`", "the operations of `array`"))
        }
        (BufferAccess::Element | BufferAccess::Range, _) => None,
    }
}
