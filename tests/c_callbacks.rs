use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::modules::InMemoryModuleSource;
use cytlus::parser::Parser;
use cytlus::types::{CIntKind, ParameterPassing, ReferenceAccess, ResolvedType};
use cytlus::validated::validate_program;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};

const GENERIC_PATH: &str = "\nfn identity<T>(value: T) -> T { return value; }\nfn instantiate() -> i32 { return identity::<i32>(1); }";
const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

#[test]
fn external_callback_declarations_use_c_function_pointers() {
    for suffix in ["", GENERIC_PATH] {
        let source = format!(
            "extern \"C\" fn install(handler: fn(c_int, f64) -> c_int);\nextern \"C\" fn clear(handler: fn() -> Unit);{suffix}"
        );
        for profile in PROFILES {
            let c = compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            assert!(c.contains("void install(int (*handler)(int, f64));"), "{c}");
            assert!(c.contains("void clear(void (*handler)(void));"), "{c}");
        }
    }
}

#[test]
fn external_callback_values_use_public_abi_types() {
    for (ty, c_ty) in [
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
        for suffix in ["", GENERIC_PATH] {
            let source = format!(
                "#[repr(C)] struct Packet {{ value: f64 }} extern \"C\" fn install(handler: fn({ty}) -> {ty});{suffix}"
            );
            for profile in PROFILES {
                let c = compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
                assert!(
                    c.contains(&format!("extern void install({c_ty} (*handler)({c_ty}));")),
                    "{c}"
                );
                if matches!(ty, "f32" | "f64") {
                    assert!(c.contains("#include <float.h>"), "{c}");
                }
                if ty == "c_int" || ty == "size_t" {
                    assert!(c.contains("#include <limits.h>"), "{c}");
                }
            }
        }
    }
}

#[test]
fn external_callback_state_keeps_its_ordinary_type_and_c_position() {
    for (parameters, c_parameters, state_index) in [
        ("&mut State, c_int", "void *, int", 0),
        ("c_int, &mut State, bool", "int, void *, bool", 1),
        ("c_int, &mut State", "int, void *", 1),
    ] {
        for suffix in ["", GENERIC_PATH] {
            let source = format!(
                "#[move] struct State {{ value: i32 }} extern \"C\" fn install(handler: fn({parameters}) -> Unit, #[callback_data(handler)] data: &mut State);{suffix}"
            );
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
            let validated =
                validate_program(&program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            let handler = program.extern_functions[0].params[0]
                .binding_name()
                .unwrap();
            let ResolvedType::CCallback {
                parameters,
                return_type,
            } = validated.resolved_type_at(handler.token.span)
            else {
                panic!("external callback must not resolve to a closure");
            };
            assert_eq!(
                parameters[state_index].passing,
                ParameterPassing::Reference(ReferenceAccess::Mutable)
            );
            assert!(matches!(
                parameters[state_index].ty,
                ResolvedType::Struct(_)
            ));
            assert_eq!(**return_type, ResolvedType::Unit);
            for profile in PROFILES {
                let c = compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
                assert!(
                    c.contains(&format!(
                        "extern void install(void (*handler)({c_parameters}), void *data);"
                    )),
                    "{c}"
                );
            }
        }
    }
    for referent in ["f64", "[i32; 2]", "State<i32>"] {
        let source = format!(
            "struct State<T> {{ value: T }} extern \"C\" fn install(handler: fn(&mut {referent}) -> Unit, #[callback_data(handler)] data: &mut {referent});"
        );
        for profile in PROFILES {
            compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        }
    }
}

#[test]
fn external_callback_types_reject_unsupported_values_at_inner_spans() {
    let abi_message = "callback function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)";
    for ty in ["str", "[i32; 2]", "(i32, bool)", "Choice"] {
        rejected(
            &format!("enum Choice {{ A, B }} extern \"C\" fn install(handler: fn({ty}) -> {ty});"),
            &[
                (&format!("handler: fn(|{ty}"), abi_message),
                (&format!("-> |{ty}"), abi_message),
            ],
        );
    }
    for (prefix, ty, message) in [
        (
            "struct Record { value: i32 }",
            "Record",
            "struct `Record` must be declared with `#[repr(C)]` to be used in callback function types",
        ),
        (
            "#[move] struct Owned { value: i32 }",
            "Owned",
            "move types cannot be used in callback function types at the external C boundary",
        ),
        (
            "struct Box<T> { value: T }",
            "Box<i32>",
            "generic types cannot be used in callback function types at the external C boundary",
        ),
    ] {
        rejected(
            &format!("{prefix} extern \"C\" fn install(handler: fn({ty}) -> {ty});"),
            &[
                (&format!("handler: fn(|{ty}"), message),
                (&format!("-> |{ty}"), message),
            ],
        );
    }
    rejected(
        "extern \"C\" fn install(handler: fn(Unit) -> Unit);",
        &[("fn(|Unit", "`Unit` is not allowed in this type position")],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(fn(i32) -> Unit) -> Unit);",
        &[(
            "fn(|fn(i32) -> Unit",
            "function types cannot be used in callback function signatures at the external C boundary",
        )],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(Missing) -> Missing);",
        &[
            ("fn(|Missing", "undefined type name `Missing`"),
            ("-> |Missing", "undefined type name `Missing`"),
        ],
    );
}

