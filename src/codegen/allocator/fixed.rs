#[cfg(test)]
mod tests;

use super::Runtime;
use crate::types::AllocLeaf;

/// `leaf` の補助関数の本体を返します。未実装の操作は `None` にして、生成を中止させます。
pub(super) fn body(_runtime: &Runtime<'_>, _leaf: AllocLeaf) -> Option<Vec<String>> {
    None
}
