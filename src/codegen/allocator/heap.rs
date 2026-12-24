#[cfg(test)]
mod tests;

use super::Runtime;
use crate::types::AllocOperation;

/// `operation` の補助関数の本体を返します。未実装の操作は `None` にして、生成を中止させます。
pub(super) fn body(_runtime: &Runtime<'_>, _operation: AllocOperation) -> Option<Vec<String>> {
    None
}
