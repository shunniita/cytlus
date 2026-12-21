use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::types::{CIntKind, CastPlan, IntWidth, ResolvedType};
use cytlus::validated::validate_program;
use cytlus::{CompileInput, TargetProfile, compile_with_profile};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

const C_INT_TYPES: [(&str, &str); 12] = [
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
];

fn compile(source: &str, profile: TargetProfile) -> Result<String, Vec<Diagnostic>> {
    compile_with_profile(
        CompileInput {
            source_name: "c_scalar_types.cyt",
            source,
        },
        profile,
    )
    .map_err(|failure| failure.diagnostics)
}

fn validate(source: &str) -> Result<(), Vec<Diagnostic>> {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "{source}\n{:?}",
        parser.diagnostics
    );
    validate_program(&program).map(|_| ())
}

fn at(source: &str, needle: &str) -> Span {
    let start = source.find(needle).unwrap();
    Span::new(start, start + needle.len())
}

#[test]
fn all_c_int_types_are_accepted_at_c_boundary_and_in_local_variables() {
    for profile in PROFILES {
        for (ty, c_ty) in C_INT_TYPES {
            let source = format!(
                r#"
extern "C" fn read_val() -> {ty};
extern "C" fn roundtrip(value: {ty}, read: &{ty}, write: &mut {ty}) -> {ty};

#[export]
fn pass_through(input: {ty}) -> {ty} {{
    let annotated: {ty} = input;
    let inferred = read_val();
    let mut slot: {ty} = annotated;
    slot = inferred;
    return roundtrip(input, &annotated, &mut slot);
}}
"#
            );
            let c = compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            assert!(
                c.contains(&format!("extern {c_ty} read_val(void);")),
                "missing read_val prototype for {ty} ({profile:?}):\n{c}"
            );
            assert!(
                c.contains(&format!(
                    "extern {c_ty} roundtrip({c_ty} value, const {c_ty} *read, {c_ty} *write);"
                )),
                "missing roundtrip prototype for {ty} ({profile:?}):\n{c}"
            );
            assert!(
                c.contains(&format!("{c_ty} pass_through({c_ty} input)")),
                "missing pass_through definition for {ty} ({profile:?}):\n{c}"
            );
        }
    }
}

#[test]
fn c_int_types_work_when_program_also_contains_generic_functions() {
    for profile in PROFILES {
        for (ty, c_ty) in C_INT_TYPES {
            let source = format!(
                r#"
struct Box<T> {{
    value: T,
}}

fn identity<T>(x: T) -> T {{
    return x;
}}

extern "C" fn read_val() -> {ty};
extern "C" fn roundtrip(value: {ty}, read: &{ty}, write: &mut {ty}) -> {ty};

#[export]
fn pass_through(input: {ty}) -> {ty} {{
    let boxed: Box<i32> = Box::<i32> {{ value: identity::<i32>(1) }};
    let _keep: i32 = boxed.value;
    let annotated: {ty} = input;
    let inferred = read_val();
    let mut slot: {ty} = annotated;
    slot = inferred;
    return roundtrip(input, &annotated, &mut slot);
}}
"#
            );
            let c = compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            assert!(
                c.contains(&format!(
                    "extern {c_ty} roundtrip({c_ty} value, const {c_ty} *read, {c_ty} *write);"
                )),
                "missing roundtrip prototype for {ty} ({profile:?}):\n{c}"
            );
            assert!(
                c.contains(&format!("{c_ty} pass_through({c_ty} input)")),
                "missing pass_through definition for {ty} ({profile:?}):\n{c}"
            );
        }
    }
}

