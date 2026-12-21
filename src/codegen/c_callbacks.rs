use super::CodeGenerator;
use crate::types::{ParameterPassing, ResolvedType};

impl CodeGenerator<'_> {
    pub(super) fn generate_callback_entries(&mut self) {
        let entries: Vec<_> = self
            .names
            .callback_entries()
            .iter()
            .map(|(id, names)| {
                let signature = self.validated.function_signature(*id);
                let parameters: Vec<_> = signature
                    .params
                    .iter()
                    .zip(&names.parameters)
                    .map(|(parameter, name)| match parameter.passing {
                        ParameterPassing::Value => self.c_decl(&parameter.ty, name),
                        ParameterPassing::Reference(_) => format!("void *{name}"),
                    })
                    .collect();
                let parameters = if parameters.is_empty() {
                    "void".to_owned()
                } else {
                    parameters.join(", ")
                };
                let arguments: Vec<_> = signature
                    .params
                    .iter()
                    .zip(&names.parameters)
                    .map(|(parameter, name)| match parameter.passing {
                        ParameterPassing::Value => name.clone(),
                        ParameterPassing::Reference(_) => {
                            let pointer = self.format_parameter(*id, parameter, "");
                            format!("({}){name}", pointer.trim())
                        }
                    })
                    .collect();
                let call = format!(
                    "{}({})",
                    self.names.function_c_name(*id),
                    arguments.join(", ")
                );
                let result = if signature.return_type == ResolvedType::Unit {
                    call
                } else {
                    format!("return {call}")
                };
                format!(
                    "static {}({parameters}) {{\n    {result};\n}}",
                    self.format_abi_declarator(*id, &names.function)
                )
            })
            .collect();
        self.emit_helper_section("// C Callback Entries", &entries);
    }
}

#[cfg(test)]
mod tests {
    use crate::codegen::CodeGenerator;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::validated::validate_program;

