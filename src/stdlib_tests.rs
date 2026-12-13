use std::fmt::Write as _;

use crate::diagnostic::render_in;
use crate::modules::InMemoryModuleSource;
use crate::test_c_runner::run_c;
use crate::{ProgramFailure, TargetProfile, compile_program};

#[test]
fn bundled_std_preserves_generated_c_when_analysis_path_switches() {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        "switch_accepted.cyt",
        include_str!("../tests/std_core_functions/compat/switch_accepted.cyt"),
    );
    for (profile, expected) in [
        (
            TargetProfile::Hosted,
            include_str!("../tests/std_core_functions/compat/expected/switch_accepted.hosted.c"),
        ),
        (
            TargetProfile::Freestanding,
            include_str!(
                "../tests/std_core_functions/compat/expected/switch_accepted.freestanding.c"
            ),
        ),
    ] {
        let generated = compile_program("switch_accepted.cyt", &modules, profile).unwrap();
        // 凍結した観測はCLIの出力なので、生成Cの後に改行が1つ付いている。
        assert_eq!(format!("{generated}\n"), expected, "{profile:?}");
    }
}

#[test]
fn bundled_std_preserves_cast_helper_order_across_functions() {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        include_str!(
            "../tests/match_patterns/compat/embedded/tests/checked_multiplication/L59/main.cyt"
        ),
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let generated = compile_program("main.cyt", &modules, profile).unwrap();
        let definitions: Vec<_> = generated
            .lines()
            .filter(|line| line.starts_with("static inline ") && line.contains(" cytlus_cast_"))
            .collect();
        assert_eq!(
            definitions,
            [
                "static inline i64 cytlus_cast_i32_to_i64(i32 cytlus_value) {",
                "static inline i32 cytlus_cast_u8_to_i32(u8 cytlus_value) {",
                "static inline u64 cytlus_cast_u8_to_u64(u8 cytlus_value) {",
            ],
            "{profile:?}"
        );
    }
}

fn diagnostic_locations(failure: &ProgramFailure) -> Vec<(&str, &str, usize, usize)> {
    failure
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let (file, span) = failure.sources.locate(diagnostic.span);
            (
                diagnostic.message.as_str(),
                file.display_path.as_str(),
                span.start,
                span.end,
            )
        })
        .collect()
}

#[test]
fn bundled_std_preserves_diagnostics_when_analysis_path_switches() {
    const SIZE: &str = "tests/std_core_functions/compat/size_overflow.cyt";
    const SWITCH: &str = "tests/std_core_functions/compat/switch_rejected.cyt";
    const AFTER_STD: &str = "tests/std_core_functions/compat/after_std/main.cyt";
    const OTHER: &str = "tests/std_core_functions/compat/after_std/other.cyt";

    struct Case {
        entry: &'static str,
        source: &'static str,
        diagnostics: &'static [(&'static str, &'static str, usize, usize)],
        stderr: &'static str,
    }

    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        OTHER,
        include_str!("../tests/std_core_functions/compat/after_std/other.cyt"),
    );
    for case in [
        Case {
            entry: SIZE,
            source: include_str!("../tests/std_core_functions/compat/size_overflow.cyt"),
            diagnostics: &[("undefined variable `missing`", SIZE, 65, 72)],
            stderr: include_str!(
                "../tests/std_core_functions/compat/expected/size_overflow.stderr.txt"
            ),
        },
        Case {
            entry: SWITCH,
            source: include_str!("../tests/std_core_functions/compat/switch_rejected.cyt"),
            diagnostics: &[
                (
                    "cannot assign to immutable variable `value`",
                    SWITCH,
                    58,
                    63,
                ),
                ("`+` does not accept `bool`", SWITCH, 58, 63),
            ],
            stderr: include_str!(
                "../tests/std_core_functions/compat/expected/switch_rejected.stderr.txt"
            ),
        },
        Case {
            entry: AFTER_STD,
            source: include_str!("../tests/std_core_functions/compat/after_std/main.cyt"),
            diagnostics: &[("expected `i32`, found `bool`", OTHER, 96, 121)],
            stderr: include_str!(
                "../tests/std_core_functions/compat/expected/after_std.stderr.txt"
            ),
        },
    ] {
        modules.add_file(case.entry, case.source);
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let context = format!("{}, {profile:?}", case.entry);
            let failure = compile_program(case.entry, &modules, profile).expect_err(&context);
            assert_eq!(
                diagnostic_locations(&failure),
                case.diagnostics,
                "{context}"
            );

            let mut stderr = String::new();
            for diagnostic in &failure.diagnostics {
                writeln!(stderr, "{}\n", render_in(&failure.sources, diagnostic)).unwrap();
            }
            assert_eq!(stderr, case.stderr, "{context}");
        }
    }
}