#[test]
fn external_callback_state_reuses_ordinary_reference_restrictions() {
    let state_message = "callback state must be a mutable object reference (`&mut T`), not a shared reference or slice";
    for ty in ["&i32", "&mut [i32]", "&[i32]"] {
        rejected(
            &format!("extern \"C\" fn install(handler: fn({ty}) -> Unit);"),
            &[(ty, state_message)],
        );
    }
    rejected(
        "extern \"C\" fn install(handler: fn(&mut i32, &mut bool) -> Unit);",
        &[(
            "&mut bool",
            "callback functions can have at most one mutable state reference",
        )],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(&mut c_int) -> Unit);",
        &[(
            "c_int",
            "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
        )],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(&mut &mut i32) -> Unit);",
        &[("fn(&mut |&", "references to references are not allowed")],
    );
    rejected(
        "extern \"C\" fn install(handler: fn() -> &mut i32);",
        &[(
            "&",
            "reference types are only allowed as function parameter types",
        )],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(&mut (i32, bool)) -> Unit);",
        &[(
            "(i32, bool)",
            "tuple types are only supported in ordinary value declarations",
        )],
    );
    rejected(
        "#[move] struct Owned { value: i32 } extern \"C\" fn install(handler: fn(&mut [Owned; 2]) -> Unit);",
        &[(
            "[Owned; 2]",
            "array element types cannot contain move types",
        )],
    );
}

#[test]
fn callback_arguments_select_named_definitions() {
    for suffix in ["", GENERIC_PATH] {
        let source = format!(
            "extern \"C\" fn install(handler: fn(c_int) -> c_int); #[callback] fn handler(value: c_int) -> c_int {{ return value; }} fn caller() {{ install(handler); }}{suffix}"
        );
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        let selections = validated.callback_arguments();
        assert_eq!(
            selections,
            vec![(
                cytlus::types::BodyId::Function(cytlus::types::BodyOwner::Concrete(
                    cytlus::types::FunctionId(1)
                )),
                at(&source, "{ install(|handler"),
                cytlus::types::FunctionId(0),
            )]
        );
        assert_eq!(
            validated.call_function_at(at(&source, "{ install(|handler")),
            None
        );
        let facts = validated.body_analysis(selections[0].0).unwrap();
        assert_eq!(
            facts.callback_arguments,
            vec![(selections[0].1, selections[0].2)]
        );
        assert!(facts.calls.iter().all(|(site, _)| *site != selections[0].1));
    }
}

#[test]
fn callback_declaration_does_not_enable_function_values() {
    rejected(
        "extern \"C\" fn install(handler: fn(c_int) -> c_int); #[callback] fn handler(value: c_int) -> c_int { return value; } fn caller() { let saved = handler; }",
        &[("let saved = |handler", "undefined variable `handler`")],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(i32) -> i32); fn caller() { install(1); }",
        &[(
            "install(|1",
            "callback argument must name a non-generic top-level `#[callback]` function definition",
        )],
    );
    rejected(
        "#[export] fn install(handler: fn(i32) -> i32) {}",
        &[(
            "fn(i32) -> i32",
            "function types cannot be used in exported function signatures at the external C boundary",
        )],
    );
    rejected(
        "extern \"C\" fn install() -> fn(i32) -> i32;",
        &[(
            "fn(i32) -> i32",
            "function types are only allowed as ordinary named function parameter types",
        )],
    );
}

#[test]
fn external_callback_requires_exactly_one_matching_state() {
    rejected(
        "extern \"C\" fn install(handler: fn(&mut i32) -> Unit);",
        &[(
            "handler: fn(&mut i32) -> Unit",
            "callback parameter `handler` needs a state parameter marked `#[callback_data(handler)]`",
        )],
    );
    for (declaration, needle, message) in [
        (
            "handler: fn() -> Unit, #[callback_data(handler)] data: &mut i32",
            "#[callback_data(handler)]",
            "callback parameter `handler` does not accept state",
        ),
        (
            "value: i32, #[callback_data(value)] data: &mut i32",
            "callback_data(|value",
            "`#[callback_data(value)]` must name a callback parameter of the same declaration",
        ),
        (
            "#[callback_data(missing)] data: &mut i32",
            "callback_data(|missing",
            "`#[callback_data(missing)]` must name a callback parameter of the same declaration",
        ),
        (
            "#[callback_data(data)] data: &mut i32",
            "callback_data(|data",
            "`#[callback_data(data)]` must name a callback parameter of the same declaration",
        ),
        (
            "handler: fn(&mut i32) -> Unit, #[callback_data(handler)] first: &mut i32, #[callback_data(handler)] second: &mut i32",
            "first: &mut i32, |#[callback_data(handler)]",
            "callback parameter `handler` already has a state parameter",
        ),
        (
            "handler: fn(&mut i32) -> Unit, #[callback_data(handler)] data: &mut bool",
            "data: |&mut bool",
            "state parameter type must match the mutable state of callback `handler`",
        ),
    ] {
        rejected(
            &format!("extern \"C\" fn install({declaration});"),
            &[(needle, message)],
        );
    }
    for ty in ["i32", "&i32", "&mut [i32]"] {
        rejected(
            &format!(
                "extern \"C\" fn install(handler: fn(&mut i32) -> Unit, #[callback_data(handler)] data: {ty});"
            ),
            &[(
                &format!("data: |{ty}"),
                "callback state must be a mutable object reference (`&mut T`), not a shared reference or slice",
            )],
        );
    }
}

#[test]
fn external_callback_rejects_function_typed_states_before_target_resolution() {
    let shape_error = "callback state must be a mutable object reference (`&mut T`), not a shared reference or slice";
    rejected(
        "extern \"C\" fn install(#[callback_data(second)] first: fn() -> Unit, #[callback_data(first)] second: fn() -> Unit);",
        &[
            ("first: |fn() -> Unit", shape_error),
            ("second: |fn() -> Unit", shape_error),
        ],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(Missing) -> Unit, #[callback_data(handler)] state: fn() -> Unit);",
        &[
            ("Missing", "undefined type name `Missing`"),
            ("state: |fn() -> Unit", shape_error),
        ],
    );
}

