//! 固定領域の補助関数の本体です。
//!
//! `top` より前にできた穴は管理しない。終端が `top` に等しい正の長さのブロックだけが末尾で、
//! 正の長さのブロックがなくなったら `top` を0へ戻して穴ごと回収する。

#[cfg(test)]
mod tests;

use super::Runtime;
use crate::types::{AllocLeaf, AllocOperation};

/// `leaf` の補助関数の本体を返します。ヒープの操作には `None` を返します。
pub(super) fn body(runtime: &Runtime<'_>, leaf: AllocLeaf) -> Option<Vec<String>> {
    let text = match leaf {
        AllocLeaf::FixedInit => init(runtime),
        AllocLeaf::FixedFinish => finish(runtime),
        AllocLeaf::Fixed(AllocOperation::Alloc) => alloc(runtime),
        AllocLeaf::Fixed(AllocOperation::Resize) => resize(runtime),
        AllocLeaf::Fixed(AllocOperation::Free) => free(runtime),
        AllocLeaf::HeapCreate | AllocLeaf::Heap(_) => return None,
    };
    Some(text.lines().map(str::to_owned).collect())
}

fn init(runtime: &Runtime<'_>) -> String {
    let (control, owner, trap) = (runtime.control(), &runtime.locals().control, runtime.trap);
    let (active, top) = (&control.active, &control.top);
    let (positive, live) = (&control.positive, &control.live);
    format!(
        "if ({owner}->{active}) {{ {trap}(); }}
{owner}->{active} = true;
{owner}->{top} = 0;
{owner}->{positive} = 0;
{owner}->{live} = 0;"
    )
}

fn finish(runtime: &Runtime<'_>) -> String {
    let (control, owner, trap) = (runtime.control(), &runtime.locals().control, runtime.trap);
    let (active, live) = (&control.active, &control.live);
    format!(
        "if (!{owner}->{active} || {owner}->{live} != 0) {{ {trap}(); }}
{owner}->{active} = false;"
    )
}

fn alloc(runtime: &Runtime<'_>) -> String {
    let (names, locals, trap) = (runtime.names, runtime.locals(), runtime.trap);
    let (control, member) = (runtime.control(), runtime.block());
    let (owner, block, size) = (&locals.control, &locals.block, &locals.size);
    let (base, capacity, top) = (&control.base, &control.capacity, &control.top);
    let (positive, live) = (&control.positive, &control.live);
    let (data, len) = (&runtime.buffer().data, &runtime.buffer().len);
    let (block_owner, start) = (&member.owner, &member.start);
    let make_empty = names.make_empty.as_ref().expect("alloc uses empty blocks");
    let zero = names.zero.as_ref().expect("alloc clears bytes");
    format!(
        "if ({owner}->{live} == UINTMAX_MAX) {{ {trap}(); }}
if ({size} == 0) {{
    {make_empty}({block}, {owner});
}} else {{
    if ({size} > {owner}->{capacity} - {owner}->{top}) {{ return false; }}
    {block}->{data} = {owner}->{base} + {owner}->{top};
    {block}->{len} = (int64_t){size};
    {block}->{block_owner} = {owner};
    {block}->{start} = {owner}->{top};
    {zero}({block}->{data}, 0, {size});
    {owner}->{top} += {size};
    {owner}->{positive}++;
}}
{owner}->{live}++;
return true;"
    )
}

fn resize(runtime: &Runtime<'_>) -> String {
    let (names, locals) = (runtime.names, runtime.locals());
    let (control, member) = (runtime.control(), runtime.block());
    let (owner, block, size) = (&locals.control, &locals.block, &locals.size);
    let (old_length, available) = (&locals.old_length, &locals.available);
    let target = &locals.target;
    let (base, capacity, top) = (&control.base, &control.capacity, &control.top);
    let positive = &control.positive;
    let buffer = runtime.buffer();
    let (data, len, start) = (&buffer.data, &buffer.len, &member.start);
    let make_empty = names.make_empty.as_ref().expect("resize uses empty blocks");
    let zero = names.zero.as_ref().expect("resize clears bytes");
    let copy = names.copy.as_ref().expect("resize moves bytes");
    format!(
        "uint64_t {old_length} = (uint64_t){block}->{len};
if ({size} == {old_length}) {{ return true; }}
if ({size} < {old_length}) {{
    if ({block}->{start} + {old_length} == {owner}->{top}) {{ {owner}->{top} = {block}->{start} + {size}; }}
    if ({size} == 0) {{
        {owner}->{positive}--;
        if ({owner}->{positive} == 0) {{ {owner}->{top} = 0; }}
        {make_empty}({block}, {owner});
    }} else {{
        {block}->{len} = (int64_t){size};
    }}
    return true;
}}
uint64_t {available} = {owner}->{capacity} - {owner}->{top};
if ({old_length} > 0 && {block}->{start} + {old_length} == {owner}->{top}) {{
    if ({size} - {old_length} > {available}) {{ return false; }}
    {owner}->{top} += {size} - {old_length};
}} else {{
    if ({size} > {available}) {{ return false; }}
    uint8_t *{target} = {owner}->{base} + {owner}->{top};
    {copy}({target}, {block}->{data}, {old_length});
    {block}->{data} = {target};
    {block}->{start} = {owner}->{top};
    {owner}->{top} += {size};
    if ({old_length} == 0) {{ {owner}->{positive}++; }}
}}
{zero}({block}->{data}, {old_length}, {size});
{block}->{len} = (int64_t){size};
return true;"
    )
}

fn free(runtime: &Runtime<'_>) -> String {
    let (locals, control, member) = (runtime.locals(), runtime.control(), runtime.block());
    let (owner, block) = (&locals.control, &locals.block);
    let (top, positive, live) = (&control.top, &control.positive, &control.live);
    let (len, start) = (&runtime.buffer().len, &member.start);
    format!(
        "if ({block}->{len} > 0) {{
    if ({block}->{start} + (uint64_t){block}->{len} == {owner}->{top}) {{ {owner}->{top} = {block}->{start}; }}
    {owner}->{positive}--;
    if ({owner}->{positive} == 0) {{ {owner}->{top} = 0; }}
}}
{owner}->{live}--;"
    )
}