#[test]
fn bundled_std_preserves_declaration_errors() {
    let mut modules = InMemoryModuleSource::new();
    for (path, source, expected) in [
        (
            "const_overflow.cyt",
            include_str!(
                "../tests/std_core_functions/compat/declaration_errors/const_overflow.cyt"
            ),
            vec![
                ("constant evaluation overflow", "const_overflow.cyt", 27, 43),
                ("undefined function `missing`", "const_overflow.cyt", 71, 78),
            ],
        ),
        (
            "recursive_types.cyt",
            include_str!(
                "../tests/std_core_functions/compat/declaration_errors/recursive_types.cyt"
            ),
            vec![
                (
                    "recursive value containment gives this structure an infinite size",
                    "recursive_types.cyt",
                    23,
                    24,
                ),
                (
                    "undefined function `missing`",
                    "recursive_types.cyt",
                    74,
                    81,
                ),
            ],
        ),
        (
            "undefined_const.cyt",
            include_str!(
                "../tests/std_core_functions/compat/declaration_errors/undefined_const.cyt"
            ),
            vec![
                ("undefined name `M`", "undefined_const.cyt", 27, 28),
                (
                    "array index `5` is out of range for array of length 2",
                    "undefined_const.cyt",
                    84,
                    85,
                ),
            ],
        ),
        (
            "unknown_field_type.cyt",
            include_str!(
                "../tests/std_core_functions/compat/declaration_errors/unknown_field_type.cyt"
            ),
            vec![
                (
                    "undefined type name `Missing`",
                    "unknown_field_type.cyt",
                    26,
                    33,
                ),
                (
                    "undefined function `missing`",
                    "unknown_field_type.cyt",
                    62,
                    69,
                ),
            ],
        ),
        (
            "unknown_parameter_type.cyt",
            include_str!(
                "../tests/std_core_functions/compat/declaration_errors/unknown_parameter_type.cyt"
            ),
            vec![
                (
                    "undefined type name `Missing`",
                    "unknown_parameter_type.cyt",
                    20,
                    27,
                ),
                (
                    "undefined function `missing`",
                    "unknown_parameter_type.cyt",
                    76,
                    83,
                ),
            ],
        ),
        (
            "unsupported_const_type.cyt",
            include_str!(
                "../tests/std_core_functions/compat/declaration_errors/unsupported_const_type.cyt"
            ),
            vec![
                (
                    "constant type must be a concrete integer or bool",
                    "unsupported_const_type.cyt",
                    21,
                    26,
                ),
                (
                    "undefined function `missing`",
                    "unsupported_const_type.cyt",
                    58,
                    65,
                ),
            ],
        ),
    ] {
        modules.add_file(path, source);
        let without_import = source.strip_prefix("import std;\n").unwrap_or(source);
        let shift = source.len() - without_import.len();
        modules.add_file("without_std.cyt", without_import);
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let failure = compile_program(path, &modules, profile).expect_err(path);
            assert_eq!(
                diagnostic_locations(&failure),
                expected,
                "{path}, {profile:?}"
            );

            let omitted = compile_program("without_std.cyt", &modules, profile).expect_err(path);
            let shifted: Vec<_> = diagnostic_locations(&omitted)
                .into_iter()
                .map(|(msg, _, start, end)| (msg, path, start + shift, end + shift))
                .collect();
            assert_eq!(shifted, expected, "{path} omitted parity, {profile:?}");
        }
    }

    let with_std_option = "fn keep(x: std.Option<i32>) {}\nconst N: i32 = 300 * 1000000000;\nfn main() -> i32 { return missing(); }\n";
    modules.add_file("const_overflow_generic.cyt", with_std_option);
    let generic_start = with_std_option.find("300 * 1000000000").unwrap();
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program("const_overflow_generic.cyt", &modules, profile).unwrap_err();
        assert_eq!(
            diagnostic_locations(&failure),
            [(
                "constant evaluation overflow",
                "const_overflow_generic.cyt",
                generic_start,
                generic_start + "300 * 1000000000".len()
            )],
            "{profile:?}"
        );
    }
}

