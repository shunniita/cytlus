use super::{
    CExpr, CExprContext, CExprForm, CodeGenerator, format_borrowed_handle, format_declaration,
    in_context,
};
use crate::ast::{ExternFunctionDecl, Parameter};
use crate::cnames::ExternThunkNames;
use crate::diagnostic::Span;
use crate::semantic::extern_buffers::ExternCParameter;
use crate::types::{
    CastPlan, ExternArgumentCheck, FunctionId, ParameterPassing, ReferenceAccess, ResolvedType,
};
use std::collections::HashSet;

impl CodeGenerator<'_> {
    pub(super) fn is_callback_state(&self, function: FunctionId, index: usize) -> bool {
        self.validated.extern_c_layout(function).is_some_and(|layout| {
            layout.parameters.iter().any(|parameter| {
                matches!(parameter, ExternCParameter::CallbackState { argument, .. } if *argument == index)
            })
        })
    }

    pub(super) fn wrap_extern_argument(&self, site: Span, value: CExpr) -> CExpr {
        let check = match self.body().extern_argument_check_at(site) {
            Some(ExternArgumentCheck::Length { slice, length }) => {
                self.names.extern_length_check(slice, length)
            }
            Some(ExternArgumentCheck::CString) => self
                .names
                .string_names()
                .c_string
                .as_deref()
                .expect("a retained C string check has a name"),
            None => return value,
        };
        let value = in_context(value, CExprContext::AssignmentValue);
        CExpr {
            text: format!("{check}({value})"),
            form: CExprForm::Postfix,
        }
    }

    pub(super) fn generate_extern_length_checks(&mut self) {
        let helpers: Vec<_> = self
            .names
            .extern_length_checks()
            .iter()
            .map(|check| {
                let descriptor = self.names.slice_type(&check.slice);
                let value = self.names.cast_value();
                let (_, length_member) = self.names.slice_members();
                let condition = super::casts::cast_condition(
                    &CastPlan::slice_length(&check.length),
                    &format!("{value}.{length_member}"),
                )
                .expect("a recorded length check can trap");
                let helper = &check.function;
                let trap = self.names.trap();
                format!(
                    "static inline {descriptor} {helper}({descriptor} {value}) {{\n    \
                 if ({condition}) {{ {trap}(); }}\n    \
                 return {value};\n}}"
                )
            })
            .collect();
        self.emit_helper_section("// External Slice Length Checks", &helpers);
    }

    pub(super) fn extern_parameters(
        &self,
        function: FunctionId,
        count: usize,
    ) -> Vec<ExternCParameter> {
        self.validated.extern_c_layout(function).map_or_else(
            || (0..count).map(ExternCParameter::Argument).collect(),
            |layout| layout.parameters.clone(),
        )
    }

    pub(super) fn extern_parameter_declarations(
        &self,
        function: FunctionId,
        params: &[Parameter],
        c_type: impl Fn(&ResolvedType) -> String + Copy,
        parameter_name: impl Fn(&str) -> &str,
    ) -> Vec<String> {
        let signature = self.validated.function_signature(function);
        self.extern_parameters(function, params.len())
            .into_iter()
            .zip(params)
            .map(|(parameter, declaration)| {
                let name = parameter_name(self.parameter_name(declaration));
                match parameter {
                    ExternCParameter::Argument(index) => {
                        let parameter = &signature.params[index];
                        match &parameter.ty {
                            ResolvedType::Slice { element, access } => {
                                let qualifier = if *access == ReferenceAccess::Shared {
                                    "const "
                                } else {
                                    ""
                                };
                                format!("{qualifier}{} *{name}", c_type(element))
                            }
                            ty @ ResolvedType::OpaqueHandle(_)
                                if let ParameterPassing::Reference(access) = parameter.passing =>
                            {
                                format_borrowed_handle(access, ty, name, c_type)
                            }
                            ResolvedType::Str => format!(
                                "const {} *{name}",
                                c_type(&ResolvedType::CInt(crate::types::CIntKind::Char))
                            ),
                            _ => self.format_parameter_with_type(function, parameter, name, c_type),
                        }
                    }
                    ExternCParameter::Length { ty, .. } => format_declaration(&ty, name, c_type),
                    ExternCParameter::CallbackState { .. } => format!("void *{name}"),
                }
            })
            .collect()
    }

    pub(super) fn generate_extern_thunks(&mut self, externs: &[(FunctionId, &ExternFunctionDecl)]) {
        if !externs
            .iter()
            .any(|(id, _)| self.names.extern_thunk(*id).is_some())
        {
            return;
        }
        let used: HashSet<_> = self
            .validated
            .body_uses(|body| body.direct_call_sites().iter().copied())
            .filter(|((body, _), _)| self.keep_set.keeps_body(*body))
            .map(|(_, id)| self.validated.canonical_function(id))
            .collect();
        for &(id, declaration) in externs {
            if let Some(names) = self.names.extern_thunk(id)
                && used.contains(&id)
            {
                self.emit(&self.extern_thunk(id, &declaration.params, names));
                self.emit("");
            }
        }
    }

    pub(super) fn direct_callee_name(&self, id: FunctionId) -> &str {
        let canonical = self.validated.canonical_function(id);
        self.names.extern_thunk(canonical).map_or_else(
            || self.names.function_c_name(id),
            |names| names.function.as_str(),
        )
    }

    fn extern_thunk(
        &self,
        function: FunctionId,
        params: &[Parameter],
        names: &ExternThunkNames,
    ) -> String {
        let callee = self.names.function_c_name(function);
        let signature = self.validated.function_signature(function);
        let layout = self.extern_parameters(function, params.len());
        let parameter_names: Vec<_> = layout
            .iter()
            .zip(params)
            .filter_map(|(parameter, declaration)| {
                if matches!(parameter, ExternCParameter::Length { .. }) {
                    return None;
                }
                let name = self.parameter_name(declaration);
                Some(if name == callee {
                    names
                        .shadowing_parameter
                        .as_deref()
                        .expect("name for shadowing parameter")
                } else {
                    name
                })
            })
            .collect();
        let declarations = signature
            .params
            .iter()
            .zip(&parameter_names)
            .enumerate()
            .map(|(index, (parameter, name))| {
                if self.is_callback_state(function, index) {
                    self.c_temp_decl(
                        &crate::cnames::CTempType::PlacePointer(parameter.ty.clone()),
                        name,
                    )
                } else {
                    self.format_parameter(function, parameter, name)
                }
            })
            .collect::<Vec<_>>();
        let arguments = layout
            .iter()
            .map(|parameter| match *parameter {
                ExternCParameter::Argument(index)
                | ExternCParameter::CallbackState {
                    argument: index, ..
                } => {
                    let name = parameter_names[index];
                    match signature.params[index].ty {
                        ResolvedType::Slice { .. } => {
                            format!("{name}.{}", self.names.slice_members().0)
                        }
                        ResolvedType::Str => {
                            format!("(const char *){name}.{}", self.names.string_names().bytes)
                        }
                        _ => name.to_owned(),
                    }
                }
                ExternCParameter::Length { slice, ref ty } => {
                    format!(
                        "({}){}.{}",
                        self.c_type(ty),
                        parameter_names[slice],
                        self.names.slice_members().1
                    )
                }
            })
            .collect::<Vec<_>>();
        let declarator = self.format_abi_declarator(function, &names.function);
        let return_prefix = if signature.return_type == ResolvedType::Unit {
            ""
        } else {
            "return "
        };
        format!(
            "static inline {declarator}({}) {{\n    {return_prefix}{callee}({});\n}}",
            declarations.join(", "),
            arguments.join(", "),
        )
    }
}