    #[test]
    fn selected_callback_has_one_static_entry_after_ordinary_prototypes() {
        let source = r#"
            extern "C" fn install(cb: fn(c_int) -> c_int);
            #[callback] fn handler(value: c_int) -> c_int { return value; }
            #[callback] fn unused(value: c_int) -> c_int { return value; }
            #[export] fn caller() { install(handler); install(handler); }
        "#;
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).unwrap();
        let mut generator = CodeGenerator::new(&validated);
        let functions = generator.generate_declarations();
        for (id, function) in functions {
            if function.callback.is_some() {
                generator.generate_function(id, function);
            }
        }
        let c = generator.output.join("\n");
        let entry = "static int cytlus_callback_0(int cytlus_callback_argument) {\n    return handler(cytlus_callback_argument);\n}";
        assert!(c.contains(entry), "{c}");
        assert_eq!(c.matches("static int cytlus_callback_").count(), 1, "{c}");
        assert!(c.find("int handler(int value);").unwrap() < c.find(entry).unwrap());
        assert!(c.contains("static int handler(int value);"), "{c}");
        assert!(!c.contains("unused"), "{c}");
        assert!(
            c.contains("int handler(int value) {\n    return value;\n}"),
            "{c}"
        );
    }

    fn parse(source: &str) -> crate::ast::Program {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    #[test]
    fn entry_preserves_all_public_value_abi_types() {
        for (cytlus, c_type) in [
            ("i8", "i8"),
            ("i16", "i16"),
            ("i32", "i32"),
            ("i64", "i64"),
            ("u8", "u8"),
            ("u16", "u16"),
            ("u32", "u32"),
            ("u64", "u64"),
            ("c_char", "char"),
            ("c_schar", "signed char"),
            ("c_uchar", "unsigned char"),
            ("c_short", "short"),
            ("c_ushort", "unsigned short"),
            ("c_int", "int"),
            ("c_uint", "unsigned int"),
            ("c_long", "long"),
            ("c_ulong", "unsigned long"),
            ("c_longlong", "long long"),
            ("c_ulonglong", "unsigned long long"),
            ("size_t", "size_t"),
            ("bool", "bool"),
            ("f32", "f32"),
            ("f64", "f64"),
            ("Packet", "Packet"),
        ] {
            let source = format!(
                r#"
                #[repr(C)] struct Packet {{ flag: bool, value: f64 }}
                extern "C" fn install(cb: fn({cytlus}) -> {cytlus});
                #[callback] fn handler(value: {cytlus}) -> {cytlus} {{ return value; }}
                #[export] fn caller() {{ install(handler); }}
            "#
            );
            let program = parse(&source);
            let validated = validate_program(&program).unwrap();
            for profile in [
                crate::TargetProfile::Hosted,
                crate::TargetProfile::Freestanding,
            ] {
                let mut generator = CodeGenerator::with_profile(&validated, profile);
                generator.generate_declarations();
                let c = generator.output.join("\n");
                assert!(c.contains(&format!("static {c_type} cytlus_callback_0({c_type} cytlus_callback_argument) {{\n    return handler(cytlus_callback_argument);\n}}")), "{cytlus}: {c}");
            }
        }
    }

    #[test]
    fn zero_arguments_and_unit_use_void_without_returning_a_value() {
        let program = parse(
            r#"
            extern "C" fn install(cb: fn() -> Unit);
            #[callback] fn handler() {}
            #[export] fn caller() { install(handler); }
        "#,
        );
        let validated = validate_program(&program).unwrap();
        let mut generator = CodeGenerator::new(&validated);
        generator.generate_declarations();
        let c = generator.output.join("\n");
        assert!(
            c.contains("static void cytlus_callback_0(void) {\n    handler();\n}"),
            "{c}"
        );
    }

    #[test]
    fn state_is_void_at_the_boundary_and_the_ordinary_place_pointer_inside() {
        for (declaration, ty, c_pointer, value) in [
            (
                "struct State { field: i32 }",
                "State",
                "State *",
                "State { field: 0 }",
            ),
            ("", "[i32; 2]", "cytlus_array_i32_2 *", "[0, 0]"),
        ] {
            for (parameters, callback_parameters, c_parameters, forwarded) in [
                (
                    format!("state: &mut {ty}, value: c_int"),
                    format!("&mut {ty}, c_int"),
                    "void *cytlus_callback_argument, int cytlus_callback_argument_0",
                    format!("({c_pointer})cytlus_callback_argument, cytlus_callback_argument_0"),
                ),
                (
                    format!("value: c_int, state: &mut {ty}"),
                    format!("c_int, &mut {ty}"),
                    "int cytlus_callback_argument, void *cytlus_callback_argument_0",
                    format!("cytlus_callback_argument, ({c_pointer})cytlus_callback_argument_0"),
                ),
            ] {
                let source = format!(
                    r#"
                    {declaration}
                    extern "C" fn install(cb: fn({callback_parameters}) -> c_int, #[callback_data(cb)] state: &mut {ty});
                    #[callback] fn handler({parameters}) -> c_int {{ return value; }}
                    #[export] fn caller() {{ let mut state: {ty} = {value}; install(handler, &mut state); }}
                "#
                );
                let program = parse(&source);
                let validated = validate_program(&program).unwrap();
                let mut generator = CodeGenerator::new(&validated);
                generator.generate_declarations();
                let c = generator.output.join("\n");
                assert!(c.contains(&format!("static int cytlus_callback_0({c_parameters}) {{\n    return handler({forwarded});\n}}")), "{c}");
            }
        }
        let program = parse(
            r#"
            extern "C" type Handle;
            extern "C" fn install(cb: fn(&mut Handle) -> Unit, #[callback_data(cb)] state: &mut Handle);
            #[callback] fn handler(state: &mut Handle) {}
            extern "C" fn open() -> Handle;
            #[export] fn caller() { let mut state: Handle = open(); install(handler, &mut state); }
        "#,
        );
        let validated = validate_program(&program).unwrap();
        let mut generator = CodeGenerator::new(&validated);
        generator.generate_declarations();
        let c = generator.output.join("\n");
        assert!(c.contains("void handler(struct Handle * *state);"), "{c}");
        assert!(c.contains("static void cytlus_callback_0(void *cytlus_callback_argument) {\n    handler((struct Handle * *)cytlus_callback_argument);\n}"), "{c}");
    }

    #[test]
    fn entry_and_parameter_names_avoid_source_collisions_deterministically() {
        let program = parse(
            r#"
            extern "C" fn install(cb: fn(i32) -> i32);
            #[callback] fn abs(cytlus_callback_argument: i32) -> i32 { return cytlus_callback_argument; }
            #[export] fn cytlus_callback_0() {}
            #[export] fn caller() { install(abs); }
        "#,
        );
        let validated = validate_program(&program).unwrap();
        let mut first = CodeGenerator::new(&validated);
        first.generate_declarations();
        let mut second = CodeGenerator::new(&validated);
        second.generate_declarations();
        assert_eq!(first.output, second.output);
        let c = first.output.join("\n");
        assert!(c.contains("static i32 cytlus_callback_0_0(i32 cytlus_callback_argument_0) {\n    return cytlus_abs(cytlus_callback_argument_0);\n}"), "{c}");
    }

    #[test]
    fn entries_follow_retained_bodies_including_instances_and_literals_and_keep_overrides() {
        use crate::modules::{InMemoryModuleSource, load_program};
        use crate::reachability::KeepSet;
        for call in [
            "",
            "lib.run();",
            "lib.generic::<i32>(1); lib.generic::<bool>(false);",
            "lib.literal();",
            "lib.generic_literal::<i32>(1); lib.generic_literal::<bool>(false);",
        ] {
            let mut files = InMemoryModuleSource::new();
            files.add_file("root.cyt", format!("import lib; fn main() {{ {call} }}"));
            files.add_file(
                "lib.cyt",
                r#"
                extern "C" fn install(cb: fn() -> Unit);
                #[callback] fn handler() {}
                #[callback] fn unused() {}
                pub fn run() { install(handler); install(handler); }
                pub fn generic<T>(value: T) { install(handler); }
                fn invoke(f: fn() -> Unit) { f(); }
                pub fn literal() { invoke(fn() -> Unit { install(handler); }); }
                pub fn generic_literal<T>(value: T) { invoke(fn() -> Unit { install(handler); }); }
                fn pruned() { install(unused); }
            "#,
            );
            let loaded = load_program("root.cyt", &files).unwrap();
            let validated = validate_program(&loaded.program).unwrap();
            let expected = usize::from(!call.is_empty());
            let mut generator =
                CodeGenerator::new(&validated).with_keep_set(KeepSet::compute(&validated));
            generator.generate_declarations();
            let c = generator.output.join("\n");
            assert_eq!(
                c.matches("static void cytlus_callback_").count(),
                expected,
                "{call}: {c}"
            );
            for (id, _) in generator.names.callback_entries() {
                let crate::validated::FunctionDeclaration::Defined(function) =
                    validated.function(*id)
                else {
                    panic!("defined callback")
                };
                assert_eq!(function.name.value, "handler");
            }
            // The flag keeps every non-function declaration but selects functions from the
            // roots, so the unused callback must not gain an entry.
            let mut generator =
                generator.with_keep_set(KeepSet::compute_for_entry(&validated, true));
            generator.output.clear();
            generator.generate_declarations();
            assert_eq!(generator.names.callback_entries().len(), expected, "{call}");
        }
    }

    #[test]
    fn default_generator_names_only_callbacks_of_retained_functions() {
        use crate::modules::{InMemoryModuleSource, load_program};
        use crate::reachability::KeepSet;
        let mut files = InMemoryModuleSource::new();
        files.add_file("root.cyt", "import lib; fn main() { lib.run(); }");
        files.add_file(
            "lib.cyt",
            r#"
            extern "C" fn install(cb: fn() -> Unit);
            #[callback] fn handler() {}
            #[callback] fn unused() {}
            pub fn run() { install(handler); }
            fn pruned() { install(unused); }
        "#,
        );
        let loaded = load_program("root.cyt", &files).unwrap();
        let validated = validate_program(&loaded.program).unwrap();
        assert!(!validated.has_callables());
        assert!(!validated.uses_c_int(&KeepSet::compute(&validated)));
        let generator = CodeGenerator::new(&validated);
        assert_eq!(generator.names.callback_entries().len(), 1);
        let mut generator = generator.with_keep_set(KeepSet::compute(&validated));
        generator.generate_declarations();
        assert_eq!(generator.names.callback_entries().len(), 1);
        let selected_names: Vec<_> = generator
            .names
            .callback_entries()
            .iter()
            .map(|(_, n)| n.function.clone())
            .collect();
        let mut generator = generator.with_keep_set(KeepSet::compute_for_entry(&validated, true));
        generator.output.clear();
        generator.generate_declarations();
        assert_eq!(generator.names.callback_entries().len(), 1);
        assert!(selected_names.iter().all(|name| {
            generator
                .names
                .callback_entries()
                .iter()
                .any(|(_, n)| n.function == *name)
        }));
    }
}
