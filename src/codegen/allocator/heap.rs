#[cfg(test)]
mod tests;

use super::Runtime;
use crate::types::AllocOperation;

/// `operation` の補助関数の本体を返します。
pub(super) fn body(runtime: &Runtime<'_>, operation: AllocOperation) -> Option<Vec<String>> {
    let (block, locals) = (runtime.block(), runtime.locals());
    let (target, size, data) = (&locals.block, &locals.size, &locals.data);
    let (block_data, block_len) = (&runtime.buffer().data, &runtime.buffer().len);
    if operation == AllocOperation::Free {
        return Some(vec![format!(
            "if ({target}->{block_len} != 0) {{ free({target}->{block_data}); }}"
        )]);
    }
    let make_empty = runtime.names.make_empty.as_ref()?;
    let zero = runtime.names.zero.as_ref()?;
    let become_empty = format!("{make_empty}({target}, 0); return true;");
    // `size_t` が64ビットなら比較は常に偽で、GCC の -Wtype-limits がエラーになる。
    let representable = [
        "#if SIZE_MAX < UINT64_MAX".to_owned(),
        format!("if ({size} > SIZE_MAX) {{ return false; }}"),
        "#endif".to_owned(),
    ];
    let failed = format!("if ({data} == 0) {{ return false; }}");
    let update = [
        format!("{target}->{block_data} = {data};"),
        format!("{target}->{block_len} = (int64_t){size};"),
    ];
    let mut lines = Vec::new();
    if operation == AllocOperation::Alloc {
        lines.push(format!("if ({size} == 0) {{ {become_empty} }}"));
        lines.extend(representable);
        lines.push(format!("uint8_t *{data} = malloc((size_t){size});"));
        lines.push(failed);
        lines.push(format!("{zero}({data}, 0, {size});"));
        lines.extend(update);
        lines.push(format!("{target}->{} = 0;", block.owner));
        lines.push(format!("{target}->{} = 0;", block.start));
    } else {
        let old_length = &locals.old_length;
        lines.push(format!(
            "uint64_t {old_length} = (uint64_t){target}->{block_len};"
        ));
        lines.push(format!("if ({size} == {old_length}) {{ return true; }}"));
        lines.push(format!(
            "if ({size} == 0) {{ free({target}->{block_data}); {become_empty} }}"
        ));
        lines.extend(representable);
        // 空のブロックは静的な1バイトを指すので、`realloc` に渡せない。
        lines.push(format!(
            "uint8_t *{data} = {old_length} == 0 ? malloc((size_t){size}) : realloc({target}->{block_data}, (size_t){size});"
        ));
        lines.push(failed);
        lines.push(format!("{zero}({data}, {old_length}, {size});"));
        lines.extend(update);
    }
    lines.push("return true;".to_owned());
    Some(lines)
}