#[test]
fn external_callback_layout_preserves_length_state_and_c_order() {
    for suffix in ["", GENERIC_PATH] {
        let source = format!(
            "struct State {{ value: f64 }} extern \"C\" fn mixed(#[length_of(bytes)] count: size_t, #[callback_data(handler)] data: &mut State, bytes: &[u8], handler: fn(c_int, &mut State) -> c_int, text: str);{suffix}"
        );
        for profile in PROFILES {
            let c = compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            assert!(c.contains("extern void mixed(size_t count, void *data, const u8 *bytes, int (*handler)(int, void *), const char *text);"), "{c}");
        }
    }
}

#[test]
fn external_callback_state_type_errors_suppress_dependent_mapping_errors() {
    rejected(
        "extern \"C\" fn install(handler: fn(&mut Missing) -> Unit, #[callback_data(handler)] data: &mut i32);",
        &[("Missing", "undefined type name `Missing`")],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(&mut i32) -> Unit, #[callback_data(handler)] data: &mut Missing);",
        &[("Missing", "undefined type name `Missing`")],
    );
    rejected(
        "extern \"C\" fn install(handler: fn(&mut i32) -> Unit, #[callback_data(handler)] data: &mut c_int);",
        &[(
            "data: &mut |c_int",
            "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
        )],
    );
}

#[test]
fn external_callback_canonicalizes_parameter_aliases_and_hidden_lengths() {
    for suffix in ["", GENERIC_PATH] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", format!("import model; import other; extern \"C\" fn mixed(#[length_of(bytes)] count: size_t, handler: fn(c_int, &mut model.State<i32>) -> Unit, bytes: &[u8], #[callback_data(handler)] data: &mut model.State<i32>);{suffix}"));
        sources.add_file("model.cyt", "pub struct State<T> { value: T }");
        sources.add_file("other.cyt", "import model; extern \"C\" fn mixed(#[length_of(input)] n: size_t, visit: fn(c_int, &mut model.State<i32>) -> Unit, input: &[u8], #[callback_data(visit)] context: &mut model.State<i32>);");
        for profile in PROFILES {
            let c = compile_program("root.cyt", &sources, profile)
                .unwrap_or_else(|d| panic!("{:?}", d.diagnostics));
            assert_eq!(c.matches("extern void mixed(").count(), 1, "{c}");
            assert!(
                c.contains(
                    "size_t count, void (*handler)(int, void *), const u8 *bytes, void *data);"
                ),
                "{c}"
            );
        }
    }
}

#[test]
fn external_callback_canonicalization_uses_roles_and_positions_not_names() {
    for suffix in ["", GENERIC_PATH] {
        for (other, succeeds) in [
            (
                "renamed: fn(&mut i32) -> Unit, #[callback_data(renamed)] context: &mut i32",
                true,
            ),
            (
                "renamed: fn(&mut bool) -> Unit, #[callback_data(renamed)] context: &mut bool",
                false,
            ),
            (
                "#[callback_data(renamed)] context: &mut i32, renamed: fn(&mut i32) -> Unit",
                false,
            ),
            (
                "first: fn(&mut i32) -> Unit, second: fn(&mut i32) -> Unit, #[callback_data(second)] left_state: &mut i32, #[callback_data(first)] right_state: &mut i32",
                false,
            ),
        ] {
            let first = if other.starts_with("first:") {
                "first: fn(&mut i32) -> Unit, second: fn(&mut i32) -> Unit, #[callback_data(first)] left_state: &mut i32, #[callback_data(second)] right_state: &mut i32"
            } else {
                "handler: fn(&mut i32) -> Unit, #[callback_data(handler)] data: &mut i32"
            };
            let mut sources = InMemoryModuleSource::new();
            sources.add_file(
                "root.cyt",
                format!("import a; import b; extern \"C\" fn install({first});{suffix}"),
            );
            sources.add_file("a.cyt", format!("extern \"C\" fn install({first});"));
            sources.add_file("b.cyt", format!("extern \"C\" fn install({other});"));
            for profile in PROFILES {
                let result = compile_program("root.cyt", &sources, profile);
                if succeeds {
                    let c = result.unwrap();
                    assert_eq!(c.matches("extern void install(").count(), 1, "{c}");
                } else {
                    let failure = result.unwrap_err();
                    assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
                    assert_eq!(
                        failure.diagnostics[0].message,
                        "extern \"C\" function `install` has a conflicting signature with an earlier declaration"
                    );
                }
            }
        }
    }
}

#[test]
fn declaration_only_callbacks_retain_nested_abi_dependencies() {
    for suffix in ["", GENERIC_PATH] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", format!("import model; extern \"C\" fn install(handler: fn(model.Packet, c_int, f32, &mut model.State) -> model.Packet, #[callback_data(handler)] data: &mut model.State);{suffix}"));
        sources.add_file("model.cyt", "#[repr(C)] pub struct Inner { value: f64 } #[repr(C)] pub struct Packet { inner: Inner } pub struct State { digits: i32 }");
        for profile in PROFILES {
            let c = compile_program("root.cyt", &sources, profile)
                .unwrap_or_else(|d| panic!("{:?}", d.diagnostics));
            let inner = c.find("typedef struct Inner {").unwrap();
            let packet = c.find("typedef struct Packet {").unwrap();
            let callback = c
                .find(
                    "extern void install(Packet (*handler)(Packet, int, f32, void *), void *data);",
                )
                .unwrap();
            assert!(inner < packet && packet < callback, "{c}");
            assert!(
                c.contains("#include <limits.h>") && c.contains("#include <float.h>"),
                "{c}"
            );
            assert!(c.contains("typedef struct State {"), "{c}");
            assert!(!c.contains("closure"), "{c}");
        }
    }
}

