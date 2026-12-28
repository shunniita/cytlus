//! 同梱の `array` の型、固定領域、差し替える関数を、要素型ごとに C へ出力します。

#[cfg(test)]
mod tests;

use super::{CExpr, CExprForm, CodeGenerator};
use crate::ast::Parameter;
use crate::cnames::ArrayMemberNames;
use crate::semantic::FixedSite;
use crate::types::{
    ArrayLeaf, ArrayType, CallTarget, FunctionId, ResolvedType, StructId, TypeDefinition,
};

impl CodeGenerator<'_> {
    fn array_member_names(&self) -> &ArrayMemberNames {
        let members = self.names.owned_array.members.as_ref();
        members.expect("a used array type has members")
    }

    fn array_control(&self, element: &ResolvedType) -> &str {
        let elements = &self.names.owned_array.elements;
        let names = elements.iter().find(|names| names.element == *element);
        &names.expect("a used element type has names").control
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

    fn array_body(
        &self,
        id: FunctionId,
        params: &[Parameter],
        leaf: ArrayLeaf,
        element: &ResolvedType,
    ) -> Option<Vec<String>> {
        let ArrayMemberNames {
            control,
            base,
            capacity,
            active,
            live,
        } = self.array_member_names();
        let trap = self.names.trap();
        let parameter = |index: usize| Some(self.parameter_name(params.get(index)?));
        Some(match leaf {
            ArrayLeaf::Fixed => {
                let site = self.names.owned_array.site.as_ref()?;
                let source = self.array_c_name(ArrayType::Source, element);
                vec![
                    format!("if ({site}->{active}) {{ {trap}(); }}"),
                    format!("{site}->{active} = true;"),
                    format!("return ({source}){{ .{control} = {site} }};"),
                ]
            }
            ArrayLeaf::Finish => {
                let a = parameter(0)?;
                vec![
                    format!("if ({a}.{control}->{live}) {{ {trap}(); }}"),
                    format!("{a}.{control}->{active} = false;"),
                ]
            }
            ArrayLeaf::Create => {
                let (a, requested) = (parameter(0)?, parameter(1)?);
                let buffer = self.buffer_members();
                let value = format!(
                    "({}){{ .{} = {a}->{control}->{base}, .{} = 0, .{capacity} = {requested}, .{control} = {a}->{control} }}",
                    self.array_c_name(ArrayType::Array, element),
                    buffer.data,
                    buffer.len
                );
                vec![
                    format!("if ({requested} < 0) {{ {trap}(); }}"),
                    format!(
                        "if ({a}->{control}->{live} || {requested} > {a}->{control}->{capacity}) {{ return {}; }}",
                        self.std_result(id, Err("OutOfMemory"))?
                    ),
                    format!("{a}->{control}->{live} = true;"),
                    format!("return {};", self.std_result(id, Ok(&value))?),
                ]
            }
            ArrayLeaf::Free => {
                let (a, xs) = (parameter(0)?, parameter(1)?);
                vec![
                    format!("if ({xs}.{control} != {a}->{control}) {{ {trap}(); }}"),
                    format!("{xs}.{control}->{live} = false;"),
                ]
            }
            ArrayLeaf::Heap
            | ArrayLeaf::Check
            | ArrayLeaf::Resize
            | ArrayLeaf::Append
            | ArrayLeaf::Truncate => {
                panic!("internal error: code generation for {leaf:?} of `array` is unsupported")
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