#[test]
fn bundled_std_resolves_a_call_inside_an_imported_function_literal() {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        "import helper; fn main() -> i32 { return helper.run(); }",
    );
    modules.add_file(
        "helper.cyt",
        "import std;
         pub fn run() -> i32 {
             let f = fn() -> i32 { return std.min::<i32>(2, 1); };
             return f();
         }",
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        compile_program("main.cyt", &modules, profile).unwrap();
    }
}

#[test]
fn bundled_std_reports_signature_size_only_without_other_errors_after_switch() {
    const OVERSIZED: &str = "import std; fn take(a: [i64; 2305843009213693952]) {}";
    let size_error = [(
        "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
        "main.cyt",
        23,
        49,
    )];
    let missing_error = [("undefined variable `missing`", "main.cyt", 66, 73)];
    for (source, expected) in [
        (OVERSIZED.to_string(), size_error),
        (
            format!("{OVERSIZED} fn main() {{ missing; }}"),
            missing_error,
        ),
    ] {
        let failure = compile(&source).expect_err(&source);
        assert_eq!(diagnostic_locations(&failure), expected, "{source}");
    }
}

#[test]
fn bundled_std_local_min_keeps_signature_size_suppressed_on_other_errors() {
    reject(
        "import std; fn take(a: [i64; 2305843009213693952]) {} fn min(x: i32) {} \
         fn main() { min(1); missing; }",
        "undefined variable `missing`",
        "missing",
    );
}

#[test]
fn bundled_std_generic_call_gate_recognizes_both_forms_of_min() {
    for call in ["std.min::<i32>(a, b)", "std.min(a, b)"] {
        let mut modules = InMemoryModuleSource::new();
        modules.add_file(
            "main.cyt",
            format!("import std; fn run(a: i32, b: i32) {{ {call}; }}"),
        );
        let (loaded, _) = crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
        assert!(
            crate::semantic::has_generic_calls(&loaded.program),
            "{call}"
        );
    }
}

#[test]
fn bundled_std_keeps_size_and_other_errors_for_user_generic_functions() {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        "main.cyt",
        "import std; fn identity<T: Copy>(x: T) -> T { return x; } fn main() { \
         identity::<i32>(1); let a: [i64; 2305843009213693952] = missing; }",
    );
    let expected = [
        (
            "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
            "main.cyt",
            97,
            123,
        ),
        ("undefined variable `missing`", "main.cyt", 126, 133),
    ];
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program("main.cyt", &modules, profile)
            .expect_err("both the array and the initializer should be rejected");
        assert_eq!(diagnostic_locations(&failure), expected, "{profile:?}");
    }
}

fn compile(source: &str) -> Result<String, ProgramFailure> {
    let mut modules = InMemoryModuleSource::new();
    modules.add_file("main.cyt", source);
    compile_program("main.cyt", &modules, TargetProfile::Hosted)
}

fn run(source: &str) {
    let c = compile(source).unwrap_or_else(|failure| {
        let rendered: Vec<_> = failure
            .diagnostics
            .iter()
            .map(|diagnostic| render_in(&failure.sources, diagnostic))
            .collect();
        panic!("{}", rendered.join("\n\n"));
    });
    run_c(&c, 0);
}

fn reject(source: &str, message: &str, highlighted: &str) {
    let failure = compile(source).expect_err(source);
    let [diagnostic] = failure.diagnostics.as_slice() else {
        panic!(
            "{source}: expected one diagnostic, got {:?}",
            failure.diagnostics
        );
    };
    let (file, span) = failure.sources.locate(diagnostic.span);
    let start = source.rfind(highlighted).unwrap();
    assert_eq!(
        (
            diagnostic.message.as_str(),
            file.display_path.as_str(),
            span.start,
            span.end
        ),
        (message, "main.cyt", start, start + highlighted.len()),
        "{source}"
    );
}