fn at(source: &str, needle: &str) -> Span {
    let (context, token) = needle.split_once('|').unwrap_or(("", needle));
    let start = source.find(&format!("{context}{token}")).unwrap() + context.len();
    Span::new(start, start + token.len())
}

fn compile(source: &str, profile: TargetProfile) -> Result<String, Vec<Diagnostic>> {
    compile_with_profile(
        CompileInput {
            source_name: "c_callbacks.cyt",
            source,
        },
        profile,
    )
    .map_err(|failure| failure.diagnostics)
}

fn rejected(source: &str, errors: &[(&str, &str)]) {
    let expected: Vec<_> = errors
        .iter()
        .map(|(needle, message)| Diagnostic::new(*message, at(source, needle)))
        .collect();
    for suffix in ["", GENERIC_PATH] {
        let source = format!("{source}{suffix}");
        for profile in PROFILES {
            assert_eq!(compile(&source, profile).unwrap_err(), expected, "{source}");
        }
    }
}

#[test]
fn callback_definition_allows_c_int_and_keeps_normal_symbol_rules() {
    for suffix in ["", GENERIC_PATH] {
        let source = format!(
            "#[callback] fn handler_with_a_name_longer_than_thirty_one_characters(event: c_int) -> c_int {{ return event; }}{suffix}"
        );
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        let function = &program.functions[0];
        assert_eq!(
            validated.resolved_type_at(function.params[0].binding_name().unwrap().token.span),
            &ResolvedType::CInt(CIntKind::Int)
        );
        assert_eq!(
            validated.resolved_type_at(function.name.token.span),
            &ResolvedType::CInt(CIntKind::Int)
        );
        for profile in PROFILES {
            compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        }
    }
}

#[test]
fn callback_state_uses_ordinary_mutable_object_references() {
    for suffix in ["", GENERIC_PATH] {
        let source = format!(
            "struct State {{ digits: i32 }}\n#[callback] fn visit(value: c_int, state: &mut State) -> c_int {{ state.digits = value as i32; return value; }}\nfn caller() {{ let mut state = State {{ digits: 0 }}; visit(7 as c_int, &mut state); }}{suffix}"
        );
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        let state = program.functions[0].params[1].binding_name().unwrap();
        assert_eq!(
            validated.parameter_passing_at(state.token.span),
            Some(ParameterPassing::Reference(ReferenceAccess::Mutable))
        );
        assert!(matches!(
            validated.resolved_type_at(state.token.span),
            ResolvedType::Struct(_)
        ));
        for profile in PROFILES {
            compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        }
    }
}

#[test]
fn callback_values_reuse_every_public_scalar_and_repr_c_type() {
    for ty in [
        "i8",
        "i16",
        "i32",
        "i64",
        "u8",
        "u16",
        "u32",
        "u64",
        "c_char",
        "c_schar",
        "c_uchar",
        "c_short",
        "c_ushort",
        "c_int",
        "c_uint",
        "c_long",
        "c_ulong",
        "c_longlong",
        "c_ulonglong",
        "size_t",
        "bool",
        "f32",
        "f64",
        "Packet",
    ] {
        for suffix in ["", GENERIC_PATH] {
            let source = format!(
                "#[repr(C)] struct Inner {{ value: i32 }}\n#[repr(C)] struct Packet {{ inner: Inner, flag: bool }}\n#[callback] fn reflect(value: {ty}) -> {ty} {{ return value; }}{suffix}"
            );
            for profile in PROFILES {
                compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            }
        }
    }
}

#[test]
fn callback_unit_returns_and_zero_arguments_are_accepted() {
    for definition in [
        "#[callback] fn implicit() {}",
        "#[callback] fn explicit() -> Unit {}",
        "#[callback] fn consume(value: c_int) -> Unit { let converted = value as i32; }",
    ] {
        for suffix in ["", GENERIC_PATH] {
            let source = format!("{definition}{suffix}");
            for profile in PROFILES {
                compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            }
        }
    }
}

