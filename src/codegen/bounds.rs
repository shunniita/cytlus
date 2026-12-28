use super::{CExpr, CExprContext, CodeGenerator};
use crate::ast::Expression;
use crate::diagnostic::Span;
use crate::types::{BoundsLength, BoundsSite};

impl CodeGenerator<'_> {
    pub(super) fn array_index(
        &self,
        site: Span,
        array: &Expression,
        index: &Expression,
        replacements: &[(Span, CExpr)],
        checked: bool,
    ) -> String {
        if !checked
            && let Some(BoundsSite::Runtime { signed, length }) = self.body().bounds_site_at(site)
        {
            let helper = if *signed {
                self.names.index_signed()
            } else {
                self.names.index_unsigned()
            }
            .expect("a runtime bounds site requires its helper name");
            let index =
                self.expression_in_with(index, CExprContext::AssignmentValue, replacements, true);
            let length = match length {
                BoundsLength::Fixed(length) => format!("{length}u"),
                BoundsLength::Slice(source) | BoundsLength::Buffer(source) => {
                    assert_eq!(*source, array.span());
                    let array = self.expression_in_with(
                        array,
                        CExprContext::Operand {
                            parent: super::CExprForm::Postfix,
                            side: super::OperandSide::Left,
                        },
                        replacements,
                        true,
                    );
                    if matches!(length, BoundsLength::Buffer(_)) {
                        self.block_length(&array)
                    } else {
                        format!("{array}.{}", self.names.slice_members().1)
                    }
                }
            };
            return format!("{helper}({index}, {length})");
        }
        self.expression_in_with(index, CExprContext::Value, replacements, true)
    }

    pub(super) fn index_member(&self, site: Span) -> &str {
        match self.body().bounds_site_at(site) {
            Some(BoundsSite::Runtime {
                length: BoundsLength::Slice(_),
                ..
            }) => self.names.slice_members().0,
            Some(BoundsSite::Runtime {
                length: BoundsLength::Buffer(_),
                ..
            }) => &self.buffer_members().data,
            _ => self.names.array_items(),
        }
    }
}

pub(crate) fn signed_index_helper(name: &str, trap: &str) -> String {
    format!(
        "static uint64_t {name}(int64_t index, uint64_t length) {{\n    \
         if (index < 0 || (uint64_t)index >= length) {{ {trap}(); }}\n    \
         return (uint64_t)index;\n}}"
    )
}

pub(crate) fn unsigned_index_helper(name: &str, trap: &str) -> String {
    format!(
        "static uint64_t {name}(uint64_t index, uint64_t length) {{\n    \
         if (index >= length) {{ {trap}(); }}\n    \
         return index;\n}}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_helper_checks_negative_and_upper_bounds_before_returning() {
        assert_eq!(
            signed_index_helper("cytlus_index_i64_0", "cytlus_trap_0"),
            concat!(
                "static uint64_t cytlus_index_i64_0(int64_t index, uint64_t length) {\n",
                "    if (index < 0 || (uint64_t)index >= length) { cytlus_trap_0(); }\n",
                "    return (uint64_t)index;\n",
                "}"
            )
        );
    }

    #[test]
    fn unsigned_helper_checks_upper_bound_before_returning() {
        assert_eq!(
            unsigned_index_helper("cytlus_index_u64_0", "cytlus_trap_0"),
            concat!(
                "static uint64_t cytlus_index_u64_0(uint64_t index, uint64_t length) {\n",
                "    if (index >= length) { cytlus_trap_0(); }\n",
                "    return index;\n",
                "}"
            )
        );
    }
}