#[test]
fn comparisons_choose_expected_signed_and_unsigned_values() {
    for (ty, low, middle, high) in [("i32", -7, -2, 4), ("u32", 2, 5, 4_000_000_000_i64)] {
        let mut source = String::from("import std; fn main() -> i32 {\n");
        for (index, (call, expected)) in [
            (format!("std.min::<{ty}>({low}, {high})"), low),
            (format!("std.min::<{ty}>({high}, {low})"), low),
            (format!("std.min::<{ty}>({middle}, {middle})"), middle),
            (format!("std.max::<{ty}>({low}, {high})"), high),
            (format!("std.max::<{ty}>({high}, {low})"), high),
            (format!("std.max::<{ty}>({middle}, {middle})"), middle),
            (
                format!("std.clamp::<{ty}>({low}, {middle}, {high})"),
                middle,
            ),
            (
                format!("std.clamp::<{ty}>({high}, {low}, {middle})"),
                middle,
            ),
            (
                format!("std.clamp::<{ty}>({middle}, {low}, {high})"),
                middle,
            ),
            (format!("std.clamp::<{ty}>({low}, {high}, {middle})"), high),
            (
                format!("std.clamp::<{ty}>({high}, {middle}, {low})"),
                middle,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            writeln!(
                source,
                "if {call} != {expected} {{ return {}; }}",
                index + 1
            )
            .unwrap();
        }
        source.push_str("return 0; }");
        run(&source);
    }
}

#[test]
fn comparisons_accept_forwarded_type_arguments() {
    run(r#"
import std;
fn choose<T: Copy + Ord>(a: T, b: T, lo: T, hi: T) -> T {
    return std.clamp::<T>(std.max::<T>(lo, std.min::<T>(a, b)), lo, hi);
}
fn main() -> i32 {
    if choose::<i32>(-1, -2, -5, 3) != -2 { return 1; }
    return 0;
}
"#);
}

#[test]
fn inferred_calls_generate_the_same_c_as_explicit_calls() {
    let source = r#"
import std;
import support;
fn first<T>(a: T, b: T) -> T { return a; }
fn id<T>(x: T) -> T { return x; }
fn take<T>(x: T) {}
fn row<T>(a: [T; 2], x: T, n: u8) {}
struct Data { bytes: u8 }
fn see<T>(a: &T) {}
fn main() -> i32 {
    let x_u8: u8 = 7;
    let opt_u8 = std.Option::<u8>::Some(x_u8);
    let a: u8 = std.min::<u8>(x_u8, 0);
    let b: u8 = std.unwrap_or::<u8>(opt_u8, 0);
    let i: i32 = first::<i32>(1, 2);
    let f: f64 = first::<f64>(1.5, 2.5);
    let nested = id::<i32>(id::<i32>(1));
    take::<bool>(if id::<bool>(true) { true } else { false });
    row::<u8>([id::<u8>(x_u8), 1], x_u8, 255);
    row::<u8>(if true { let n = x_u8 in [n, 2] } else { [3, 4] }, x_u8, 0);
    row::<u8>(match (true) { true => [1, 2], false => [3, 4] }, x_u8, 0);
    let data = Data { bytes: x_u8 };
    see::<u8>(&data.bytes);
    let mut left = 1;
    let mut right = 2;
    std.swap::<i32>(&mut left, &mut right);
    return support.first::<i32>(40, 99) + std.min::<i32>(1, 2);
}
"#;
    let inferred = source
        .replace("::<i32>", "")
        .replace("::<f64>", "")
        .replace("::<bool>", "")
        .replace("::<u8>(", "(")
        .replace("id(id(1))", "id::<i32>(id(1))");
    let generate = |main: &str| {
        let mut modules = InMemoryModuleSource::new();
        modules.add_file(
            "support.cyt",
            "pub fn first<T>(a: T, b: T) -> T { return a; }",
        );
        modules.add_file("main.cyt", main);
        compile_program("main.cyt", &modules, TargetProfile::Hosted).unwrap()
    };
    assert_eq!(generate(&inferred), generate(source));
}

#[test]
fn inferred_calls_preserve_argument_diagnostics() {
    for (source, highlights) in [
        (
            "fn f<T>(a: T, b: T, c: T) {} fn main() { f::<u8>(256, 1u8, 300); }",
            &["256", "300"][..],
        ),
        (
            "fn f<T>(a: [T; 2]) {} fn main() { let xs: [u8; 1] = [1]; f::<u8>(xs); }",
            &["xs"][..],
        ),
        (
            "fn f<T>(a: &[T; 2], b: T) {} fn main() { f::<u8>([1, 300], 1u8); }",
            &["300"][..],
        ),
        (
            "fn f<T>(a: &T, b: T) {} fn u() {} fn main() { f::<u8>(u(), 1u8); }",
            &["u()"][..],
        ),
        (
            "fn f<T>(a: T, b: T) {} fn main() { let s = \"hi\"; f::<u8>(&s.bytes, 1u8); }",
            &["&s.bytes"][..],
        ),
        (
            "fn f<T>(a: T, b: T) -> T { return b; }
             fn main() { f::<u8>(&f::<u8>(&1.bytes, 1u8).bytes, 1u8); }",
            &["&f      (&1.bytes, 1u8).bytes"][..],
        ),
        (
            "fn f<T>(a: T, b: T) {} fn main() { f::<u8>(&undefined.bytes, 1u8); }",
            &["&undefined.bytes"][..],
        ),
    ] {
        let inferred = source.replace("::<u8>", "      ");
        let explicit = compile(source).unwrap_err();
        let failure = compile(&inferred).unwrap_err();
        assert_eq!(
            diagnostic_locations(&failure),
            diagnostic_locations(&explicit)
        );
        let actual: Vec<_> = diagnostic_locations(&failure)
            .into_iter()
            .map(|(_, _, start, end)| &inferred[start..end])
            .collect();
        assert_eq!(actual, highlights);
    }
}

#[test]
fn inferred_std_min_leaves_only_the_missing_function_diagnostic() {
    const ENTRY: &str = "tests/std_core_functions/compat/qualified/mixed.cyt";
    let mut modules = InMemoryModuleSource::new();
    modules.add_file(
        ENTRY,
        include_str!("../tests/std_core_functions/compat/qualified/mixed.cyt"),
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let failure = compile_program(ENTRY, &modules, profile).unwrap_err();
        assert_eq!(
            diagnostic_locations(&failure),
            [("undefined function `missing`", ENTRY, 55, 62)]
        );
    }
}

#[test]
fn comparison_calls_preserve_name_and_bound_diagnostics() {
    run("import bytes; fn main() -> i32 { return std.min::<i32>(1, 2) - 1; }");
    for (source, message, highlighted) in [
        (
            "fn main() { min::<i32>(1, 2); }",
            "undefined function `min`",
            "min",
        ),
        (
            "import std; fn main() { std.min::<bool>(true, false); }",
            "`bool` does not satisfy built-in bound `Ord`",
            "std.min::<bool>(true, false)",
        ),
        (
            "import std; const N: i32 = std.min(1, 2);",
            "undefined const function `min`",
            "min",
        ),
        (
            "import std; fn main() { std.min; }",
            "`min` is a function, not a value",
            "std.min",
        ),
    ] {
        reject(source, message, highlighted);
    }
}

#[test]
fn swap_exchanges_copy_values_and_accepts_disjoint_places() {
    run(r#"
import std;
struct Pair { first: i32, second: i32 }
fn main() -> i32 {
    let mut a = 11;
    let mut b = 22;
    if a != 11 || b != 22 { return 1; }
    std.swap::<i32>(&mut a, &mut b);
    if a != 22 || b != 11 { return 2; }

    let mut left = Pair { first: 31, second: 32 };
    let mut right = Pair { first: 41, second: 42 };
    if left.first != 31 || left.second != 32 || right.first != 41 || right.second != 42 {
        return 3;
    }
    std.swap::<Pair>(&mut left, &mut right);
    if left.first != 41 || left.second != 42 || right.first != 31 || right.second != 32 {
        return 4;
    }
    std.swap::<i32>(&mut left.first, &mut left.second);
    if left.first != 42 || left.second != 41 { return 5; }

    let mut xs: [i32; 2] = [51, 52];
    std.swap::<i32>(&mut xs[0], &mut xs[1]);
    if xs[0] != 52 || xs[1] != 51 { return 6; }
    return 0;
}
"#);
}

#[test]
fn swap_preserves_overlap_mutability_and_copy_diagnostics() {
    let overlap = "overlapping reference arguments are not allowed when either is mutable";
    for (source, message, highlighted) in [
        (
            "import std; fn main() { let mut x = 1; std.swap::<i32>(&mut x, &mut x); }",
            overlap,
            "&mut x",
        ),
        (
            "import std; fn swap_at(i: i32, j: i32) { let mut xs: [i32; 2] = [1, 2]; std.swap::<i32>(&mut xs[i], &mut xs[j]); }",
            overlap,
            "&mut xs[j]",
        ),
        (
            "import std; #[move] struct Ticket {} fn main() { let mut a = Ticket {}; let mut b = Ticket {}; std.swap::<Ticket>(&mut a, &mut b); }",
            "`Ticket` does not satisfy built-in bound `Copy`",
            "std.swap::<Ticket>(&mut a, &mut b)",
        ),
        (
            "import std; fn main() { let readonly = 1; let mut b = 2; std.swap::<i32>(&mut readonly, &mut b); }",
            "cannot create mutable reference to immutable place `readonly`",
            "readonly",
        ),
    ] {
        reject(source, message, highlighted);
    }
}

#[test]
fn predicates_observe_each_variant_and_preserve_move_payloads() {
    run(r#"
import std;
#[move] struct Ticket { code: i32 }
fn main() -> i32 {
    let some = std.Option::<Ticket>::Some(Ticket { code: 11 });
    let none = std.Option::<Ticket>::None();
    let ok = std.Result::<Ticket, Ticket>::Ok(Ticket { code: 22 });
    let err = std.Result::<Ticket, Ticket>::Err(Ticket { code: 33 });

    if !std.is_some::<Ticket>(&some) || std.is_none::<Ticket>(&some) { return 1; }
    if std.is_some::<Ticket>(&none) || !std.is_none::<Ticket>(&none) { return 2; }
    if !std.is_ok::<Ticket, Ticket>(&ok) || std.is_err::<Ticket, Ticket>(&ok) { return 3; }
    if std.is_ok::<Ticket, Ticket>(&err) || !std.is_err::<Ticket, Ticket>(&err) { return 4; }

    let some_code = match (some) { std.Option::Some(ticket) => ticket.code, std.Option::None() => 0 };
    let ok_code = match (ok) { std.Result::Ok(ticket) => ticket.code, std.Result::Err(_) => 0 };
    let err_code = match (err) { std.Result::Ok(_) => 0, std.Result::Err(ticket) => ticket.code };
    if some_code != 11 || ok_code != 22 || err_code != 33 { return 5; }
    return 0;
}
"#);
}

#[test]
fn conversions_return_expected_variants_and_move_payloads() {
    run(r#"
import std;
#[move] struct Ticket { code: i32 }
#[move] struct Fault { number: i32 }
fn main() -> i32 {
    let some = std.Option::<Ticket>::Some(Ticket { code: 11 });
    let none = std.Option::<Ticket>::None();
    let payload = std.unwrap_or::<Ticket>(some, Ticket { code: 12 });
    let fallback = std.unwrap_or::<Ticket>(none, Ticket { code: 13 });
    if payload.code != 11 || fallback.code != 13 { return 1; }

    let present = std.Option::<Ticket>::Some(Ticket { code: 21 });
    let absent = std.Option::<Ticket>::None();
    let ok = std.ok_or::<Ticket, Fault>(present, Fault { number: 22 });
    let err = std.ok_or::<Ticket, Fault>(absent, Fault { number: 23 });
    let ok_code = match (ok) { std.Result::Ok(ticket) => ticket.code, std.Result::Err(_) => 0 };
    let err_code = match (err) { std.Result::Ok(_) => 0, std.Result::Err(fault) => fault.number };
    if ok_code != 21 || err_code != 23 { return 2; }

    let success = std.Result::<Ticket, Fault>::Ok(Ticket { code: 31 });
    let failure = std.Result::<Ticket, Fault>::Err(Fault { number: 32 });
    let converted = std.ok::<Ticket, Fault>(success);
    let discarded = std.ok::<Ticket, Fault>(failure);
    let some_code = match (converted) { std.Option::Some(ticket) => ticket.code, std.Option::None() => 0 };
    let missing = match (discarded) { std.Option::Some(_) => false, std.Option::None() => true };
    if some_code != 31 || !missing { return 3; }
    return 0;
}
"#);
}

#[test]
fn conversions_consume_move_arguments_even_when_unselected() {
    let some = "std.Option::<Ticket>::Some(Ticket {})";
    let unwrap = "std.unwrap_or::<Ticket>(value, extra)";
    let ok_or = "std.ok_or::<Ticket, Ticket>(value, extra)";
    for (constructor, call, moved) in [
        (some, unwrap, "value"),
        (some, unwrap, "extra"),
        (some, ok_or, "value"),
        (some, ok_or, "extra"),
        (
            "std.Result::<Ticket, Ticket>::Err(extra)",
            "std.ok::<Ticket, Ticket>(value)",
            "value",
        ),
    ] {
        let source = format!(
            "import std; #[move] struct Ticket {{}} fn main() {{
                let extra = Ticket {{}};
                let value = {constructor};
                {call};
                let reused = {moved};
            }}"
        );
        reject(&source, "use of moved value", moved);
    }
}