#[test]
fn callback_state_is_not_limited_to_public_abi_values_or_last_position() {
    for parameters in [
        "state: &mut State, value: c_int",
        "first: i32, state: &mut State, last: bool",
        "value: c_int, state: &mut State",
        "state: &mut f64",
        "state: &mut [i32; 2]",
    ] {
        for suffix in ["", GENERIC_PATH] {
            let source = format!(
                "#[move] struct State {{ digits: i32 }}\n#[callback] fn visit({parameters}) {{}}{suffix}"
            );
            for profile in PROFILES {
                compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            }
        }
    }
    let source = "struct State<T> { value: T } #[callback] fn visit(state: &mut State<i32>) {}";
    for profile in PROFILES {
        compile(source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
    }
}

#[test]
fn callback_values_reject_unsupported_types_at_the_type() {
    let abi_message = "callback function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)";
    for (ty, value) in [
        ("str", "\"value\""),
        ("[i32; 2]", "[1, 2]"),
        ("(i32, bool)", "(1, true)"),
        ("Choice", "Choice::A()"),
    ] {
        let prefix = "enum Choice { A, B }\n";
        rejected(
            &format!("{prefix}#[callback] fn bad(value: {ty}) {{}}"),
            &[(&format!("value: |{ty}"), abi_message)],
        );
        rejected(
            &format!("{prefix}#[callback] fn bad() -> {ty} {{ return {value}; }}"),
            &[(&format!("-> |{ty}"), abi_message)],
        );
    }
    rejected(
        "struct Record { value: i32 } #[callback] fn bad(value: Record) {}",
        &[(
            "value: |Record",
            "struct `Record` must be declared with `#[repr(C)]` to be used in callback function types",
        )],
    );
    rejected(
        "struct Record { value: i32 } #[callback] fn bad() -> Record { return Record { value: 1 }; }",
        &[(
            "-> |Record",
            "struct `Record` must be declared with `#[repr(C)]` to be used in callback function types",
        )],
    );
    rejected(
        "#[move] struct Owned { value: i32 } #[callback] fn bad(value: Owned) {}",
        &[(
            "value: |Owned",
            "move types cannot be used in callback function types at the external C boundary",
        )],
    );
    rejected(
        "struct Box<T> { value: T } #[callback] fn bad(value: Box<i32>) {}",
        &[(
            "Box<i32>",
            "generic types cannot be used in callback function types at the external C boundary",
        )],
    );
    rejected(
        "#[callback] fn bad(value: fn(i32) -> Unit) {}",
        &[(
            "fn(i32) -> Unit",
            "function types cannot be used in callback function signatures at the external C boundary",
        )],
    );
    rejected(
        "#[callback] fn bad(value: Unit) {}",
        &[("Unit", "`Unit` is not allowed in this type position")],
    );
}

#[test]
fn callback_rejects_shared_slice_and_multiple_states() {
    let state_message = "callback state must be a mutable object reference (`&mut T`), not a shared reference or slice";
    for ty in ["&i32", "&mut [i32]", "&[i32]", "&c_int"] {
        rejected(
            &format!("#[callback] fn bad(state: {ty}) {{}}"),
            &[(ty, state_message)],
        );
    }
    rejected(
        "#[callback] fn bad(first: &mut i32, second: &mut bool) {}",
        &[(
            "&mut bool",
            "callback functions can have at most one mutable state reference",
        )],
    );
    rejected(
        "#[callback] fn bad(state: &mut c_int) {}",
        &[(
            "c_int",
            "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
        )],
    );
    rejected(
        "#[callback] fn bad(state: &mut &mut i32) {}",
        &[("state: &mut |&", "references to references are not allowed")],
    );
    rejected(
        "#[callback] fn bad() -> &mut i32 {}",
        &[(
            "&",
            "reference types are only allowed as function parameter types",
        )],
    );
    rejected(
        "#[callback] fn bad<T>(value: T) {}",
        &[(
            "#[callback]",
            "`#[callback]` requires a non-generic named top-level function definition",
        )],
    );
}

#[test]
fn callback_type_resolution_suppresses_dependent_abi_diagnostics() {
    rejected(
        "#[callback] fn bad(value: Missing) -> Missing {}",
        &[
            ("value: |Missing", "undefined type name `Missing`"),
            ("-> |Missing", "undefined type name `Missing`"),
        ],
    );
}

#[test]
fn callback_boundary_does_not_enable_c_int_in_normal_function_types() {
    rejected(
        "#[callback] fn valid(value: c_int) -> c_int { return value; } fn ordinary(value: c_int) -> c_int {}",
        &[
            (
                "ordinary(value: |c_int",
                "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
            ),
            (
                "ordinary(value: c_int) -> |c_int",
                "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
            ),
        ],
    );
}

const CALLBACK_SHAPE: &str =
    "callback argument must name a non-generic top-level `#[callback]` function definition";

fn validate_rejected(source: &str, errors: &[(&str, &str)]) {
    let expected: Vec<_> = errors
        .iter()
        .map(|(needle, message)| Diagnostic::new(*message, at(source, needle)))
        .collect();
    for suffix in ["", GENERIC_PATH] {
        let source = format!("{source}{suffix}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}\n{:?}",
            parser.diagnostics
        );
        assert_eq!(
            validate_program(&program).unwrap_err(),
            expected,
            "{source}"
        );
    }
}

#[test]
fn callback_argument_shapes_preserve_shadowing_and_reject_external_thunks() {
    for (definition, argument, prefix) in [
        (
            "fn handler(value: i32) -> i32 { return value; }",
            "handler",
            "",
        ),
        (
            "fn handler<T>(value: T) -> T { return value; }",
            "handler",
            "",
        ),
        ("extern \"C\" fn handler(value: i32) -> i32;", "handler", ""),
        ("extern \"C\" fn handler(text: str);", "handler", ""),
        (
            "extern \"C\" fn handler(bytes: &[u8], #[length_of(bytes)] count: size_t);",
            "handler",
            "",
        ),
        (
            "#[callback] fn handler(value: i32) -> i32 { return value; }",
            "handler",
            "let handler = 1;",
        ),
        (
            "",
            "local",
            "let local = fn(value: i32) -> i32 { return value; };",
        ),
        ("", "fn(value: i32) -> i32 { return value; }", ""),
        (
            "struct Record { value: i32 } impl Record { fn method(self: &Self, value: i32) -> i32 { return value; } }",
            "Record.method",
            "",
        ),
    ] {
        let source = format!(
            "extern \"C\" fn install(handler: fn(i32) -> i32); {definition} fn caller() {{ {prefix} install({argument}); }}"
        );
        validate_rejected(
            &source,
            &[(
                &format!("caller() {{ {prefix} install(|{argument}"),
                CALLBACK_SHAPE,
            )],
        );
    }
}

#[test]
fn callback_arguments_compare_the_full_abi_signature() {
    for (expected, parameters, result, body, found) in [
        ("fn(i32) -> i32", "", "i32", "return 0;", "fn() -> i32"),
        (
            "fn(i32, bool) -> i32",
            "flag: bool, value: i32",
            "i32",
            "return value;",
            "fn(bool, i32) -> i32",
        ),
        (
            "fn(i32) -> i32",
            "value: u32",
            "i32",
            "return 0;",
            "fn(u32) -> i32",
        ),
        (
            "fn(i32) -> i32",
            "value: i32",
            "bool",
            "return false;",
            "fn(i32) -> bool",
        ),
        (
            "fn(i32) -> i32",
            "value: c_int",
            "i32",
            "return 0;",
            "fn(c_int) -> i32",
        ),
        (
            "fn(i32) -> Unit",
            "value: &mut i32",
            "Unit",
            "",
            "fn(&mut i32) -> Unit",
        ),
    ] {
        let source = format!(
            "extern \"C\" fn install(handler: {expected}); #[callback] fn handler({parameters}) -> {result} {{ {body} }} fn caller() {{ install(handler); }}"
        );
        validate_rejected(
            &source,
            &[(
                "{ install(|handler",
                &format!("expected callback `{expected}`, found `{found}`"),
            )],
        );
    }
    validate_rejected(
        "extern \"C\" fn install(handler: fn(&mut i32, bool) -> Unit, #[callback_data(handler)] state: &mut i32); #[callback] fn handler(flag: bool, state: &mut i32) {} fn caller() { let mut state = 1; install(handler, &mut state); }",
        &[(
            "1; install(|handler",
            "expected callback `fn(&mut i32, bool) -> Unit`, found `fn(bool, &mut i32) -> Unit`",
        )],
    );
}

#[test]
fn callback_selection_is_body_scoped_for_generic_and_literal_bodies() {
    use cytlus::types::{BodyId, BodyOwner, FunctionId};
    for source in [
        "extern \"C\" fn install(handler: fn() -> Unit); #[callback] fn handler() {} fn caller<T>(value: T) { install(handler); } #[export] fn entry() { caller::<i32>(1); caller::<bool>(false); }",
        "extern \"C\" fn install(handler: fn() -> Unit); #[callback] fn handler() {} fn invoke(f: fn() -> Unit) { f(); } fn caller<T>(value: T) { invoke(fn() -> Unit { install(handler); }); } #[export] fn entry() { caller::<i32>(1); caller::<bool>(false); }",
        "extern \"C\" fn install(handler: fn() -> Unit); #[callback] fn handler() {} fn invoke(f: fn() -> Unit) { f(); } #[export] fn caller() { invoke(fn() -> Unit { install(handler); }); }",
    ] {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}\n{:?}",
            parser.diagnostics
        );
        let validated = validate_program(&program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        let arguments = validated.callback_arguments();
        assert!(!arguments.is_empty());
        let mut concrete = 0;
        let mut declarations = 0;
        for (body, site, target) in arguments {
            assert_eq!(site, at(source, "{ install(|handler"));
            assert_eq!(target, FunctionId(0));
            let facts = validated.body_analysis(body).unwrap();
            assert_eq!(facts.callback_arguments, vec![(site, target)]);
            assert!(facts.calls.iter().all(|(call, _)| *call != site));
            let owner = match body {
                BodyId::Function(owner) => {
                    assert!(!source.contains("invoke(fn"));
                    owner
                }
                BodyId::Literal { owner, .. } => {
                    assert!(source.contains("invoke(fn"));
                    owner
                }
            };
            match owner {
                BodyOwner::Concrete(_) => concrete += 1,
                BodyOwner::Declaration(_) => declarations += 1,
            }
        }
        assert_eq!(concrete, if source.contains("caller<T>") { 2 } else { 1 });
        assert_eq!(declarations, usize::from(source.contains("caller<T>")));
        for profile in PROFILES {
            let c = compile(source, profile).unwrap();
            assert_eq!(
                c.matches("static void cytlus_callback_0(void) {").count(),
                1,
                "{c}"
            );
            assert!(c.contains("install(cytlus_callback_0);"), "{c}");
        }
    }
}

