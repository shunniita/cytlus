use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

fn at(source: &str, needle: &str) -> Span {
    let start = source.find(needle).unwrap();
    Span::new(start, start + needle.len())
}

fn rejects(source: &str) -> Vec<Diagnostic> {
    compile(CompileInput {
        source_name: "bounds.cyt",
        source,
    })
    .expect_err("invalid indices must not produce C")
    .diagnostics
}

fn assert_bound(diagnostic: &Diagnostic, span: Span) {
    assert_eq!(diagnostic.span, span);
    assert!(diagnostic.message.contains("array index"), "{diagnostic:?}");
    assert!(
        diagnostic.message.contains("out of range"),
        "{diagnostic:?}"
    );
    assert!(diagnostic.message.contains("length 3"), "{diagnostic:?}");
}

#[test]
fn parenthesized_and_negative_constants_are_rejected_at_the_index() {
    for (index, position) in [("(5)", "5"), ("-(1)", "-(1")] {
        let source = format!("fn f(a: [i32; 3]) -> i32 {{ return a[{index}]; }}");
        let diagnostics = rejects(&source);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_bound(&diagnostics[0], at(&source, position));
    }
}

#[test]
fn in_range_constants_and_binary_expressions_are_accepted() {
    for index in ["0", "2", "1 + 2"] {
        let source = format!("fn f(a: [i32; 3]) -> i32 {{ return a[{index}]; }}");
        compile(CompileInput {
            source_name: "bounds.cyt",
            source: &source,
        })
        .unwrap();
    }
}

#[test]
fn existing_index_errors_do_not_gain_a_bounds_diagnostic() {
    for (length, index, message, position) in [
        (3, "1 / 0", "division by zero", "0"),
        (300, "256u8", "`256` does not fit in `u8`", "256u8"),
        (3, "true", "an array index does not accept `bool`", "true"),
    ] {
        let source = format!("fn f(a: [i32; {length}]) -> i32 {{ return a[{index}]; }}");
        let diagnostics = rejects(&source);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(&source, position));
        assert!(!diagnostics[0].message.contains("length"));
    }
}

#[test]
fn assignment_target_constant_is_rejected() {
    let source = "fn f() { let mut a: [i32; 3] = [0, 1, 2]; a[3] = 0; }";
    let diagnostics = rejects(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let start = source.find("a[3]").unwrap() + 2;
    assert_bound(&diagnostics[0], Span::new(start, start + 1));
}

#[test]
fn unreachable_non_root_function_is_still_checked() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import unused; fn main() -> i32 { return 0; }");
    let source = "fn hidden(a: [i32; 3]) -> i32 { return a[5]; }";
    sources.add_file("unused.cyt", source);
    let failure = compile_program("root.cyt", &sources, TargetProfile::Hosted)
        .expect_err("unreachable invalid code must not produce C");
    assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
    let diagnostic = &failure.diagnostics[0];
    let (file, local) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "unused.cyt");
    assert_eq!(local, at(source, "5"));
    assert_bound(diagnostic, diagnostic.span);
}

#[test]
fn earlier_unrelated_error_does_not_suppress_either_bounds_error() {
    let source = "fn f(a: [i32; 3]) { let x: bool = 1; a[5]; a[-1]; }";
    let diagnostics = rejects(source);
    assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
    assert_bound(&diagnostics[1], at(source, "5"));
    assert_bound(&diagnostics[2], at(source, "-1"));
}

#[test]
fn runtime_index_output_still_matches_existing_snapshots() {
    for (source, expected) in [
        (
            include_str!("e2e/cases/12_loop_array.cyt"),
            include_str!("snapshot/expected/12_loop_array.c"),
        ),
        (
            include_str!("e2e/cases/eo_read_order.cyt"),
            include_str!("snapshot/expected/eo_read_order.c"),
        ),
    ] {
        let generated = compile(CompileInput {
            source_name: "bounds.cyt",
            source,
        })
        .unwrap();
        assert_eq!(generated.as_bytes(), expected.as_bytes());
    }
}

fn generate(source: &str) -> String {
    compile(CompileInput {
        source_name: "bounds.cyt",
        source,
    })
    .unwrap()
}

#[test]
fn runtime_read_checks_each_stage_once_before_the_next_index() {
    let c = generate(
        "fn f() -> i32 { return 0; } fn g() -> i32 { return 0; } fn read(m: [[i32; 2]; 3]) -> i32 { return m[f()][g()]; } fn main() -> i32 { let m: [[i32; 2]; 3] = [[0, 0], [0, 0], [0, 0]]; read(m); return 0; }",
    );
    let body = c.split("i32 read(").last().unwrap();
    assert!(body.contains("cytlus_temp0 = cytlus_index_i64(f(), 3u), m.cytlus_items[cytlus_temp0].cytlus_items[cytlus_index_i64(g(), 2u)]"), "{c}");
    assert_eq!(body.matches("f()").count(), 1);
    assert_eq!(body.matches("g()").count(), 1);
    assert_eq!(body.matches("cytlus_index_i64(").count(), 2);
}