#[test]
fn c_int_references_are_rejected_in_exports_and_boundary_returns() {
    for profile in PROFILES {
        for (ty, _) in C_INT_TYPES {
            for access in ["&", "&mut "] {
                let source = format!("#[export] fn inspect(p: {access}{ty}) {{}}");
                assert_eq!(
                    compile(&source, profile).unwrap_err(),
                    [Diagnostic::new(
                        "references cannot be used at the external C boundary",
                        at(&source, "&"),
                    )],
                    "{source}"
                );

                let source = format!("extern \"C\" fn inspect() -> {access}{ty};");
                assert_eq!(
                    compile(&source, profile).unwrap_err(),
                    [Diagnostic::new(
                        "reference types are only allowed as function parameter types",
                        at(&source, "&"),
                    )],
                    "{source}"
                );

                let source = format!("#[export] fn inspect() -> {access}{ty} {{}}");
                assert_eq!(
                    compile(&source, profile).unwrap_err(),
                    [Diagnostic::new(
                        "reference types are only allowed as function parameter types",
                        at(&source, "&"),
                    )],
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn abi_boundary_rejection_message_lists_c_integer_and_float_types() {
    validate("extern \"C\" fn f(v: str);").unwrap();
    for profile in PROFILES {
        let extern_source = "extern \"C\" fn f() -> str;";
        let extern_diagnostics = compile(extern_source, profile).unwrap_err();
        assert_eq!(
            extern_diagnostics,
            [Diagnostic::new(
                "external function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)",
                at(extern_source, "str"),
            )]
        );

        let export_source = "#[export] fn g(v: str) {}";
        let export_diagnostics = compile(export_source, profile).unwrap_err();
        assert_eq!(
            export_diagnostics,
            [Diagnostic::new(
                "exported function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)",
                at(export_source, "str"),
            )]
        );
    }
}

fn assert_c_int_position_rejected(source: &str, ty: &str) {
    let expected = [Diagnostic::new(
        format!(
            "C integer type `{ty}` can only be used at the C boundary and in local variables; convert with `as`"
        ),
        at(source, ty),
    )];
    assert_eq!(
        compile(source, TargetProfile::Hosted).unwrap_err(),
        expected,
        "{source}"
    );
}

#[test]
fn ordinary_function_parameter_and_return_reject_c_int() {
    for (ty, _) in C_INT_TYPES {
        assert_c_int_position_rejected(&format!("fn f(x: {ty}) {{}}"), ty);
        assert_c_int_position_rejected(&format!("fn f(x: &{ty}) {{}}"), ty);
        assert_c_int_position_rejected(&format!("fn f(x: &mut {ty}) {{}}"), ty);
        assert_c_int_position_rejected(&format!("fn f() -> {ty} {{ return 0; }}"), ty);
    }
}

#[test]
fn struct_field_including_repr_c_rejects_c_int() {
    for (ty, _) in C_INT_TYPES {
        assert_c_int_position_rejected(&format!("struct S {{ x: {ty} }}"), ty);
        assert_c_int_position_rejected(&format!("#[repr(C)] struct S {{ x: {ty} }}"), ty);
        assert_c_int_position_rejected(&format!("struct G<T> {{ x: {ty}, y: T }}"), ty);
    }
}

#[test]
fn enum_payload_rejects_c_int() {
    for (ty, _) in C_INT_TYPES {
        assert_c_int_position_rejected(&format!("enum E {{ A({ty}) }}"), ty);
        assert_c_int_position_rejected(&format!("enum G<T> {{ A({ty}), B(T) }}"), ty);
    }
}

#[test]
fn array_slice_and_tuple_elements_apply_c_int_position_rules() {
    for (ty, _) in C_INT_TYPES {
        if ty == "c_char" {
            let source = "fn f(s: &[c_char]) { let _a: [c_char; 2] = [s[0], s[0]]; }";
            for profile in PROFILES {
                compile(source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            }
        } else {
            assert_c_int_position_rejected(&format!("fn f() {{ let a: [{ty}; 2] = 0; }}"), ty);
            assert_c_int_position_rejected(&format!("fn f(s: &[{ty}]) {{}}"), ty);
        }
        assert_c_int_position_rejected(&format!("fn f() {{ let t: ({ty}, i32) = (0, 1); }}"), ty);
    }
}

#[test]
fn type_argument_rejects_c_int() {
    for (ty, _) in C_INT_TYPES {
        assert_c_int_position_rejected(
            &format!("struct Box<T> {{ v: T }}\nfn f() {{ let _b: Box<{ty}> = 0; }}"),
            ty,
        );
        assert_c_int_position_rejected(
            &format!("fn id<T>(x: T) -> T {{ return x; }}\nfn f() {{ let _x = id::<{ty}>(0); }}"),
            ty,
        );
        assert_c_int_position_rejected(
            &format!(
                "trait Tr {{ fn make() -> Self; }}\nfn f() {{ let _x = Tr::<{ty}>::make(); }}"
            ),
            ty,
        );
    }
}

#[test]
fn closure_parameter_and_return_reject_c_int() {
    for (ty, _) in C_INT_TYPES {
        assert_c_int_position_rejected(
            &format!("fn f() {{ let _c = fn(x: {ty}) -> i32 {{ return 0; }}; }}"),
            ty,
        );
        assert_c_int_position_rejected(
            &format!("fn f() {{ let _c = fn(x: i32) -> {ty} {{ return x; }}; }}"),
            ty,
        );
        assert_c_int_position_rejected(&format!("fn apply(cb: fn({ty}) -> i32) {{}}"), ty);
        assert_c_int_position_rejected(&format!("fn apply(cb: fn(i32) -> {ty}) {{}}"), ty);
    }
}

#[test]
fn constructor_path_rejects_c_int() {
    for (ty, _) in C_INT_TYPES {
        assert_c_int_position_rejected(&format!("fn f() {{ let _x = {ty}::A(); }}"), ty);
        assert_c_int_position_rejected(
            &format!("fn id<T>(x: T) -> T {{ return x; }}\nfn f() {{ let _x = {ty}::A(); }}"),
            ty,
        );
        assert_c_int_position_rejected(&format!("fn f() {{ let _x = {ty} {{}}; }}"), ty);
        assert_c_int_position_rejected(
            &format!("fn id<T>(x: T) -> T {{ return x; }}\nfn f() {{ let _x = {ty} {{}}; }}"),
            ty,
        );
        assert_c_int_position_rejected(
            &format!("enum E {{ A }}\nfn f(x: E) {{ match (x) {{ {ty}::A() => {{}} }} }}"),
            ty,
        );
    }
}

#[test]
fn conversion_target_is_not_rejected_as_disallowed_position() {
    for (ty, _) in C_INT_TYPES {
        let source = format!("fn f() {{ let _x = 0 as {ty}; }}");
        validate(&source).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
    }
}

#[test]
fn negative_const_cast_to_unsigned_c_int_is_rejected() {
    let unsigned_types = [
        "c_uchar",
        "c_ushort",
        "c_uint",
        "c_ulong",
        "c_ulonglong",
        "size_t",
    ];
    for ty in unsigned_types {
        let cast = format!("-1 as {ty}");
        let source = format!("fn f() {{ let _x = {cast}; }}");
        assert_eq!(
            compile(&source, TargetProfile::Hosted).unwrap_err(),
            [Diagnostic::new(
                format!("`-1` does not fit in `{ty}` on any C implementation"),
                at(&source, &cast),
            )],
            "{source}"
        );
    }

    let cases = [
        (
            "fn f() { let _x = -(1) as c_ulonglong; }",
            "-(1) as c_ulonglong",
            "-1",
            "c_ulonglong",
        ),
        (
            "fn f() { let _x = ---1 as c_ulonglong; }",
            "---1 as c_ulonglong",
            "-1",
            "c_ulonglong",
        ),
        (
            "const NEG: i32 = -1;\nfn f() { let _x = NEG as c_ulong; }",
            "NEG as c_ulong",
            "-1",
            "c_ulong",
        ),
    ];
    for (source, cast, value, ty) in cases {
        assert_eq!(
            compile(source, TargetProfile::Hosted).unwrap_err(),
            [Diagnostic::new(
                format!("`{value}` does not fit in `{ty}` on any C implementation"),
                at(source, cast),
            )],
            "{source}"
        );
    }
}

#[test]
fn constant_type_annotation_rejects_c_int() {
    for (ty, _) in C_INT_TYPES {
        assert_c_int_position_rejected(&format!("const X: {ty} = 1;"), ty);
    }
}

#[test]
fn c_int_casts_type_check_for_valid_and_runtime_checked_constants() {
    let cases = [
        "fn f() { let _x = -1 as c_char; }",
        "fn f() { let _x = -1 as c_int; }",
        "fn f() { let _x = (-2147483647 - 1) as c_int; }",
        "fn f() { let _x = 70000 as c_int; }",
        "fn f() { let _x = --1 as c_uint; }",
        "const POS: i32 = 1;\nfn f() { let _x = POS as c_ulong; }",
        "extern \"C\" fn get() -> c_int;\nfn f() { let _a: i32 = get() as i32; let _b: c_long = get() as c_long; }",
    ];
    for source in cases {
        validate(source).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
    }

    let source = "extern \"C\" fn get() -> c_int;\nfn f() { let _a: i32 = get() as i32; let _b: c_long = get() as c_long; let _c: c_char = -1 as c_char; }";
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let validated = validate_program(&program).unwrap_or_else(|d| panic!("{d:?}"));
    assert_eq!(
        validated.cast_plan_at(at(source, "get() as i32")),
        &CastPlan {
            source: ResolvedType::CInt(CIntKind::Int),
            target: ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            },
        }
    );
    assert_eq!(
        validated.cast_plan_at(at(source, "get() as c_long")),
        &CastPlan {
            source: ResolvedType::CInt(CIntKind::Int),
            target: ResolvedType::CInt(CIntKind::Long),
        }
    );
    assert_eq!(
        validated.cast_plan_at(at(source, "-1 as c_char")),
        &CastPlan {
            source: ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            },
            target: ResolvedType::CInt(CIntKind::Char),
        }
    );
}

#[test]
fn generic_function_and_trait_method_signatures_reject_c_int() {
    for (ty, _) in C_INT_TYPES {
        assert_c_int_position_rejected(&format!("fn f<T>(x: {ty}, y: T) -> T {{ return y; }}"), ty);
        assert_c_int_position_rejected(&format!("fn f<T>(x: T) -> {ty} {{ return 0; }}"), ty);
        assert_c_int_position_rejected(&format!("trait Tr {{ fn m(self: Self, x: {ty}); }}"), ty);
        assert_c_int_position_rejected(&format!("trait Tr {{ fn m(self: Self) -> {ty}; }}"), ty);
        assert_c_int_position_rejected(
            &format!(
                "fn id<T>(x: T) -> T {{ return x; }}\ntrait Tr {{ fn m(self: Self, x: {ty}); }}"
            ),
            ty,
        );
        assert_c_int_position_rejected(
            &format!(
                "fn id<T>(x: T) -> T {{ return x; }}\ntrait Tr {{ fn m(self: Self) -> {ty}; }}"
            ),
            ty,
        );
    }
}

#[test]
fn c_int_names_are_reserved_for_type_declarations() {
    for (name, _) in C_INT_TYPES {
        let cases = [
            (format!("struct {name} {{}}"), "struct"),
            (format!("struct {name}<T> {{}}"), "struct"),
            (format!("enum {name} {{ A }}"), "enum"),
            (format!("enum {name}<T> {{ A }}"), "enum"),
            (format!("trait {name} {{}}"), "trait"),
            (format!("struct Holder<{name}> {{}}"), "type parameter"),
            (format!("enum Wrapper<{name}> {{ A }}"), "type parameter"),
            (format!("fn generic<{name}>() {{}}"), "type parameter"),
        ];
        for (source, kind) in cases {
            assert_eq!(
                compile(&source, TargetProfile::Hosted).unwrap_err(),
                [Diagnostic::new(
                    format!("reserved type name `{name}` cannot be used as a {kind} name"),
                    at(&source, name),
                )],
                "{source}"
            );
        }
    }
}

#[test]
fn c_int_and_size_t_remain_valid_value_and_function_names() {
    let source = r#"
fn c_int(size_t: i32) -> i32 {
    let c_int: i32 = size_t;
    return c_int;
}

fn size_t(c_int: i32) -> i32 {
    let size_t: i32 = c_int;
    return size_t;
}
"#;
    for profile in PROFILES {
        compile(source, profile).unwrap_or_else(|d| panic!("{profile:?}:\n{d:?}"));
    }
}

#[test]
fn usize_and_isize_remain_rejected_as_types() {
    for name in ["usize", "isize"] {
        for source in [
            format!("extern \"C\" fn f(x: {name});"),
            format!("#[export] fn f(x: {name}) {{}}"),
            format!("fn f() {{ let _x: {name} = 0; }}"),
        ] {
            assert_eq!(
                compile(&source, TargetProfile::Hosted).unwrap_err(),
                [Diagnostic::new(
                    format!("undefined type name `{name}`"),
                    at(&source, name),
                )],
                "{source}"
            );
        }

        let literal_source = format!("fn f() {{ let _x = 0{name}; }}");
        assert_eq!(
            compile(&literal_source, TargetProfile::Hosted).unwrap_err(),
            [Diagnostic::new(
                format!("`{name}` is not a Cytlus type name"),
                at(&literal_source, &format!("0{name}")),
            )],
            "{literal_source}"
        );
    }
}

#[test]
fn c_int_casts_compile_for_runtime_checked_constants_and_non_constants() {
    let cases = [
        "#[export] fn f() -> c_char { return -1 as c_char; }",
        "#[export] fn f() -> c_int { return 70000 as c_int; }",
        "#[export] fn f() -> c_int { return (-2147483647 - 1) as c_int; }",
        "#[export] fn f(n: i32) -> c_uint { return n as c_uint; }",
        "const NEG: i32 = -1;\n#[export] fn f() -> c_uint { let NEG: i32 = 1; return NEG as c_uint; }",
        "#[export] fn f() -> c_uint { return (0 - 1) as c_uint; }",
    ];
    for profile in PROFILES {
        for source in cases {
            let c =
                compile(source, profile).unwrap_or_else(|d| panic!("{profile:?}\n{source}\n{d:?}"));
            assert!(c.contains("cytlus_cast_"), "{profile:?}\n{source}\n{c}");
            assert!(c.contains("cytlus_trap("), "{profile:?}\n{source}\n{c}");
        }
    }
}

#[test]
fn c_int_cast_helpers_emit_expected_range_checks() {
    let source = r#"
extern "C" fn get_long() -> c_long;
extern "C" fn get_ulong() -> c_ulong;
extern "C" fn get_int() -> c_int;
extern "C" fn get_char() -> c_char;

#[export]
fn f(a: i32, b: i64, c: u64) -> i32 {
    let _1: c_int = a as c_int;
    let _2: c_int = b as c_int;
    let _3: size_t = c as size_t;
    let _4: i32 = get_long() as i32;
    let _5: u8 = get_ulong() as u8;
    let _6: c_uint = get_int() as c_uint;
    let _7: c_char = a as c_char;
    let _8: i8 = get_char() as i8;
    let _9: u8 = get_char() as u8;
    return _4;
}
"#;
    let expected_helpers = [
        concat!(
            "static inline int cytlus_cast_i32_to_c_int(i32 cytlus_value) {\n",
            "    if ((intmax_t)cytlus_value < (intmax_t)(INT_MIN) || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t)(INT_MAX))) { cytlus_trap(); }\n",
            "    return (int)cytlus_value;\n",
            "}",
        ),
        concat!(
            "static inline int cytlus_cast_i64_to_c_int(i64 cytlus_value) {\n",
            "    if ((intmax_t)cytlus_value < (intmax_t)(INT_MIN) || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t)(INT_MAX))) { cytlus_trap(); }\n",
            "    return (int)cytlus_value;\n",
            "}",
        ),
        concat!(
            "static inline size_t cytlus_cast_u64_to_size_t(u64 cytlus_value) {\n",
            "    if ((uintmax_t)cytlus_value > (uintmax_t)(SIZE_MAX)) { cytlus_trap(); }\n",
            "    return (size_t)cytlus_value;\n",
            "}",
        ),
        concat!(
            "static inline i32 cytlus_cast_c_long_to_i32(long cytlus_value) {\n",
            "    if ((intmax_t)cytlus_value < (intmax_t)(INT32_MIN) || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t)(INT32_MAX))) { cytlus_trap(); }\n",
            "    return (i32)cytlus_value;\n",
            "}",
        ),
        concat!(
            "static inline u8 cytlus_cast_c_ulong_to_u8(unsigned long cytlus_value) {\n",
            "    if ((uintmax_t)cytlus_value > (uintmax_t)(UINT8_MAX)) { cytlus_trap(); }\n",
            "    return (u8)cytlus_value;\n",
            "}",
        ),
        concat!(
            "static inline unsigned int cytlus_cast_c_int_to_c_uint(int cytlus_value) {\n",
            "    if ((intmax_t)cytlus_value < (intmax_t)(0) || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t)(UINT_MAX))) { cytlus_trap(); }\n",
            "    return (unsigned int)cytlus_value;\n",
            "}",
        ),
        concat!(
            "static inline char cytlus_cast_i32_to_c_char(i32 cytlus_value) {\n",
            "    if ((intmax_t)cytlus_value < (intmax_t)(CHAR_MIN) || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t)(CHAR_MAX))) { cytlus_trap(); }\n",
            "    return (char)cytlus_value;\n",
            "}",
        ),
        concat!(
            "static inline i8 cytlus_cast_c_char_to_i8(char cytlus_value) {\n",
            "    if ((CHAR_MIN < 0) ? ((intmax_t)cytlus_value < (intmax_t)(INT8_MIN) || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t)(INT8_MAX))) : ((uintmax_t)cytlus_value > (uintmax_t)(INT8_MAX))) { cytlus_trap(); }\n",
            "    return (i8)cytlus_value;\n",
            "}",
        ),
        concat!(
            "static inline u8 cytlus_cast_c_char_to_u8(char cytlus_value) {\n",
            "    if ((CHAR_MIN < 0) ? ((intmax_t)cytlus_value < (intmax_t)(0) || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t)(UINT8_MAX))) : ((uintmax_t)cytlus_value > (uintmax_t)(UINT8_MAX))) { cytlus_trap(); }\n",
            "    return (u8)cytlus_value;\n",
            "}",
        ),
    ];

    for profile in PROFILES {
        let c = compile(source, profile).unwrap_or_else(|d| panic!("{profile:?}:\n{d:?}"));
        for expected in expected_helpers {
            assert!(
                c.contains(expected),
                "{profile:?}: missing helper:\n{expected}\n\ngenerated C:\n{c}"
            );
        }
        match profile {
            TargetProfile::Hosted => assert!(c.contains("abort();"), "{c}"),
            TargetProfile::Freestanding => assert!(c.contains("cytlus_trap_handler();"), "{c}"),
        }
    }
}

#[test]
fn all_twelve_c_int_types_compile_both_cast_directions() {
    for (ty, c_ty) in C_INT_TYPES {
        let source = format!(
            r#"
extern "C" fn read_val() -> {ty};

#[export]
fn roundtrip(n: i32) -> i32 {{
    let _to_c: {ty} = n as {ty};
    let back: i32 = read_val() as i32;
    return back;
}}
"#
        );
        for profile in PROFILES {
            let c =
                compile(&source, profile).unwrap_or_else(|d| panic!("{ty} ({profile:?}):\n{d:?}"));
            let to_c_sig =
                format!("static inline {c_ty} cytlus_cast_i32_to_{ty}(i32 cytlus_value)");
            let from_c_sig =
                format!("static inline i32 cytlus_cast_{ty}_to_i32({c_ty} cytlus_value)");
            assert!(
                c.contains(&to_c_sig),
                "{ty} ({profile:?}): missing {to_c_sig}\n{c}"
            );
            assert!(
                c.contains(&from_c_sig),
                "{ty} ({profile:?}): missing {from_c_sig}\n{c}"
            );
        }
    }
}

#[test]
fn same_c_int_cast_emits_no_helper_and_no_trap() {
    let source = r#"
#[export]
fn identity(x: c_int) -> c_int {
    return x as c_int;
}
"#;
    for profile in PROFILES {
        let c = compile(source, profile).unwrap_or_else(|d| panic!("{profile:?}:\n{d:?}"));
        assert!(
            !c.contains("cytlus_cast_"),
            "{profile:?}: unexpected cast helper:\n{c}"
        );
        assert!(
            !c.contains("cytlus_trap"),
            "{profile:?}: unexpected trap:\n{c}"
        );
        assert!(c.contains("return x;"), "{profile:?}:\n{c}");
    }
}

#[test]
fn c_int_operators_are_rejected_with_dedicated_diagnostic() {
    let cases = [
        ("a + b", "let _ = a + b;", "+"),
        ("a < b", "let _ = a < b;", "<"),
        ("a == b", "let _ = a == b;", "=="),
        ("a & b", "let _ = a & b;", "&"),
        ("-a", "let _ = -a;", "-"),
        ("~a", "let _ = ~a;", "~"),
        ("!a", "let _ = !a;", "!"),
        ("a += 1", "a += 1;", "+="),
        ("a += b", "a += b;", "+="),
        (
            "checked_add(a, b)",
            "let _ = checked_add(a, b);",
            "checked_add",
        ),
        ("checked_neg(a)", "let _ = checked_neg(a);", "checked_neg"),
        (
            "wrapping_add(a, b)",
            "let _ = wrapping_add(a, b);",
            "wrapping_add",
        ),
        (
            "wrapping_neg(a)",
            "let _ = wrapping_neg(a);",
            "wrapping_neg",
        ),
        (
            "saturating_add(a, b)",
            "let _ = saturating_add(a, b);",
            "saturating_add",
        ),
    ];

    for (label, stmt, op) in cases {
        let source = format!(
            r#"
extern "C" fn read_int() -> c_int;

#[export]
fn f() -> i32 {{
    let mut a: c_int = read_int();
    let b: c_int = read_int();
    {stmt}
    return 0;
}}
"#
        );
        let diagnostics = compile(&source, TargetProfile::Hosted)
            .expect_err(&format!("{label} should be rejected"));
        let expected = format!(
            "C integer type `c_int` does not support `{op}`; convert to a fixed-width integer with `as` first"
        );
        assert_eq!(
            diagnostics.len(),
            1,
            "{label}: expected 1 diagnostic, got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].message, expected, "{label}");
    }
}

#[test]
fn match_on_c_int_is_rejected_with_dedicated_diagnostic() {
    let source = r#"
extern "C" fn read_int() -> c_int;

#[export]
fn f() -> i32 {
    let a: c_int = read_int();
    return match (a) {
        0 => 1,
        _ => 2,
    };
}
"#;
    let diagnostics =
        compile(source, TargetProfile::Hosted).expect_err("match on c_int should be rejected");
    assert_eq!(
        diagnostics.len(),
        1,
        "expected 1 diagnostic, got {diagnostics:?}"
    );
    assert_eq!(
        diagnostics[0].message,
        "`match` cannot inspect C integer type `c_int`; convert to a fixed-width integer with `as` first"
    );
}

#[test]
fn mixing_c_int_with_fixed_width_or_other_c_int_uses_existing_type_mismatch() {
    let cases = [
        (
            "let i32 = c_int",
            "let _x: i32 = a;",
            "expected `i32`, found `c_int`",
        ),
        (
            "let c_long = c_int",
            "let _x: c_long = a;",
            "expected `c_long`, found `c_int`",
        ),
        (
            "assign i32 = c_int",
            "let mut x: i32 = 0; x = a;",
            "expected `i32`, found `c_int`",
        ),
        (
            "assign c_long = c_int",
            "let mut y: c_long = read_long(); y = a;",
            "expected `c_long`, found `c_int`",
        ),
    ];

    for (label, stmt, expected) in cases {
        let source = format!(
            r#"
extern "C" fn read_int() -> c_int;
extern "C" fn read_long() -> c_long;

#[export]
fn f() -> i32 {{
    let a: c_int = read_int();
    {stmt}
    return 0;
}}
"#
        );
        let diagnostics = compile(&source, TargetProfile::Hosted)
            .expect_err(&format!("{label} should be rejected"));
        assert_eq!(
            diagnostics.len(),
            1,
            "{label}: expected 1 diagnostic, got {diagnostics:?}"
        );
        assert_eq!(diagnostics[0].message, expected, "{label}");
    }
}

#[test]
fn same_c_int_type_assignment_and_copy_are_accepted() {
    let source = r#"
extern "C" fn read_int() -> c_int;

#[export]
fn f() -> c_int {
    let a: c_int = read_int();
    let mut b: c_int = a;
    b = a;
    let c: c_int = b;
    return c;
}
"#;
    for profile in PROFILES {
        compile(source, profile).unwrap_or_else(|d| panic!("{profile:?}:\n{d:?}"));
    }
}

fn assert_c_int_position_at(source: &str, ty: &str, needle: &str) {
    let start = source.rfind(needle).unwrap();
    let span = Span::new(start, start + needle.len());
    let expected = [Diagnostic::new(
        format!(
            "C integer type `{ty}` can only be used at the C boundary and in local variables; convert with `as`"
        ),
        span,
    )];
    assert_eq!(
        compile(source, TargetProfile::Hosted).unwrap_err(),
        expected,
        "{source}"
    );
}

#[test]
fn inferred_tuple_and_array_literals_reject_c_int_elements() {
    let tuple_source = r#"
extern "C" fn f() -> c_int;
fn main() {
    let t = (f(), 1);
}
"#;
    assert_c_int_position_at(tuple_source, "c_int", "f()");

    let nested_tuple_source = r#"
extern "C" fn f() -> c_int;
fn main() {
    let t = ((f(), 1), 2);
}
"#;
    assert_c_int_position_at(nested_tuple_source, "c_int", "f()");

    let array_source = r#"
extern "C" fn f() -> c_int;
fn main() {
    let a = [f()];
}
"#;
    assert_c_int_position_at(array_source, "c_int", "f()");
}

#[test]
fn generic_calls_option_result_and_trait_calls_reject_c_int() {
    let option_source = r#"
import std;
extern "C" fn f() -> c_int;
fn main() {
    let o = std.Option::<c_int>::Some(f());
}
"#;
    assert_c_int_position_at(option_source, "c_int", "c_int");

    let result_source = r#"
import std;
extern "C" fn f() -> c_int;
fn main() {
    let r = std.Result::<c_int, i32>::Ok(f());
}
"#;
    assert_c_int_position_at(result_source, "c_int", "c_int");

    let generic_fn_source = r#"
extern "C" fn f() -> c_int;
fn id<T>(x: T) -> T { return x; }
fn main() {
    let x = id::<c_int>(f());
}
"#;
    assert_c_int_position_at(generic_fn_source, "c_int", "c_int");

    let trait_call_source = r#"
extern "C" fn f() -> c_int;
trait Show { fn show(self: Self) -> i32; }
fn main() {
    let x = Show::<c_int>::show(f());
}
"#;
    assert_c_int_position_at(trait_call_source, "c_int", "c_int");
}

#[test]
fn closure_capture_rejects_c_int_local() {
    let source = r#"
extern "C" fn f() -> c_int;
fn main() {
    let val = f();
    let c = fn() -> i32 { return val as i32; };
}
"#;
    assert_c_int_position_at(source, "c_int", "val");

    let repeated_use = r#"
extern "C" fn f() -> c_int;
extern "C" fn sink(x: c_int);
fn main() {
    let val = f();
    let c = fn() -> i32 { sink(val); return val as i32; };
}
"#;
    let first_use_start = repeated_use.find("sink(val)").unwrap() + "sink(".len();
    let expected = [Diagnostic::new(
        "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
        Span::new(first_use_start, first_use_start + "val".len()),
    )];
    assert_eq!(
        compile(repeated_use, TargetProfile::Hosted).unwrap_err(),
        expected,
        "{repeated_use}"
    );
}

#[test]
fn c_int_through_if_result_and_in_defer_are_accepted() {
    let source = r#"
extern "C" fn f() -> c_int;
extern "C" fn consume(x: c_int);

fn use_it(cond: bool) {
    let x: c_int = if cond { f() } else { f() };
    let y = if cond { x } else { f() };
    defer consume(x);
    defer {
        consume(y);
    }
}

fn main() {
    use_it(true);
}
"#;
    for profile in PROFILES {
        compile(source, profile).unwrap_or_else(|d| panic!("{profile:?}:\n{d:?}"));
    }
}

#[test]
fn c_int_reference_overlap_emits_existing_diagnostic() {
    for ty in ["c_int", "size_t"] {
        let source = format!(
            r#"
extern "C" fn get() -> {ty};
extern "C" fn both(a: &{ty}, b: &mut {ty});

fn main() {{
    let mut x: {ty} = get();
    both(&x, &mut x);
}}
"#
        );
        let expected = [Diagnostic::new(
            "overlapping reference arguments are not allowed when either is mutable",
            at(&source, "&mut x"),
        )];
        for profile in PROFILES {
            assert_eq!(
                compile(&source, profile).unwrap_err(),
                expected,
                "{ty} ({profile:?}):\n{source}"
            );
        }
    }
}

#[test]
fn c_int_mutable_reference_to_immutable_local_emits_existing_diagnostic() {
    for ty in ["c_int", "size_t"] {
        let source = format!(
            r#"
extern "C" fn get() -> {ty};
extern "C" fn out(p: &mut {ty});

fn main() {{
    let x: {ty} = get();
    out(&mut x);
}}
"#
        );
        let start = source.find("out(&mut x)").unwrap() + "out(&mut ".len();
        let expected = [Diagnostic::new(
            "cannot create mutable reference to immutable place `x`",
            Span::new(start, start + "x".len()),
        )];
        for profile in PROFILES {
            assert_eq!(
                compile(&source, profile).unwrap_err(),
                expected,
                "{ty} ({profile:?}):\n{source}"
            );
        }
    }
}

#[test]
fn c_int_headers_and_size_max_check_are_emitted_only_when_c_int_is_used() {
    let without_c_int = r#"
fn main() {
    let x: i32 = 1;
}
"#;
    for profile in PROFILES {
        let c = compile(without_c_int, profile).unwrap();
        assert!(!c.contains("#include <stddef.h>"), "{profile:?}:\n{c}");
        assert!(!c.contains("#include <limits.h>"), "{profile:?}:\n{c}");
        assert!(!c.contains("cytlus_size_fits_uintmax"), "{profile:?}:\n{c}");
    }

    let with_c_int_cases = [
        r#"
extern "C" fn take(x: c_int) -> c_int;
fn main() {}
"#,
        r#"
fn f(x: i32) -> i32 {
    let n: size_t = x as size_t;
    return n as i32;
}
fn main() -> i32 {
    return f(1);
}
"#,
        r#"
fn f(x: i32) -> i32 {
    return (x as c_int) as i32;
}
fn main() { f(1); }
"#,
    ];

    for source in with_c_int_cases {
        for profile in PROFILES {
            let c = compile(source, profile).unwrap_or_else(|d| panic!("{profile:?}:\n{d:?}"));
            let prelude_last = match profile {
                TargetProfile::Hosted => "#include <stdlib.h>",
                TargetProfile::Freestanding => "#include <stdbool.h>",
            };
            let prelude_pos = c.find(prelude_last).unwrap();
            let stddef_pos = c
                .find("#include <stddef.h>")
                .unwrap_or_else(|| panic!("missing <stddef.h> ({profile:?}):\n{c}"));
            let limits_pos = c
                .find("#include <limits.h>")
                .unwrap_or_else(|| panic!("missing <limits.h> ({profile:?}):\n{c}"));
            assert!(prelude_pos < stddef_pos, "{profile:?}:\n{c}");
            assert!(prelude_pos < limits_pos, "{profile:?}:\n{c}");
            assert_eq!(
                c.matches("#include <stddef.h>").count(),
                1,
                "{profile:?}:\n{c}"
            );
            assert_eq!(
                c.matches("#include <limits.h>").count(),
                1,
                "{profile:?}:\n{c}"
            );
            assert!(
                c.contains(
                    "typedef char cytlus_size_fits_uintmax[(SIZE_MAX <= UINTMAX_MAX) ? 1 : -1];"
                ),
                "missing SIZE_MAX check ({profile:?}):\n{c}"
            );
        }
    }
}

#[test]
fn c_int_freestanding_enforces_stddef_and_limits_fixed_name_protection() {
    let offsetof_source = r#"
extern "C" fn offsetof() -> c_int;
fn main() {}
"#;
    for profile in PROFILES {
        assert_eq!(
            compile(offsetof_source, profile).unwrap_err(),
            vec![Diagnostic::new(
                "fixed C name `offsetof` conflicts with a <stddef.h> name",
                at(offsetof_source, "offsetof"),
            )],
            "{profile:?}"
        );
    }

    let export_stddef_source = r#"
#[export]
fn unreachable(x: c_int) -> c_int {
    return x;
}
"#;
    for profile in PROFILES {
        assert_eq!(
            compile(export_stddef_source, profile).unwrap_err(),
            vec![Diagnostic::new(
                "fixed C name `unreachable` conflicts with a <stddef.h> name",
                at(export_stddef_source, "unreachable"),
            )],
            "{profile:?}"
        );
    }

    let long_max_source = r#"
extern "C" fn LONG_MAX() -> c_int;
fn main() {}
"#;
    assert_eq!(
        compile(long_max_source, TargetProfile::Freestanding).unwrap_err(),
        vec![Diagnostic::new(
            "fixed C name `LONG_MAX` conflicts with a <limits.h> macro that hosted C headers may define",
            at(long_max_source, "LONG_MAX"),
        )]
    );

    let long_width_source = r#"
extern "C" fn LONG_WIDTH() -> c_int;
fn main() {}
"#;
    let c = compile(long_width_source, TargetProfile::Freestanding)
        .unwrap_or_else(|d| panic!("unexpected diagnostics: {d:?}"));
    let limits_pos = c
        .find("#include <limits.h>")
        .unwrap_or_else(|| panic!("missing <limits.h>:\n{c}"));
    let guard_pos = c
        .find("#if defined(LONG_WIDTH)")
        .unwrap_or_else(|| panic!("missing LONG_WIDTH guard:\n{c}"));
    assert!(limits_pos < guard_pos, "{c}");
    assert!(
        c.contains("#error \"fixed C name `LONG_WIDTH` conflicts with <limits.h>"),
        "{c}"
    );
    assert!(c.contains("#endif"), "{c}");
}

#[test]
fn without_c_int_limits_macro_is_accepted_in_freestanding_and_rejected_in_hosted() {
    let source = r#"
extern "C" fn LONG_MAX() -> i32;
fn main() {}
"#;
    let c = compile(source, TargetProfile::Freestanding)
        .unwrap_or_else(|d| panic!("freestanding should accept LONG_MAX without C ints: {d:?}"));
    assert!(!c.contains("#include <limits.h>"), "{c}");
    assert!(!c.contains("#include <stddef.h>"), "{c}");

    assert_eq!(
        compile(source, TargetProfile::Hosted).unwrap_err(),
        vec![Diagnostic::new(
            "fixed C name `LONG_MAX` conflicts with a <limits.h> macro that hosted C headers may define",
            at(source, "LONG_MAX"),
        )]
    );

    let offsetof_without_c_int = r#"
extern "C" fn offsetof() -> i32;
fn main() {}
"#;
    for profile in PROFILES {
        let c = compile(offsetof_without_c_int, profile).unwrap_or_else(|d| {
            panic!("without C ints, offsetof should be accepted ({profile:?}): {d:?}")
        });
        assert!(!c.contains("#include <stddef.h>"), "{profile:?}:\n{c}");
    }
}

#[test]
fn extern_c_function_with_c_int_and_references_emits_expected_c_declaration() {
    let source = r#"
extern "C" fn f(a: c_int, b: &c_long, c: &mut size_t) -> c_int;
fn main() {}
"#;
    for profile in PROFILES {
        let c = compile(source, profile).unwrap();
        assert!(
            c.contains("extern int f(int a, const long *b, size_t *c);"),
            "{profile:?}:\n{c}"
        );
    }
}

#[test]
fn generated_c_with_size_t_local_and_cast_helper_compiles_with_gcc_and_clang() {
    let source = r#"
extern "C" fn sink(n: size_t) -> size_t;

#[export]
fn convert(x: i32) -> i32 {
    let n: size_t = x as size_t;
    let back: size_t = sink(n);
    return back as i32;
}
"#;
    for profile in PROFILES {
        let c = compile(source, profile).unwrap();
        let profile_dir = match profile {
            TargetProfile::Hosted => "hosted",
            TargetProfile::Freestanding => "freestanding",
        };
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("c_scalar_types_compile")
            .join(profile_dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("generated.c"), &c).unwrap();
        for compiler in ["gcc", "clang"] {
            let mut cc = std::process::Command::new(compiler);
            cc.current_dir(&dir).args([
                "-std=c11",
                "-pedantic-errors",
                "-Werror=implicit-function-declaration",
                "-Werror=unused-function",
                "-Wall",
                "-Wextra",
                "-Werror",
            ]);
            if profile == TargetProfile::Freestanding {
                cc.args(["-ffreestanding", "-fno-builtin"]);
            }
            let output = cc
                .args(["-c", "generated.c", "-o", &format!("{compiler}.o")])
                .output()
                .unwrap_or_else(|err| panic!("failed to spawn {compiler}: {err}"));
            assert!(
                output.status.success(),
                "{compiler} ({profile:?}) failed:\nstdout: {}\nstderr: {}\n--- C ---\n{c}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
        }
    }
}

#[test]
fn stddef_type_name_in_extern_parameter_is_renamed_while_type_spelling_is_preserved() {
    let source = r#"
extern "C" fn take(size_t: i32, n: size_t);

#[export]
fn call_take(x: i32, n: size_t) {
    take(x, n);
}
"#;
    for profile in PROFILES {
        let c = compile(source, profile).unwrap();
        assert!(
            c.contains("extern void take(i32 cytlus_size_t, size_t n);"),
            "{profile:?}:\n{c}"
        );
    }
}

#[test]
fn stddef_type_name_local_variable_is_renamed_regardless_of_c_int_use() {
    let without_c_int = r#"
fn use_local() -> i32 {
    let size_t: i32 = 7;
    return size_t;
}

fn main() -> i32 {
    return use_local();
}
"#;
    for profile in PROFILES {
        let c = compile(without_c_int, profile).unwrap();
        assert!(
            c.contains("const i32 cytlus_size_t = 7;"),
            "{profile:?}:\n{c}"
        );
        assert!(c.contains("return cytlus_size_t;"), "{profile:?}:\n{c}");
    }

    let with_c_int = r#"
#[export]
fn copy_size(x: i32) -> size_t {
    let size_t: size_t = x as size_t;
    return size_t;
}
"#;
    for profile in PROFILES {
        let c = compile(with_c_int, profile).unwrap();
        assert!(
            c.contains("const size_t cytlus_size_t = cytlus_cast_i32_to_size_t(x);"),
            "{profile:?}:\n{c}"
        );
        assert!(c.contains("return cytlus_size_t;"), "{profile:?}:\n{c}");
    }
}

#[test]
fn stddef_names_at_file_scope_are_renamed_for_non_fixed_declarations() {
    let source = r#"
struct ptrdiff_t {
    size_t: i32,
}

fn offsetof(p: ptrdiff_t) -> i32 {
    let unreachable: i32 = p.size_t;
    return unreachable;
}

fn unreachable() -> i32 {
    return offsetof(ptrdiff_t { size_t: 1 });
}

fn main() -> i32 {
    return unreachable();
}
"#;
    for profile in PROFILES {
        let c = compile(source, profile).unwrap();
        assert!(c.contains("} cytlus_ptrdiff_t;"), "{profile:?}:\n{c}");
        assert!(c.contains("i32 size_t;"), "{profile:?}:\n{c}");
        assert!(
            c.contains("i32 cytlus_offsetof(cytlus_ptrdiff_t p)"),
            "{profile:?}:\n{c}"
        );
        assert!(
            c.contains("const i32 unreachable = p.size_t;"),
            "{profile:?}:\n{c}"
        );
        assert!(
            c.contains("i32 cytlus_unreachable(void)"),
            "{profile:?}:\n{c}"
        );
    }
}

#[test]
fn c_int_enforces_stddef_and_limits_protection_for_repr_c_structs() {
    let ptrdiff_source = r#"
#[repr(C)]
struct ptrdiff_t {
    x: i32,
}

extern "C" fn take(x: c_int) -> c_int;
fn main() {}
"#;
    for profile in PROFILES {
        assert_eq!(
            compile(ptrdiff_source, profile).unwrap_err(),
            vec![Diagnostic::new(
                "fixed C name `ptrdiff_t` conflicts with a <stddef.h> name",
                at(ptrdiff_source, "ptrdiff_t"),
            )],
            "{profile:?}"
        );
    }

    // 既存のC名安全性規則がすでに拒否する名前（size_t・NULL・<limits.h>マクロ）は
    // 1宣言につき1件のまま保ち、二重報告しない。
    let size_t_source = r#"
#[repr(C)]
struct size_t {
    x: i32,
}

extern "C" fn take(x: c_int) -> c_int;
fn main() {}
"#;
    for profile in PROFILES {
        let diagnostics = compile(size_t_source, profile).unwrap_err();
        assert_eq!(diagnostics.len(), 1, "{profile:?}: {diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(size_t_source, "size_t"));
    }

    for name in ["LONG_MAX", "LONG_WIDTH"] {
        let source = format!(
            "#[repr(C)]\nstruct {name} {{\n    x: i32,\n}}\n\nextern \"C\" fn take(x: c_int) -> c_int;\nfn main() {{}}\n"
        );
        for profile in PROFILES {
            assert_eq!(
                compile(&source, profile).unwrap_err(),
                vec![Diagnostic::new(
                    format!(
                        "`#[repr(C)]` struct name `{name}` is a macro name from a C standard header"
                    ),
                    at(&source, name),
                )],
                "{name} ({profile:?})"
            );
        }
    }
}

#[test]
fn without_c_int_repr_c_struct_stddef_and_limits_behavior_is_unchanged() {
    let ptrdiff_source = r#"
#[repr(C)]
struct ptrdiff_t {
    x: i32,
}

fn main() {}
"#;
    for profile in PROFILES {
        let c = compile(ptrdiff_source, profile).unwrap_or_else(|d| {
            panic!(
                "without C ints, #[repr(C)] struct ptrdiff_t should compile ({profile:?}): {d:?}"
            )
        });
        assert!(!c.contains("#include <stddef.h>"), "{profile:?}:\n{c}");
        assert!(c.contains("} ptrdiff_t;"), "{profile:?}:\n{c}");
    }

    for name in ["LONG_MAX", "LONG_WIDTH"] {
        let source = format!("#[repr(C)]\nstruct {name} {{\n    x: i32,\n}}\n\nfn main() {{}}\n");
        for profile in PROFILES {
            assert_eq!(
                compile(&source, profile).unwrap_err(),
                vec![Diagnostic::new(
                    format!(
                        "`#[repr(C)]` struct name `{name}` is a macro name from a C standard header"
                    ),
                    at(&source, name),
                )],
                "{name} ({profile:?})"
            );
        }
    }
}