#[test]
fn callback_names_obey_module_visibility() {
    use cytlus::modules::load_program;
    for suffix in ["", GENERIC_PATH] {
        for (definition, argument, expected) in [
            ("#[callback] pub fn handler() {}", "child.handler", None),
            (
                "#[callback] fn handler() {}",
                "child.handler",
                Some("function `handler` is not public in module `child`"),
            ),
            (
                "#[callback] pub fn handler() {}",
                "child.missing",
                Some("undefined function `missing`"),
            ),
        ] {
            let source = format!(
                "import child; extern \"C\" fn install(handler: fn() -> Unit); fn caller() {{ install({argument}); }}{suffix}"
            );
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("root.cyt", &source);
            sources.add_file("child.cyt", definition);
            let loaded = load_program("root.cyt", &sources).unwrap();
            match expected {
                None => {
                    let validated = validate_program(&loaded.program).unwrap();
                    assert_eq!(validated.callback_arguments().len(), 1);
                    let (_, site, selected) = validated.callback_arguments()[0];
                    let function = &loaded.program.functions[selected.0];
                    assert_eq!(function.name.value, "handler");
                    assert_eq!(function.module, cytlus::ast::ModuleId(1));
                    assert_eq!(site, at(&source, &format!("install(|{argument}")));
                }
                Some(message) => {
                    let needle = if argument == "child.handler" {
                        "child.|handler"
                    } else {
                        "install(|child.missing"
                    };
                    assert_eq!(
                        validate_program(&loaded.program).unwrap_err(),
                        vec![Diagnostic::new(message, at(&source, needle))]
                    );
                }
            }
        }
    }
}

