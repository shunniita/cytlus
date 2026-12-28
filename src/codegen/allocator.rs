//! 同梱の `alloc` の型、固定領域、関数を C へ出力します。
//!
//! 確保元の照合と負の長さの検査は、どちらの確保元でも状態に触れる前に済ませる必要がある。
//! そのため共通部分が検査と `Result` の組み立てを受け持ち、`fixed` と `heap` は
//! [`CodeGenerator::alloc_helper_signature`] が宣言する補助関数の本体の文だけを返す。
//! 本体から呼べるのは [`CodeGenerator::alloc_shared_support`] の関数だけで、
//! 補助関数同士は、使われないものを出力しないので呼び合えない。

mod fixed;
mod heap;
#[cfg(test)]
pub(super) mod tests;

use super::{CExpr, CExprForm, CodeGenerator};
use crate::ast::{Expression, Parameter};
use crate::cnames::{AllocBlockNames, AllocControlNames, AllocLocalNames, AllocNames, BufferNames};
use crate::types::{AllocLeaf, AllocOperation, AllocType, FunctionId, TypeDefinition};

/// 補助関数の本体が使う名前です。
struct Runtime<'a> {
    names: &'a AllocNames,
    trap: &'a str,
}

impl<'a> Runtime<'a> {
    fn control(&self) -> &'a AllocControlNames {
        self.names.control.as_ref().expect("a control structure")
    }

    fn buffer(&self) -> &'a BufferNames {
        self.names.buffer.as_ref().expect("buffer members")
    }

    fn block(&self) -> &'a AllocBlockNames {
        self.names.block.as_ref().expect("a block structure")
    }

    fn locals(&self) -> &'a AllocLocalNames {
        self.names.locals.as_ref().expect("a runtime operation")
    }
}

