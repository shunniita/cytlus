use super::*;
use crate::types::StringAccess;
use std::borrow::Cow;

impl CodeGenerator<'_> {
    /// 検証済みの操作だけを、名前割り当て済みの実フィールドへ射影します。
    pub(super) fn owned_string_member(&self, site: Span) -> Option<Cow<'_, str>> {
        let access = self.validated.string_access(self.current_body?, site)?;
        self.validated
            .owned_string_type()
            .expect("owned string access has a bundled type");
        Some(match access {
            StringAccess::Length => Cow::Borrowed(self.names.c_name("len", NamePosition::Member)),
            StringAccess::Capacity => Cow::Owned(format!(
                "{}.{}",
                self.names.c_name("block", NamePosition::Member),
                self.block_members().len
            )),
        })
    }
}
