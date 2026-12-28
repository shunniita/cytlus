//! 同梱の `array` の型、固定領域、差し替える関数を、要素型ごとに C へ出力します。

#[cfg(test)]
mod tests;

use super::{CExpr, CExprForm, CodeGenerator};
use crate::ast::Parameter;
use crate::cnames::{ArrayElementNames, ArrayMemberNames};
use crate::reachability::ArrayElementNeeds;
use crate::semantic::FixedSite;
use crate::types::{
    ArrayLeaf, ArrayType, CallTarget, FunctionId, ResolvedType, StructId, TypeDefinition,
};

impl CodeGenerator<'_> {
    fn array_member_names(&self) -> &ArrayMemberNames {
        let members = self.names.owned_array.members.as_ref();
        members.expect("a used array type has members")
    }

    pub(super) fn array_capacity_member(&self) -> &str {
        &self.array_member_names().capacity
    }

    fn array_element_names(&self, element: &ResolvedType) -> &ArrayElementNames {
        let elements = &self.names.owned_array.elements;
        let names = elements.iter().find(|names| names.element == *element);
        names.expect("a used element type has names")
    }

    fn array_element_needs(&self, element: &ResolvedType) -> &ArrayElementNeeds {
        let elements = &self.keep_set.array_needs().elements;
        let needs = elements.iter().find(|needs| needs.element == *element);
        needs.expect("a used element type has needs")
    }

    fn array_control(&self, element: &ResolvedType) -> &str {
        &self.array_element_names(element).control
    }

    fn array_c_name(&self, kind: ArrayType, element: &ResolvedType) -> &str {
        self.validated
            .type_definitions()
            .iter()
            .find_map(|definition| match definition {
                TypeDefinition::Struct(id)
                    if self.validated.array_type(*id) == Some((kind, element)) =>
                {
                    Some(self.names.struct_c_name(*id))
                }
                _ => None,
            })
            .expect("a used bundled type has a definition")
    }

    /// 宣言上の `element` の代わりに出力するメンバーです。
    pub(super) fn array_members(
        &self,
        id: StructId,
        c_type: impl Fn(&ResolvedType) -> String,
    ) -> Option<Vec<String>> {
        let (kind, element) = self.validated.array_type(id)?;
        let members = self.array_member_names();
        let control = format!("{} *{};", self.array_control(element), members.control);
        Some(match kind {
            ArrayType::Source => vec![control],
            ArrayType::Array => {
                let buffer = self.buffer_members();
                vec![
                    format!("{} *{};", c_type(element), buffer.data),
                    format!("int64_t {};", buffer.len),
                    format!("int64_t {};", members.capacity),
                    control,
                ]
            }
        })
    }

    /// 所有型は制御構造体を指すだけなので、要素型の定義を待たずに宣言できます。
    pub(super) fn array_forward_declarations(&self) -> Vec<String> {
        let elements = self.names.owned_array.elements.iter();
        elements
            .map(|names| format!("typedef struct {0} {0};", names.control))
            .collect()
    }

    /// 型の定義の後、関数の前に置く、制御構造体と記憶域です。
    pub(super) fn array_support(&self) -> Vec<String> {
        let mut support = Vec::new();
        for needs in &self.keep_set.array_needs().elements {
            if needs.fixed_side() && !needs.leaves.is_empty() {
                let members = self.array_member_names();
                support.push(format!(
                    "struct {} {{\n    {} *{};\n    int64_t {};\n    bool {};\n    bool {};\n}};",
                    self.array_control(&needs.element),
                    self.c_type(&needs.element),
                    members.base,
                    members.capacity,
                    members.active,
                    members.live
                ));
            }
        }
        for names in &self.names.owned_array.elements {
            if let Some(empty) = &names.empty {
                support.push(format!("static {} {empty};", self.c_type(&names.element)));
            }
        }
        for names in &self.names.owned_array.sites {
            let element = self.array_site_element(names.site);
            let (members, storage) = (self.array_member_names(), &names.storage);
            let capacity = names.site.capacity;
            support.push(format!(
                "static {} {storage}[{capacity}];",
                self.c_type(element)
            ));
            support.push(format!(
                "static {} {} = {{ .{} = {storage}, .{} = INT64_C({capacity}), .{} = false, .{} = false }};",
                self.array_control(element),
                names.control,
                members.base,
                members.capacity,
                members.active,
                members.live
            ));
        }
        support
    }

    fn array_site_element(&self, site: FixedSite) -> &ResolvedType {
        let source = site.owner.and_then(|id| self.validated.array_type(id));
        source.expect("an array region belongs to a source type").1
    }

    /// 領域の初期化は、宣言上の容量の代わりに、その位置の制御構造体を受け取ります。
    pub(super) fn array_fixed_parameter(&self, id: FunctionId) -> Option<String> {
        let (ArrayLeaf::Fixed, element) = self.validated.array_leaf(id)? else {
            return None;
        };
        let site = self.names.owned_array.site.as_ref()?;
        Some(format!("{} *{site}", self.array_control(element)))
    }

    /// 容量の式を評価せず、その位置の領域を渡す呼び出しにします。
    pub(super) fn array_fixed_call(&self, site: FixedSite) -> Option<CExpr> {
        let sites = &self.names.owned_array.sites;
        let region = sites.iter().find(|names| names.site == site)?;
        let calls = &self.validated.body_analysis(self.current_body?)?.calls;
        let function = calls.iter().find_map(|(call, target)| match target {
            CallTarget::Direct(id) if *call == site.source => Some(*id),
            _ => None,
        })?;
        Some(CExpr {
            text: format!(
                "{}(&{})",
                self.names.function_c_name(function),
                region.control
            ),
            form: CExprForm::Postfix,
        })
    }

    /// ヒープに `count` 個の要素の領域を確保し、できなければ `failure` を実行します。
    fn array_allocation(&self, element: &ResolvedType, count: &str, failure: &str) -> [String; 3] {
        let data = self.names.owned_array.data.as_ref();
        let data = data.expect("an allocating operation has a local");
        let size = format!("sizeof({})", self.c_type(element));
        [
            format!(
                "if ((uint64_t){count} > ((uint64_t)SIZE_MAX < (uint64_t)INT64_MAX ? (uint64_t)SIZE_MAX : (uint64_t)INT64_MAX) / {size}) {{ {failure} }}"
            ),
            format!("{data} = malloc((size_t){count} * {size});"),
            format!("if ({data} == 0) {{ {failure} }}"),
        ]
    }

    fn array_create_body(
        &self,
        id: FunctionId,
        element: &ResolvedType,
        [a, requested]: [&str; 2],
    ) -> Option<Vec<String>> {
        let (members, buffer) = (self.array_member_names(), self.buffer_members());
        let (control, capacity) = (&members.control, &members.capacity);
        let failure = format!("return {};", self.std_result(id, Err("OutOfMemory"))?);
        let success = |data: &str| {
            let value = format!(
                "({}){{ .{} = {data}, .{} = 0, .{capacity} = {requested}, .{control} = {a}->{control} }}",
                self.array_c_name(ArrayType::Array, element),
                buffer.data,
                buffer.len
            );
            Some(format!("return {};", self.std_result(id, Ok(&value))?))
        };
        let trap = self.names.trap();
        let mut lines = vec![format!("if ({requested} < 0) {{ {trap}(); }}")];
        let needs = self.array_element_needs(element);
        let mut heap = Vec::new();
        if let Some(empty) = &self.array_element_names(element).empty {
            let data = self.names.owned_array.data.as_ref()?;
            heap.push(format!("{} *{data} = &{empty};", self.c_type(element)));
            heap.push(format!("if ({requested} != 0) {{"));
            let allocation = self.array_allocation(element, requested, &failure);
            heap.extend(allocation.iter().map(|line| format!("    {line}")));
            heap.push("}".to_owned());
            heap.push(success(data)?);
        }
        let mut fixed = Vec::new();
        if needs.fixed_side() {
            let (region, live) = (format!("{a}->{control}"), &members.live);
            fixed = vec![
                format!(
                    "if ({region}->{live} || {requested} > {region}->{capacity}) {{ {failure} }}"
                ),
                format!("{region}->{live} = true;"),
                success(&format!("{region}->{}", members.base))?,
            ];
        }
        lines.extend(by_source(&format!("{a}->{control}"), heap, fixed));
        Some(lines)
    }

    fn array_resize_body(
        &self,
        element: &ResolvedType,
        [xs, count]: [&str; 2],
    ) -> Option<Vec<String>> {
        let (members, buffer) = (self.array_member_names(), self.buffer_members());
        let (old, len, capacity) = (&buffer.data, &buffer.len, &members.capacity);
        let needs = self.array_element_needs(element);
        let region = format!("{xs}->{}", members.control);
        let mut heap = Vec::new();
        if needs.uses(ArrayLeaf::Heap) {
            let names = &self.names.owned_array;
            let (data, index) = (names.data.as_ref()?, names.index.as_ref()?);
            heap.push(format!("{} *{data};", self.c_type(element)));
            heap.extend(self.array_allocation(element, count, "return false;"));
            heap.push(format!(
                "for (int64_t {index} = 0; {index} < {xs}->{len}; {index}++) {{ {data}[{index}] = {xs}->{old}[{index}]; }}"
            ));
            // 容量0の配列は静的な1要素を指すので、`free` に渡せない。
            heap.push(format!(
                "if ({xs}->{capacity} != 0) {{ free({xs}->{old}); }}"
            ));
            heap.push(format!("{xs}->{old} = {data};"));
            heap.push(format!("{xs}->{capacity} = {count};"));
            heap.push("return true;".to_owned());
        }
        let mut fixed = Vec::new();
        if needs.fixed_side() {
            fixed = vec![
                format!("if ({count} > {region}->{capacity}) {{ return false; }}"),
                format!("{xs}->{capacity} = {count};"),
                "return true;".to_owned(),
            ];
        }
        Some(by_source(&region, heap, fixed))
    }

    fn array_body(
        &self,
        id: FunctionId,
        params: &[Parameter],
        leaf: ArrayLeaf,
        element: &ResolvedType,
    ) -> Option<Vec<String>> {
        let ArrayMemberNames {
            control,
            capacity,
            active,
            live,
            ..
        } = self.array_member_names();
        let trap = self.names.trap();
        let source = |control_value: &str| {
            let ty = self.array_c_name(ArrayType::Source, element);
            format!("return ({ty}){{ .{control} = {control_value} }};")
        };
        let needs = self.array_element_needs(element);
        let (heap, fixed) = (needs.uses(ArrayLeaf::Heap), needs.fixed_side());
        let parameter = |index: usize| Some(self.parameter_name(params.get(index)?));
        Some(match leaf {
            ArrayLeaf::Fixed => {
                let site = self.names.owned_array.site.as_ref()?;
                vec![
                    format!("if ({site}->{active}) {{ {trap}(); }}"),
                    format!("{site}->{active} = true;"),
                    source(site),
                ]
            }
            ArrayLeaf::Heap => vec![source("0")],
            ArrayLeaf::Finish => {
                let a = parameter(0)?;
                let mut lines = Vec::new();
                match (heap, fixed) {
                    (true, true) => lines.push(format!("if ({a}.{control} == 0) {{ return; }}")),
                    (true, false) => lines.push(format!("(void){a};")),
                    _ => {}
                }
                if fixed {
                    lines.push(format!("if ({a}.{control}->{live}) {{ {trap}(); }}"));
                    lines.push(format!("{a}.{control}->{active} = false;"));
                }
                lines
            }
            ArrayLeaf::Create => {
                self.array_create_body(id, element, [parameter(0)?, parameter(1)?])?
            }
            ArrayLeaf::Free => {
                let (a, xs) = (parameter(0)?, parameter(1)?);
                let mut lines = vec![format!(
                    "if ({xs}.{control} != {a}->{control}) {{ {trap}(); }}"
                )];
                let release = heap.then(|| {
                    let data = &self.buffer_members().data;
                    format!("if ({xs}.{capacity} != 0) {{ free({xs}.{data}); }}")
                });
                let finish = fixed.then(|| format!("{xs}.{control}->{live} = false;"));
                lines.extend(by_source(
                    &format!("{xs}.{control}"),
                    release.into_iter().collect(),
                    finish.into_iter().collect(),
                ));
                lines
            }
            ArrayLeaf::Check => {
                let (a, xs, extra) = (parameter(0)?, parameter(1)?, parameter(2)?);
                vec![format!(
                    "if ({xs}->{control} != {a}->{control} || {extra} < 0) {{ {trap}(); }}"
                )]
            }
            ArrayLeaf::Resize => self.array_resize_body(element, [parameter(0)?, parameter(1)?])?,
            ArrayLeaf::Append => {
                let (xs, value, buffer) = (parameter(0)?, parameter(1)?, self.buffer_members());
                vec![
                    format!("{xs}->{}[{xs}->{}] = {value};", buffer.data, buffer.len),
                    format!("{xs}->{} += 1;", buffer.len),
                ]
            }
            ArrayLeaf::Truncate => {
                let len = &self.buffer_members().len;
                vec![format!("{}->{len} = {};", parameter(0)?, parameter(1)?)]
            }
        })
    }

    pub(super) fn generate_array_body(
        &mut self,
        id: FunctionId,
        params: &[Parameter],
        leaf: ArrayLeaf,
        element: &ResolvedType,
    ) {
        let lines = self
            .array_body(id, params, leaf, element)
            .expect("bundled array functions have checked signatures");
        self.emit_replaced_body(id, params, &lines);
    }
}

/// 両方の確保元に到達した要素型でだけ、実行時に確保元を見分けます。
fn by_source(control: &str, heap: Vec<String>, fixed: Vec<String>) -> Vec<String> {
    if heap.is_empty() || fixed.is_empty() {
        return heap.into_iter().chain(fixed).collect();
    }
    let indent = |lines: Vec<String>| lines.into_iter().map(|line| format!("    {line}"));
    [format!("if ({control} == 0) {{")]
        .into_iter()
        .chain(indent(heap))
        .chain(["} else {".to_owned()])
        .chain(indent(fixed))
        .chain(["}".to_owned()])
        .collect()
}