#[test]
fn callback_states_reuse_borrow_move_and_full_expression_checks() {
    let prefix = "extern \"C\" fn install(handler: fn(&mut i32) -> i32, #[callback_data(handler)] state: &mut i32) -> i32; #[callback] fn handler(state: &mut i32) -> i32 { return state; }";
    validate_rejected(
        &format!("{prefix} fn caller() {{ let state = 1; install(handler, &mut state); }}"),
        &[(
            "install(handler, &mut |state",
            "cannot create mutable reference to immutable place `state`",
        )],
    );
    validate_rejected(
        &format!("{prefix} fn caller() {{ let mut state = true; install(handler, &mut state); }}"),
        &[(
            "install(handler, |&mut state",
            "expected `i32`, found `bool`",
        )],
    );
    validate_rejected(
        &format!(
            "{prefix} fn caller() {{ let mut state = 1; let value = install(handler, &mut state) + state; }}"
        ),
        &[(
            "+ |state",
            "place overlaps a mutable reference call in the same full expression",
        )],
    );
    validate_rejected(
        "extern \"C\" fn paired(first: fn(&mut i32) -> Unit, second: fn(&mut i32) -> Unit, #[callback_data(first)] left: &mut i32, #[callback_data(second)] right: &mut i32); #[callback] fn handler(state: &mut i32) {} fn caller() { let mut state = 1; paired(handler, handler, &mut state, &mut state); }",
        &[(
            "paired(handler, handler, &mut state, |&mut state",
            "overlapping reference arguments are not allowed when either is mutable",
        )],
    );
    validate_rejected(
        "#[move] struct State { value: i32 } extern \"C\" fn install(handler: fn(&mut State) -> Unit, #[callback_data(handler)] state: &mut State); #[callback] fn handler(state: &mut State) {} fn caller() { let mut state = State { value: 1 }; let owned = state; install(handler, &mut state); }",
        &[("install(handler, &mut |state", "use of moved value")],
    );
}

#[test]
fn callback_selection_with_effectful_siblings_emits_the_static_entry() {
    for suffix in ["", GENERIC_PATH] {
        let source = format!(
            "extern \"C\" fn install(before: i32, handler: fn(&mut i32) -> Unit, #[callback_data(handler)] state: &mut i32, after: i32); #[callback] fn handler(state: &mut i32) {{}} fn effect() -> i32 {{ return 1; }} #[export] fn caller() {{ let mut state = 0; install(effect(), handler, &mut state, effect()); state = 2; }}{suffix}"
        );
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        assert_eq!(validated.callback_arguments().len(), 1);
        for profile in PROFILES {
            let c = compile(&source, profile).unwrap();
            assert!(c.contains(", cytlus_callback_0, &state, "), "{c}");
            assert!(!c.contains("install(effect(),"), "{c}");
        }
    }
}

