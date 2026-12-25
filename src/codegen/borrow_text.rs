use super::{CodeGenerator, NamePosition, ResolvedType, Statement};
use crate::ast::{Identifier, TextSource};

impl CodeGenerator<'_> {
    pub(super) fn generate_borrow_text(&mut self, statement: &Statement) {
        let Statement::BorrowText {
            source,
            name,
            success,
            failure_name,
            failure,
            ..
        } = statement
        else {
            unreachable!()
        };
        // Each statement owns the snapshots, including when a branch nests another borrow.
        self.emit("{");
        self.indent_level += 1;
        let (condition, view) = match source {
            TextSource::Substring { place, start, end } => {
                let names = self.names.string_names();
                let ty = names.ty.clone();
                let sub = names.substring.clone().expect("retained substring");
                for (expr, local, kind) in [
                    (place, &sub.input, ty.as_str()),
                    (start, &sub.start, "i64"),
                    (end, &sub.end, "i64"),
                ] {
                    let value = if expr.span() == place.span()
                        && self
                            .validated
                            .string_substring(self.current_body.unwrap(), name.token.span)
                            .is_some()
                    {
                        let access = self.render_place_access(place, std::iter::empty(), &[]);
                        assert!(
                            access.prefix.is_empty(),
                            "substring place has no pending captures"
                        );
                        self.owned_string_view(access.address()).text
                    } else {
                        self.generate_initializer(expr)
                    };
                    self.emit(&format!("const {kind} {local} = {value};"));
                }
                self.emit(&format!("{ty} {};", sub.view));
                self.emit(&format!(
                    "const int {} = {}({}, {}, {}, &{});",
                    sub.status, sub.helper, sub.input, sub.start, sub.end, sub.view
                ));
                (format!("{} == 0", sub.status), sub.view)
            }
            TextSource::Utf8 { argument } => {
                let value = self.generate_initializer(argument);
                let reference = self.body().reference_argument_at(argument.span()).unwrap();
                let descriptor = self.names.slice_type(&reference.ty);
                let local = &self.names.string_names().value;
                let (data, len) = self.names.slice_members();
                let validator = self.names.io.validate_utf8.as_deref().unwrap();
                let condition = format!("{validator}({local}.{data}, {local}.{len}) == 0");
                let view = format!("{{ {local}.{data}, (i64){local}.{len} }}");
                self.emit(&format!("const {descriptor} {local} = {value};"));
                (condition, view)
            }
        };
        self.emit(&format!("if ({condition}) {{"));
        self.emit_text_binding(name, &view);
        self.emit_block_body(success);
        self.emit("} else {");
        if let Some(error) = failure_name {
            let ResolvedType::Enum(id) = self.body().resolved_type_at(error.token.span) else {
                unreachable!()
            };
            let variant = |name| {
                let variant = self.validated.enum_schema(*id).variant(name).unwrap();
                self.render_enum_value(*id, variant.id, &[])
            };
            let status = &self.names.string_names().substring.as_ref().unwrap().status;
            let reason = format!(
                "{status} == 1 ? {} : {}",
                variant("OutOfRange"),
                variant("NotBoundary")
            );
            self.emit_text_binding(error, &reason);
        }
        self.emit_block_body(failure);
        self.emit("}");
        self.indent_level -= 1;
        self.emit("}");
    }

    fn emit_text_binding(&mut self, binding: &Identifier, value: &str) {
        let name = self.names.c_name(&binding.value, NamePosition::BlockScope);
        let ty = self.body().resolved_type_at(binding.token.span);
        let declaration = self.c_const_decl(ty, name);
        let line = format!("{declaration} = {value}; (void){name};");
        self.indent_level += 1;
        self.emit(&line);
        self.indent_level -= 1;
    }
}
