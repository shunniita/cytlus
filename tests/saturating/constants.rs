use super::{emit, execute_c};
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};
use std::fmt::Write;

#[test]
fn constants_and_runtime_const_functions_match_independent_integer_boundaries() {
    let mut declarations = String::new();
    let mut main = String::from("fn main() -> i32 {\n");
    let mut cases = 0;
    for bits in [8, 16, 32, 64] {
        for signed in [true, false] {
            let ty = format!("{}{bits}", if signed { 'i' } else { 'u' });
            let min = if signed { -(1i128 << (bits - 1)) } else { 0 };
            let max = (1i128 << (bits - u32::from(signed))) - 1;
            let operands = if signed {
                vec![min, min + 1, -2, -1, 0, 1, 2, max - 1, max]
            } else {
                vec![0, 1, 2, max / 2, max / 2 + 1, max - 2, max - 1, max]
            };
            for op in ["add", "sub"] {
                writeln!(declarations, "const fn {op}_{ty}(a: {ty}, b: {ty}) -> {ty} {{ return saturating_{op}(a, b); }}").unwrap();
                for &left in &operands {
                    for &right in &operands {
                        let expected = if op == "add" {
                            left + right
                        } else {
                            left - right
                        }
                        .clamp(min, max);
                        writeln!(
                            declarations,
                            "const CASE_{cases}: {ty} = saturating_{op}({left}{ty}, {right}{ty});"
                        )
                        .unwrap();
                        writeln!(
                            main,
                            "    if CASE_{cases} != {expected}{ty} {{ return 1; }}"
                        )
                        .unwrap();
                        writeln!(main, "    if {op}_{ty}({left}{ty}, {right}{ty}) != {expected}{ty} {{ return 2; }}").unwrap();
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 1160);
    main.push_str("    return 0;\n}\n");
    declarations.push_str(&main);
    execute_c(&emit(&declarations), "constants-boundaries", 0);
}

#[test]
fn pending_types_zero_constants_and_positive_array_lengths_share_the_const_rules() {
    let source = "const N: u64 = saturating_add(1, 2) + 3u64; const ZERO: u8 = saturating_sub(1, 2); const fn pending() -> u64 { return saturating_add(saturating_sub(4, 2), 1) + 3u64; } const M: u64 = pending(); fn third(values: [i32; saturating_add(1, 2)]) -> i32 { return values[2]; } fn main() -> i32 { if N != 6u64 || M != 6u64 || pending() != 6u64 || ZERO != 0u8 { return 1; } return third([1, 2, 0]); }";
    execute_c(&emit(source), "constants-pending", 0);
    let c = emit(
        "const VALUE: u8 = saturating_add(250u8, 10); fn main() -> i32 { if VALUE == 255u8 { return 0; } return 1; }",
    );
    assert!(!c.contains("cytlus_saturating"), "{c}");
    let mut modules = cytlus::modules::InMemoryModuleSource::new();
    modules.add_file("main.cyt", "import limits; const VALUE: u8 = limits.clamp(250u8); fn main() -> i32 { if VALUE == 255u8 { return 0; } return 1; }");
    modules.add_file(
        "limits.cyt",
        "pub const fn clamp(value: u8) -> u8 { return saturating_add(value, 10); }",
    );
    let c = compile_program("main.cyt", &modules, TargetProfile::Hosted).unwrap();
    assert!(!c.contains("cytlus_saturating"), "{c}");
    execute_c(&c, "constants-imported", 0);
}

#[test]
fn both_operands_keep_dependencies_cycles_and_original_failure_spans() {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        for source in [
            "const A: i32 = saturating_add(A, 1);",
            "const A: i32 = saturating_sub(1, A);",
            "const A: i32 = saturating_add(f(), 1); const fn f() -> i32 { return A; }",
            "const A: i32 = saturating_sub(1, f()); const fn f() -> i32 { return A; }",
            "const fn f() -> i32 { return if true { 0 } else { saturating_add(1, f()) }; }",
        ] {
            let failure = compile_with_profile(
                CompileInput {
                    source_name: "cycle.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            assert!(
                failure
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains("cyclic constant dependency")),
                "{source}: {:?}",
                failure.diagnostics
            );
        }
        for (expression, fragment, message) in [
            (
                "saturating_add(127i8 + 1i8, 0i8)",
                "127i8 + 1i8",
                "constant evaluation overflow",
            ),
            (
                "saturating_sub(0i8, 127i8 + 1i8)",
                "127i8 + 1i8",
                "constant evaluation overflow",
            ),
            (
                "saturating_add(127i8, divide(0))",
                "1i8 / n",
                "constant evaluation division by zero",
            ),
            (
                "saturating_sub(-128i8, divide(0))",
                "1i8 / n",
                "constant evaluation division by zero",
            ),
            (
                "saturating_add(divide(0), overflow(1))",
                "1i8 / n",
                "constant evaluation division by zero",
            ),
            (
                "saturating_sub(overflow(1), divide(0))",
                "127i8 + n",
                "constant evaluation overflow",
            ),
        ] {
            let source = format!(
                "const fn divide(n: i8) -> i8 {{ return 1i8 / n; }} const fn overflow(n: i8) -> i8 {{ return 127i8 + n; }} const VALUE: i8 = {expression};"
            );
            let failure = compile_with_profile(
                CompileInput {
                    source_name: "failure.cyt",
                    source: &source,
                },
                profile,
            )
            .unwrap_err();
            assert_eq!(
                failure.diagnostics.len(),
                1,
                "{source}: {:?}",
                failure.diagnostics
            );
            assert_eq!(failure.diagnostics[0].message, message);
            let start = source.find(fragment).unwrap();
            assert_eq!(
                failure.diagnostics[0].span,
                cytlus::diagnostic::Span::new(start, start + fragment.len())
            );
        }
    }
    let source = "const fn add(a: i32, b: i32) -> i32 { return saturating_add(a, b); } const fn divide(n: i32) -> i32 { return 1 / n; } const LEFT: i32 = 2; const RIGHT: i32 = 3; const SUM: i32 = add(LEFT, RIGHT); const SKIP: i32 = if true { 7 } else { saturating_add(1, divide(0)) }; const BOOL: bool = true || saturating_add(1, divide(0)) == 0; fn main() -> i32 { if SUM == 5 && SKIP == 7 && BOOL { return 0; } return 1; }";
    execute_c(&emit(source), "constants-dependencies", 0);
}

#[test]
fn rejected_and_shadowed_builtin_declarations_do_not_duplicate_diagnostics() {
    for source in [
        "const fn saturating_add() -> i32 { return 1; } const N: i32 = saturating_add(1, 2);",
        "const saturating_sub: i32 = 1; const N: i32 = saturating_sub(1, 2);",
        "const fn saturating_add() -> i32 { return 1; } struct S { data: [u8; saturating_add(1, 2)] }",
        "const saturating_sub: i32 = 1; struct S { data: [u8; saturating_sub(1, 2)] }",
    ] {
        let failure = compile_with_profile(
            CompileInput {
                source_name: "reserved.cyt",
                source,
            },
            TargetProfile::Hosted,
        )
        .unwrap_err();
        assert_eq!(
            failure.diagnostics.len(),
            1,
            "{source}: {:?}",
            failure.diagnostics
        );
        assert!(failure.diagnostics[0].message.contains("reserved"));
    }
    for name in ["saturating_add", "saturating_sub"] {
        let source = format!("fn f({name}: i32, rows: [u8; {name}(1, 2)]) {{}}");
        let failure = compile_with_profile(
            CompileInput {
                source_name: "shadow.cyt",
                source: &source,
            },
            TargetProfile::Hosted,
        )
        .unwrap_err();
        assert_eq!(
            failure.diagnostics.len(),
            2,
            "{source}: {:?}",
            failure.diagnostics
        );
        assert_eq!(
            failure
                .diagnostics
                .iter()
                .filter(|d| d.message.contains("runtime name"))
                .count(),
            1
        );
        assert_eq!(
            failure
                .diagnostics
                .iter()
                .filter(|d| d.message.contains("reserved"))
                .count(),
            1
        );
    }
}

#[test]
fn const_argument_validation_array_limits_and_other_builtin_rejections_remain() {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        for (source, message) in [
            (
                "const N: i32 = saturating_add(true, 1);",
                "does not accept `bool`",
            ),
            (
                "const N: i32 = if true { 1 } else { saturating_sub(false, 2) };",
                "does not accept `bool`",
            ),
            (
                "const N: u8 = saturating_add(256, 1);",
                "`256` does not fit in `u8`",
            ),
            (
                "const N: i32 = saturating_sub(1i32, 2u8);",
                "expected `i32`, found `u8`",
            ),
            (
                "const N: i32 = saturating_add(1);",
                "takes 2 argument(s) but 1 were supplied",
            ),
            (
                "const N: i32 = saturating_sub::<i32>(1, 2);",
                "do not support type arguments",
            ),
            (
                "const N: i32 = wrapping_add(1, 2);",
                "undefined const function `wrapping_add`",
            ),
            (
                "import std; const N: i32 = checked_add(1, 2);",
                "undefined const function `checked_add`",
            ),
            (
                "struct S { a: [u8; saturating_sub(1u8, 2)] }",
                "an array type cannot declare zero elements",
            ),
            (
                "struct S { a: [u8; saturating_sub(-1, 1)] }",
                "array length must be positive",
            ),
            (
                "struct S { a: [u8; saturating_add(9223372036854775807u64, 1)] }",
                "array length cannot exceed i64::MAX",
            ),
            (
                "struct S { a: [u16; saturating_add(4611686018427387903i64, 1)] }",
                "object size exceeds",
            ),
            (
                "const fn saturating_add() -> i32 { return 1; } const N: i32 = saturating_add();",
                "reserved",
            ),
        ] {
            let failure = compile_with_profile(
                CompileInput {
                    source_name: "bad.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            assert!(
                failure
                    .diagnostics
                    .iter()
                    .any(|d| d.message.contains(message)),
                "{source}: {:?}",
                failure.diagnostics
            );
        }
    }
}
