use super::*;
use crate::types::StringAccess;
use std::borrow::Cow;

impl CodeGenerator<'_> {
    pub(super) fn owned_string_view_helper(&self) -> Vec<String> {
        if !self.keep_set.owned_string_needs().needs_view_helper {
            return Vec::new();
        }
        let names = self.names.string_names();
        let view = names
            .owned_view
            .as_ref()
            .expect("reachable owned view is named");
        let ty = self.names.struct_c_name(
            self.validated
                .owned_string_type()
                .expect("owned view has bundled type"),
        );
        let block = self.names.c_name("block", NamePosition::Member);
        let len = self.names.c_name("len", NamePosition::Member);
        let data = &self.buffer_members().data;
        vec![format!(
            "static {} {}(const {ty} *{}) {{\n    return ({}){{ {}->{block}.{data}, {}->{len} }};\n}}",
            names.ty, view.helper, view.value, names.ty, view.value, view.value
        )]
    }

    pub(super) fn owned_string_view(&self, address: CExpr) -> CExpr {
        let helper = &self
            .names
            .string_names()
            .owned_view
            .as_ref()
            .expect("owned view helper is named")
            .helper;
        CExpr {
            text: format!(
                "{helper}({})",
                in_context(address, CExprContext::AssignmentValue)
            ),
            form: CExprForm::Postfix,
        }
    }

    /// 検証済みの操作だけを、名前割り当て済みの実フィールドへ射影します。
    pub(super) fn owned_string_member(&self, site: Span) -> Option<Cow<'_, str>> {
        let access = self.validated.string_access(self.current_body?, site)?;
        self.validated
            .owned_string_type()
            .expect("owned string access has a bundled type");
        Some(match access {
            StringAccess::Element => return None,
            StringAccess::Length => Cow::Borrowed(self.names.c_name("len", NamePosition::Member)),
            StringAccess::Capacity => Cow::Owned(format!(
                "{}.{}",
                self.names.c_name("block", NamePosition::Member),
                self.buffer_members().len
            )),
        })
    }
}
