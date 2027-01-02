//! C から呼ばれる公開関数の入口です。検査とポインターの変換だけを行い、本体を呼びます。

use super::CodeGenerator;
use crate::ast::FunctionDef;
use crate::cnames::EntryParameterNames;
use crate::semantic::extern_buffers::ExternCParameter;
use crate::types::{CastPlan, FunctionId, ParameterPassing, ResolvedType};

impl CodeGenerator<'_> {
    /// 生成 C の定義とヘッダーの宣言が食い違わないように、どちらもここで組み立てます。
    pub(super) fn format_entry_signature(
        &self,
        id: FunctionId,
        function: &FunctionDef,
        c_type: impl Fn(&ResolvedType) -> String + Copy,
        parameter_name: impl Fn(&str) -> &str,
    ) -> String {
        let names = self
            .names
            .export_entry(id)
            .expect("the export has an entry");
        let parameters = self.extern_parameter_declarations(
            id,
            function.declared_parameters(),
            c_type,
            parameter_name,
        );
        format!(
            "{}({})",
            self.format_abi_declarator_with_type(id, &names.function, c_type),
            parameters.join(", ")
        )
    }

    pub(super) fn generate_export_entry(&mut self, id: FunctionId, function: &FunctionDef) {
        let Some(names) = self.names.export_entry(id) else {
            return;
        };
        let trap = self.names.trap();
        let signature = self.validated.function_signature(id);
        let declared = function.declared_parameters();
        let layout = self.extern_parameters(id, declared.len());
        let received: Vec<_> = layout.iter().zip(declared).collect();
        let length_of = |slice: usize| {
            received
                .iter()
                .find_map(|(parameter, declaration)| match parameter {
                    ExternCParameter::Length { slice: target, ty } if *target == slice => {
                        let helper = self.names.cast_helper(&CastPlan::received_length(ty));
                        Some(format!("{helper}({})", self.parameter_name(declaration)))
                    }
                    _ => None,
                })
        };
        let mut declarations = Vec::new();
        let mut checks = Vec::new();
        let mut arguments = Vec::new();
        for (parameter, declaration) in &received {
            let ExternCParameter::Argument(index) = parameter else {
                continue;
            };
            let name = self.parameter_name(declaration);
            let ty = &signature.params[*index].ty;
            match (&names.parameters[*index], ty) {
                (
                    EntryParameterNames::Slice { length, empty },
                    ResolvedType::Slice { element, .. },
                ) => {
                    let received = length_of(*index).expect("every slice has a length");
                    let (data, len) = self.names.slice_members();
                    let zero = if matches!(element.as_ref(), ResolvedType::Struct(_)) {
                        "{ 0 }"
                    } else {
                        "0"
                    };
                    declarations.push(format!("{} = {zero};", self.c_decl(element, empty)));
                    declarations.push(format!("const i64 {length} = {received};"));
                    checks.push(format!(
                        "if ({length} < 0 || ({length} > 0 && {name} == 0)) {{ {trap}(); }}"
                    ));
                    // 長さ0では、NULL かもしれないポインターを本体の演算に使わない。
                    arguments.push(format!(
                        "({}){{ .{data} = {length} == 0 ? &{empty} : {name}, .{len} = {length} }}",
                        self.names.slice_type(ty)
                    ));
                }
                (EntryParameterNames::Handle(handle), _) => {
                    checks.push(format!("if ({name} == 0) {{ {trap}(); }}"));
                    // `&H` から `const` を外しても、`&H` を通じた変更は型検査が拒否する。
                    declarations.push(format!(
                        "{} = ({}){name};",
                        self.c_decl(ty, handle),
                        self.c_type(ty).trim_end()
                    ));
                    arguments.push(format!("&{handle}"));
                }
                _ => {
                    if signature.params[*index].passing != ParameterPassing::Value {
                        checks.push(format!("if ({name} == 0) {{ {trap}(); }}"));
                    }
                    arguments.push(name.to_owned());
                }
            }
        }
        let call = format!(
            "{}({});",
            self.names.function_c_name(id),
            arguments.join(", ")
        );
        let result = if signature.return_type == ResolvedType::Unit {
            ""
        } else {
            "return "
        };
        let mut lines = vec![format!(
            "{} {{",
            self.format_entry_signature(id, function, |ty| self.c_type(ty), |name| name)
        )];
        // 本体の処理が始まる前に、すべての検査を終える。
        lines.extend(
            declarations
                .into_iter()
                .chain(checks)
                .chain([format!("{result}{call}")])
                .map(|line| format!("    {line}")),
        );
        lines.push("}".to_owned());
        for line in lines {
            self.emit(&line);
        }
        self.emit("");
    }
}