impl CodeGenerator<'_> {
    fn alloc_runtime(&self) -> Runtime<'_> {
        Runtime {
            names: &self.names.alloc,
            trap: self.names.trap(),
        }
    }

    fn alloc_c_name(&self, ty: AllocType) -> &str {
        self.validated
            .type_definitions()
            .iter()
            .find_map(|definition| match definition {
                TypeDefinition::Struct(id) if self.validated.alloc_type(*id) == Some(ty) => {
                    Some(self.names.struct_c_name(*id))
                }
                _ => None,
            })
            .expect("a used bundled type has a definition")
    }

    pub(super) fn buffer_members(&self) -> &BufferNames {
        self.alloc_runtime().buffer()
    }

    /// 添字の検査とスライスは長さを `uint64_t` で受けます。ブロックの長さは負になりません。
    pub(super) fn block_length(&self, place: &str) -> String {
        format!("(uint64_t){place}.{}", self.buffer_members().len)
    }

    pub(super) fn alloc_members(&self, ty: AllocType) -> Vec<String> {
        let runtime = self.alloc_runtime();
        match ty {
            AllocType::Block => {
                let (buffer, block) = (runtime.buffer(), runtime.block());
                vec![
                    format!("uint8_t *{};", buffer.data),
                    format!("int64_t {};", buffer.len),
                    format!("{} *{};", runtime.control().ty, block.owner),
                    format!("uint64_t {};", block.start),
                ]
            }
            AllocType::Fixed => vec![format!(
                "{} *{};",
                runtime.control().ty,
                self.fixed_control_member()
            )],
            AllocType::Heap => vec![format!("unsigned char {};", self.heap_member())],
        }
    }

    fn fixed_control_member(&self) -> &str {
        let member = self.names.alloc.fixed_control.as_deref();
        member.expect("a fixed allocator member")
    }

    fn heap_member(&self) -> &str {
        let member = self.names.alloc.heap_dummy.as_deref();
        member.expect("a heap allocator member")
    }

    /// 所有型が指すだけの型なので、所有型より先に不完全型として宣言します。
    pub(super) fn alloc_forward_declaration(&self) -> Option<String> {
        let ty = &self.names.alloc.control.as_ref()?.ty;
        Some(format!("typedef struct {ty} {ty};"))
    }

    /// 型の定義の後、利用する関数の前に置く、記憶域と補助関数です。
    pub(super) fn alloc_support(&self) -> Vec<String> {
        let mut support = self.alloc_shared_support();
        support.extend(self.alloc_helpers(|leaf| {
            let runtime = self.alloc_runtime();
            match leaf {
                AllocLeaf::Heap(operation) => heap::body(&runtime, operation),
                _ => fixed::body(&runtime, leaf),
            }
            .unwrap_or_else(|| {
                panic!("internal error: code generation for {leaf:?} of `alloc` is unsupported")
            })
        }));
        support
    }

    fn alloc_shared_support(&self) -> Vec<String> {
        if !self.keep_set.alloc_needs().trap() {
            return Vec::new();
        }
        let runtime = self.alloc_runtime();
        let (names, trap) = (runtime.names, runtime.trap);
        let (control, locals) = (runtime.control(), runtime.locals());
        let mut support = vec![format!(
            "struct {} {{\n    uint8_t *{};\n    uint64_t {};\n    uint64_t {};\n    uint64_t {};\n    uintmax_t {};\n    bool {};\n}};",
            control.ty,
            control.base,
            control.capacity,
            control.top,
            control.positive,
            control.live,
            control.active
        )];
        for site in &names.sites {
            let (storage, capacity) = (&site.storage, site.site.capacity);
            support.push(format!("static uint8_t {storage}[{capacity}];"));
            support.push(format!(
                "static {} {} = {{ .{} = {storage}, .{} = UINT64_C({capacity}), .{} = 0, .{} = 0, .{} = 0, .{} = false }};",
                control.ty,
                site.control,
                control.base,
                control.capacity,
                control.top,
                control.positive,
                control.live,
                control.active
            ));
        }
        if let (Some(empty), Some(make_empty)) = (&names.empty_byte, &names.make_empty) {
            let (ty, target) = (self.alloc_c_name(AllocType::Block), &locals.block);
            let (buffer, block) = (runtime.buffer(), runtime.block());
            let owner = &locals.control;
            support.push(format!("static uint8_t {empty};"));
            support.push(format!(
                "static void {make_empty}({ty} *{target}, {} *{owner}) {{\n    {target}->{} = &{empty};\n    {target}->{} = 0;\n    {target}->{} = {owner};\n    {target}->{} = 0;\n}}",
                control.ty, buffer.data, buffer.len, block.owner, block.start
            ));
        }
        if let Some(check) = &names.check_owner {
            let (owner, block) = (&locals.control, &locals.block);
            support.push(format!(
                "static void {check}(const {} *{owner}, const {} *{block}) {{\n    if ({block}->{} != {owner} || ({owner} != 0 && !{owner}->{})) {{ {trap}(); }}\n}}",
                control.ty,
                self.alloc_c_name(AllocType::Block),
                runtime.block().owner,
                control.active
            ));
        }
        if let Some(check) = &names.check_length {
            let length = &locals.requested;
            support.push(format!(
                "static void {check}(int64_t {length}) {{\n    if ({length} < 0) {{ {trap}(); }}\n}}"
            ));
        }
        let index = &locals.index;
        if let Some(zero) = &names.zero {
            let (data, from, to) = (&locals.data, &locals.from, &locals.to);
            support.push(format!(
                "static void {zero}(uint8_t *{data}, uint64_t {from}, uint64_t {to}) {{\n    for (uint64_t {index} = {from}; {index} < {to}; {index}++) {{ {data}[{index}] = 0; }}\n}}"
            ));
        }
        if let Some(copy) = &names.copy {
            let (target, source, size) = (&locals.target, &locals.source, &locals.size);
            support.push(format!(
                "static void {copy}(uint8_t *{target}, const uint8_t *{source}, uint64_t {size}) {{\n    for (uint64_t {index} = 0; {index} < {size}; {index}++) {{ {target}[{index}] = {source}[{index}]; }}\n}}"
            ));
        }
        support
    }

    fn alloc_helpers(&self, body: impl Fn(AllocLeaf) -> Vec<String>) -> Vec<String> {
        let leaves = &self.keep_set.alloc_needs().leaves;
        leaves
            .iter()
            .filter_map(|&leaf| {
                let signature = self.alloc_helper_signature(leaf)?;
                let mut lines = body(leaf);
                if leaf == AllocLeaf::FixedInit {
                    lines.push(format!(
                        "return ({}){{ .{} = {} }};",
                        self.alloc_c_name(AllocType::Fixed),
                        self.fixed_control_member(),
                        self.alloc_runtime().locals().control
                    ));
                }
                let body: String = lines.iter().map(|line| format!("    {line}\n")).collect();
                Some(format!("static {signature} {{\n{body}}}"))
            })
            .collect()
    }

    /// 補助関数を持たない `alloc.heap` には `None` を返します。
    fn alloc_helper_signature(&self, leaf: AllocLeaf) -> Option<String> {
        use AllocOperation::{Alloc, Free, Resize};
        if leaf == AllocLeaf::HeapCreate {
            return None;
        }
        let runtime = self.alloc_runtime();
        let (names, locals) = (runtime.names, runtime.locals());
        let owner = format!("{} *{}", runtime.control().ty, locals.control);
        let block = || format!("{} *{}", self.alloc_c_name(AllocType::Block), locals.block);
        let size = format!("uint64_t {}", locals.size);
        let (result, name, parameters) = match leaf {
            AllocLeaf::FixedInit => (
                self.alloc_c_name(AllocType::Fixed),
                &names.fixed_init,
                vec![owner],
            ),
            AllocLeaf::FixedFinish => ("void", &names.fixed_finish, vec![owner]),
            AllocLeaf::Fixed(Alloc) => ("bool", &names.fixed_alloc, vec![owner, block(), size]),
            AllocLeaf::Fixed(Resize) => ("bool", &names.fixed_resize, vec![owner, block(), size]),
            AllocLeaf::Fixed(Free) => ("void", &names.fixed_free, vec![owner, block()]),
            AllocLeaf::Heap(Alloc) => ("bool", &names.heap_alloc, vec![block(), size]),
            AllocLeaf::Heap(Resize) => ("bool", &names.heap_resize, vec![block(), size]),
            AllocLeaf::Heap(Free) => ("void", &names.heap_free, vec![block()]),
            AllocLeaf::HeapCreate => unreachable!("returned above"),
        };
        let name = name.as_ref().expect("a used operation has a helper name");
        Some(format!("{result} {name}({})", parameters.join(", ")))
    }

    fn alloc_body(
        &self,
        id: FunctionId,
        params: &[Parameter],
        leaf: AllocLeaf,
    ) -> Option<Vec<String>> {
        use AllocOperation::{Alloc, Free, Resize};
        let names = &self.names.alloc;
        let parameter = |index: usize| Some(self.parameter_name(params.get(index)?));
        let (operation, owner) = match leaf {
            AllocLeaf::FixedInit => return None,
            AllocLeaf::FixedFinish => {
                let (finish, control) = (names.fixed_finish.as_ref()?, self.fixed_control_member());
                return Some(vec![format!("{finish}({}.{control});", parameter(0)?)]);
            }
            AllocLeaf::HeapCreate => {
                let ty = self.alloc_c_name(AllocType::Heap);
                return Some(vec![format!(
                    "return ({ty}){{ .{} = 0 }};",
                    self.heap_member()
                )]);
            }
            AllocLeaf::Fixed(operation) => {
                let owner = format!("{}->{}", parameter(0)?, self.fixed_control_member());
                (operation, Some(owner))
            }
            AllocLeaf::Heap(operation) => (operation, None),
        };
        let helper = match leaf {
            AllocLeaf::Fixed(Alloc) => &names.fixed_alloc,
            AllocLeaf::Fixed(Resize) => &names.fixed_resize,
            AllocLeaf::Fixed(Free) => &names.fixed_free,
            AllocLeaf::Heap(Alloc) => &names.heap_alloc,
            AllocLeaf::Heap(Resize) => &names.heap_resize,
            _ => &names.heap_free,
        }
        .as_ref()?;
        let mut lines = Vec::new();
        if owner.is_none() {
            lines.push(format!("(void){};", parameter(0)?));
        }
        let expected = owner.as_deref().unwrap_or("0");
        let result = &names.locals.as_ref()?.result;
        let (block, length) = match operation {
            Alloc => {
                let ty = self.alloc_c_name(AllocType::Block);
                lines.push(format!("{ty} {result};"));
                (format!("&{result}"), parameter(1)?)
            }
            Resize => (parameter(1)?.to_owned(), parameter(2)?),
            Free => (format!("&{}", parameter(1)?), ""),
        };
        if operation != Alloc {
            let check = names.check_owner.as_ref()?;
            lines.push(format!("{check}({expected}, {block});"));
        }
        let mut arguments: Vec<_> = owner.iter().cloned().chain([block]).collect();
        if operation == Free {
            lines.push(format!("{helper}({});", arguments.join(", ")));
            return Some(lines);
        }
        lines.push(format!("{}({length});", names.check_length.as_ref()?));
        arguments.push(format!("(uint64_t){length}"));
        // 失敗側では、補助関数が書いていないかもしれないブロックを読まない。
        lines.push(format!(
            "if (!{helper}({})) {{ return {}; }}",
            arguments.join(", "),
            self.std_result(id, Err("OutOfMemory"))?
        ));
        let value = if operation == Alloc { result } else { "0" };
        lines.push(format!("return {};", self.std_result(id, Ok(value))?));
        Some(lines)
    }

    pub(super) fn generate_alloc_body(
        &mut self,
        id: FunctionId,
        params: &[Parameter],
        leaf: AllocLeaf,
    ) {
        let lines = self
            .alloc_body(id, params, leaf)
            .expect("bundled alloc functions have checked signatures");
        self.emit_replaced_body(id, params, &lines);
    }

    /// 固定領域を作る呼び出しは、容量の式を評価せず、その位置の領域の初期化に置き換えます。
    pub(super) fn fixed_init_call(&self, expression: &Expression) -> Option<CExpr> {
        let site = self
            .validated
            .fixed_site(self.current_body?, expression.span())?;
        if site.owner.is_some() {
            return self.array_fixed_call(site);
        }
        let names = &self.names.alloc;
        let region = names.sites.iter().find(|names| names.site == site)?;
        let init = names.fixed_init.as_ref()?;
        Some(CExpr {
            text: format!("{init}(&{})", region.control),
            form: CExprForm::Postfix,
        })
    }
}