#[test]
fn identifier_assignment_checks_place_before_scalar_or_array_rhs() {
    for (ty, initial, rhs) in [
        ("[i32; 1]", "[0]", "rhs()"),
        ("[[i32; 1]; 1]", "[[0]]", "[rhs()]"),
    ] {
        let c = generate(&format!(
            "fn rhs() -> i32 {{ return 1; }} #[export] fn write(i: i32) {{ let mut a: {ty} = {initial}; a[i] = {rhs}; }}"
        ));
        let body = c.split("void write(").last().unwrap();
        let check = body
            .find("= &a.cytlus_items[cytlus_index_i64(i, 1u)]")
            .expect(&c);
        let rhs = body.find("rhs()").unwrap();
        assert!(check < rhs, "{c}");
        if ty == "[i32; 1]" {
            assert!(body.contains("(*cytlus_temp0) = rhs();"), "{c}");
        } else {
            assert!(
                body.contains("cytlus_items[0] = rhs(), (*cytlus_temp0) = cytlus_temp1;"),
                "{c}"
            );
        }
        assert_eq!(body.matches("cytlus_index_i64(").count(), 1);
        assert_eq!(body.matches("rhs()").count(), 1);
    }
}

#[test]
fn aggregate_root_is_completed_before_the_runtime_check() {
    let c = generate(
        "struct Box { items: [i32; 1] } fn mark() -> i32 { return 1; } #[export] fn read(i: i32) -> i32 { return Box { items: [mark()] }.items[i]; }",
    );
    let body = c.split("i32 read(").last().unwrap();
    assert!(body.contains("cytlus_temp0.items.cytlus_items[0] = mark(), cytlus_temp0.items.cytlus_items[cytlus_index_i64(i, 1u)]"), "{c}");
    assert_eq!(body.matches("mark()").count(), 1);
}

#[test]
fn runtime_prefix_stays_inside_short_circuit_right_operand() {
    let c = generate(
        "fn f() -> i32 { return 0; } fn g() -> i32 { return 0; } fn read(go: bool, m: [[bool; 1]; 1]) -> bool { return go && m[f()][g()]; } fn main() -> i32 { let m: [[bool; 1]; 1] = [[true]]; read(true, m); return 0; }",
    );
    let body = c.split("bool read(").last().unwrap();
    assert!(body.contains("return go && (cytlus_temp0 = cytlus_index_i64(f(), 1u), m.cytlus_items[cytlus_temp0].cytlus_items[cytlus_index_i64(g(), 1u)]);"), "{c}");
}

#[test]
fn runtime_helper_calls_do_not_cast_through_shadowed_c_typedefs() {
    let c = generate(
        "fn read_signed(a: [i32; 2], int64_t: i32) -> i32 { let uint64_t: u32 = 0; a[uint64_t]; return a[int64_t]; } fn read_unsigned(a: [i32; 2], uint64_t: u32) -> i32 { let int64_t: i32 = 0; a[int64_t]; return a[uint64_t]; } fn main() -> i32 { let a: [i32; 2] = [0, 0]; read_signed(a, 0); read_unsigned(a, 0u32); return 0; }",
    );
    for (helper, index) in [("i64", "int64_t"), ("u64", "uint64_t")] {
        assert_eq!(
            c.matches(&format!(
                ".cytlus_items[cytlus_index_{helper}({index}, 2u)]"
            ))
            .count(),
            2,
            "{c}"
        );
    }
}

#[test]
fn helpers_and_trap_follow_kept_runtime_signs() {
    for (root, signed, unsigned) in [
        ("return 0;", false, false),
        ("return used.read_signed(0);", true, false),
        ("return used.read_unsigned(0u32);", false, true),
    ] {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            format!("import used; fn main() -> i32 {{ {root} }}"),
        );
        sources.add_file("used.cyt", "pub fn read_signed(i: i32) -> i32 { let a: [i32; 1] = [0]; return a[i]; } pub fn read_unsigned(i: u32) -> i32 { let a: [i32; 1] = [0]; return a[i]; }");
        let c = compile_program("root.cyt", &sources, TargetProfile::Hosted).unwrap();
        assert_eq!(
            c.contains("static uint64_t cytlus_index_i64("),
            signed,
            "{c}"
        );
        assert_eq!(
            c.contains("static uint64_t cytlus_index_u64("),
            unsigned,
            "{c}"
        );
        assert_eq!(
            c.contains("static void cytlus_trap("),
            signed || unsigned,
            "{c}"
        );
        if signed || unsigned {
            assert!(
                c.find("static void cytlus_trap(").unwrap()
                    < c.find("static uint64_t cytlus_index_").unwrap()
            );
        }
    }
}

#[test]
fn constant_indices_keep_direct_reads_and_writes_without_helpers() {
    let c = generate(
        "fn read(a: [i32; 2]) -> i32 { return a[1]; } #[export] fn write() { let mut a: [i32; 2] = [0, 1]; a[0] = 1; } fn main() -> i32 { let a: [i32; 2] = [0, 1]; read(a); return 0; }",
    );
    assert!(c.contains("return a.cytlus_items[1];"), "{c}");
    assert!(c.contains("a.cytlus_items[0] = 1;"), "{c}");
    assert!(!c.contains("cytlus_index_"), "{c}");
    assert!(!c.contains("cytlus_trap"), "{c}");
}