#[test]
fn callback_calls_preserve_opaque_slots_checks_nullable_results_and_propagation() {
    let source = r#"
import std;
extern "C" type Handle;
extern "C" fn mixed(before: i32, #[length_of(bytes)] n: i8, cb: fn(c_int, &mut Handle) -> c_int, #[callback_data(cb)] state: &mut Handle, bytes: &[u8], text: str, other: &Handle, after: i32) -> std.Option<Handle>;
#[callback] fn handler(value: c_int, state: &mut Handle) -> c_int { return value; }
extern "C" fn mark(value: i32) -> i32;
extern "C" fn open() -> Handle;
fn main() -> i32 {
    let mut state: Handle = open();
    let other: Handle = open();
    ordinary(&mut state, &other);
    let kept = propagated(&mut state, &other);
    return 0;
}
fn next() -> std.Option<i32> { return std.Option::<i32>::Some(mark(2)); }
fn ordinary(state: &mut Handle, other: &Handle) {
    let bytes: [u8; 1] = [1];
    let found = mixed(mark(1), handler, &mut state, &bytes, "valid", &other, mark(3));
}
fn propagated(state: &mut Handle, other: &Handle) -> std.Option<Handle> {
    let bytes: [u8; 1] = [1];
    return mixed(mark(1), handler, &mut state, &bytes, "a\0b", &other, next()?);
}
"#;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("callback-call-c11");
    std::fs::create_dir_all(&dir).unwrap();
    let header = dir.join("boundary.h");
    std::fs::write(&header, r#"
#include <stdint.h>
struct Handle;
extern struct Handle *mixed(int32_t, int8_t, int (*)(int, void *), void *, const uint8_t *, const char *, const struct Handle *, int32_t);
static int check_callback_type(int (*entry)(int, void *), void *slot) { return entry(7, slot); }
"#).unwrap();
    for profile in PROFILES {
        let c = compile(source, profile).unwrap();
        assert!(c.contains("int (*cb)(int, void *), void *state"), "{c}");
        assert!(
            c.contains("int (*cb)(int, void *), struct Handle * *state"),
            "{c}"
        );
        assert!(c.contains("return handler(cytlus_callback_argument, (struct Handle * *)cytlus_callback_argument_0);"), "{c}");
        assert!(c.contains("cytlus_callback_0, &(*state),"), "{c}");
        assert!(!c.contains("cytlus_callback_0, *state,"), "{c}");
        assert!(c.contains("cytlus_length_"), "{c}");
        assert!(c.contains("cytlus_str_c_string("), "{c}");
        assert!(c.contains("(cytlus_extern_mixed("), "{c}");
        let propagated = &c[c.rfind(" propagated(").unwrap()..];
        let before = propagated.find("mark(1)").unwrap();
        let nul = propagated.find("cytlus_str_c_string(").unwrap();
        let next = propagated.find("next()").unwrap();
        let call = propagated.find("cytlus_extern_mixed(").unwrap();
        assert!(before < nul && nul < next && next < call, "{propagated}");
        assert!(propagated[next..call].contains("return "), "{propagated}");
        let generated = dir.join(format!("{profile:?}.c"));
        std::fs::write(&generated, &c).unwrap();
        for cc in ["gcc", "clang"] {
            let output = std::process::Command::new(cc)
                .args([
                    "-std=c11",
                    "-pedantic-errors",
                    "-Werror=incompatible-pointer-types",
                    "-fsyntax-only",
                    "-include",
                ])
                .arg(&header)
                .arg(&generated)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{cc} {profile:?}: {}\n{c}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn callback_diagnostics_keep_checking_generic_and_literal_bodies() {
    let stateful = "extern \"C\" fn install(handler: fn(&mut i32) -> i32, #[callback_data(handler)] state: &mut i32) -> i32; #[callback] fn handler(state: &mut i32) -> i32 { return state; }";
    let owned = "#[move] struct State { value: i32 } extern \"C\" fn install(handler: fn(&mut State) -> Unit, #[callback_data(handler)] state: &mut State); #[callback] fn handler(state: &mut State) {}";
    let paired = "extern \"C\" fn paired(first: fn(&mut i32) -> Unit, #[callback_data(first)] left: &mut i32, second: fn(&mut i32) -> Unit, #[callback_data(second)] right: &mut i32); #[callback] fn handler(state: &mut i32) {}";
    let moving = "#[move] struct State { value: i32 } extern \"C\" fn install(handler: fn(&mut State) -> Unit, #[callback_data(handler)] state: &mut State, code: i32); #[callback] fn handler(state: &mut State) {} fn consume(state: State) -> i32 { return state.value; }";
    for (prefix, statements, needle, message) in [
        (
            stateful,
            "let mut state = 1; let handler = 7; install(handler, &mut state);",
            "= 7; install(|handler",
            CALLBACK_SHAPE,
        ),
        (
            stateful,
            "let mut state = 1; let result = install(handler, &mut state) + state;",
            "+ |state",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            owned,
            "let mut state = State { value: 1 }; let moved = state; install(handler, &mut state);",
            "install(handler, &mut |state",
            "use of moved value",
        ),
        (
            paired,
            "let mut state = 1; paired(handler, &mut state, handler, &mut state);",
            "paired(handler, &mut state, handler, |&mut state",
            "overlapping reference arguments are not allowed when either is mutable",
        ),
        (
            moving,
            "let mut state = State { value: 1 }; install(handler, &mut state, consume(state));",
            "install(handler, |&mut state",
            "reference argument overlaps a move in another argument of the same call",
        ),
    ] {
        for body in [
            format!(
                "fn caller<T>(value: T) {{ {statements} }} fn call_generic() {{ caller::<i32>(1); }}"
            ),
            format!(
                "fn invoke(f: fn() -> Unit) {{ f(); }} fn caller() {{ invoke(fn() -> Unit {{ {statements} }}); }}"
            ),
            format!(
                "fn invoke(f: fn() -> Unit) {{ f(); }} fn caller<T>(value: T) {{ invoke(fn() -> Unit {{ {statements} }}); }} fn call_generic() {{ caller::<i32>(1); }}"
            ),
        ] {
            let source = format!("{prefix} {body}");
            validate_rejected(&source, &[(needle, message)]);
        }
    }
}

#[test]
fn callback_paired_states_allow_disjoint_places_and_reborrows() {
    for suffix in ["", GENERIC_PATH] {
        let source = format!(
            "struct State {{ left: i32, right: i32 }} extern \"C\" fn paired(first: fn(&mut i32) -> Unit, #[callback_data(first)] left: &mut i32, second: fn(&mut i32) -> Unit, #[callback_data(second)] right: &mut i32); #[callback] fn handler(state: &mut i32) {{}} fn caller(state: &mut State) {{ paired(handler, &mut state.left, handler, &mut state.right); state.left = 2; }}{suffix}"
        );
        let mut parser = Parser::new(Lexer::new(source.clone()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
        assert_eq!(validated.callback_arguments().len(), 2);
    }
}

#[test]
fn callback_defer_selection_preserves_the_earlier_name_binding() {
    let prefix = "extern \"C\" fn install(callback: fn(i32) -> i32); #[callback] fn handler(value: i32) -> i32 { return value; }";
    for caller in [
        "fn caller() -> i32 { defer install(handler); let handler: i32 = 1; return handler; }",
        "fn caller<T>(value: T) -> i32 { defer install(handler); let handler: i32 = 1; return handler; } fn instantiate_callback() -> i32 { return caller::<i32>(1); }",
        "fn invoke(f: fn() -> i32) -> i32 { return f(); } fn caller() -> i32 { return invoke(fn() -> i32 { defer install(handler); let handler: i32 = 1; return handler; }); }",
    ] {
        let source = format!("{prefix} {caller}");
        let errors = [(
            "let |handler",
            "`handler` is used by an earlier `defer` in this block and cannot be declared again",
        )];
        validate_rejected(&source, &errors);
        rejected(&source, &errors);
    }
}

#[test]
fn callback_defer_qualified_selection_allows_a_later_unqualified_local() {
    use cytlus::modules::load_program;
    for (caller, call) in [
        ("fn caller() -> i32", "caller()"),
        ("fn caller<T>(value: T) -> i32", "caller::<i32>(1)"),
    ] {
        for suffix in ["", GENERIC_PATH] {
            let source = format!(
                "import child; extern \"C\" fn install(callback: fn(i32) -> i32); {caller} {{ defer install(child.handler); let handler: i32 = 1; return handler; }} fn main() -> i32 {{ return {call}; }}{suffix}"
            );
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("root.cyt", &source);
            sources.add_file(
                "child.cyt",
                "#[callback] pub fn handler(value: i32) -> i32 { return value; }",
            );
            let loaded = load_program("root.cyt", &sources).unwrap();
            let validated =
                validate_program(&loaded.program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            let arguments = validated.callback_arguments();
            assert!(!arguments.is_empty());
            assert!(arguments.iter().all(|(_, site, target)| {
                *site == at(&source, "install(|child.handler")
                    && loaded.program.functions[target.0].module == cytlus::ast::ModuleId(1)
            }));
            for profile in PROFILES {
                let c = compile_program("root.cyt", &sources, profile).unwrap();
                assert!(c.contains("install(cytlus_callback_"), "{c}");
            }
        }
    }
}
