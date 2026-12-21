use cytlus::diagnostic::Span;
use cytlus::{CompileInput, TargetProfile, compile, compile_with_profile};

const HANDLER: &str = "cytlus_trap_handler";

fn c_of(source: &str) -> String {
    compile(CompileInput {
        source_name: "handler.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics))
}

fn identifiers(c: &str) -> Vec<&str> {
    c.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_'))
        .filter(|word| !word.is_empty())
        .collect()
}

fn count(c: &str, word: &str) -> usize {
    identifiers(c).iter().filter(|id| **id == word).count()
}

#[test]
fn function_named_like_the_handler_is_renamed_at_definition_and_call_sites() {
    let c = c_of(
        "fn cytlus_trap_handler() -> i32 { return 1; }\nfn main() -> i32 { return cytlus_trap_handler(); }",
    );
    // プロトタイプ・定義・呼び出しの 3 か所。
    assert_eq!(count(&c, "cytlus_cytlus_trap_handler"), 3, "{c}");
    assert_eq!(count(&c, HANDLER), 0, "{c}");
}

#[test]
fn struct_named_like_the_handler_is_renamed() {
    let c = c_of("struct cytlus_trap_handler { x: i32 }\nfn main() -> i32 { return 0; }");
    assert!(count(&c, "cytlus_cytlus_trap_handler") >= 1, "{c}");
    assert_eq!(count(&c, HANDLER), 0, "{c}");
}

#[test]
fn parameter_and_local_named_like_the_handler_are_not_renamed() {
    let c = c_of(
        "#[export] fn f(cytlus_trap_handler: i32) -> i32 { let cytlus_trap_handler2: i32 = 1; return cytlus_trap_handler; }\n\
         #[export] fn g() -> i32 { let cytlus_trap_handler: i32 = 2; return cytlus_trap_handler; }",
    );
    assert_eq!(count(&c, "cytlus_cytlus_trap_handler"), 0, "{c}");
    // f のプロトタイプ・仮引数宣言・return と、g の宣言・return。
    assert_eq!(count(&c, HANDLER), 5, "{c}");
}

#[test]
fn handler_name_is_rejected_for_extern_export_and_repr_c() {
    let cases = [
        "extern \"C\" fn cytlus_trap_handler();",
        "#[export] fn cytlus_trap_handler() {}",
        "#[repr(C)] struct cytlus_trap_handler { x: i32 }",
    ];
    for source in cases {
        let failure = compile(CompileInput {
            source_name: "handler.cyt",
            source,
        })
        .expect_err("the handler name must be rejected");
        let start = source.find(HANDLER).unwrap();
        assert_eq!(failure.diagnostics.len(), 1, "{source}");
        assert_eq!(
            failure.diagnostics[0].span,
            Span::new(start, start + HANDLER.len()),
            "{source}"
        );
    }
}

#[test]
fn introduced_names_never_equal_the_handler_name() {
    let c = c_of(
        "fn cytlus_trap() -> i32 { return 1; }\n\
         fn cytlus_trap_0() -> i32 { return 2; }\n\
         fn cytlus_trap_handler() -> i32 { return 3; }\n\
         fn d(a: i32, b: i32) -> i32 { return a / b; }\n\
         fn main() -> i32 { return d(cytlus_trap() + cytlus_trap_0(), cytlus_trap_handler()); }",
    );
    assert!(c.contains("static void cytlus_trap_"), "{c}");
    assert_eq!(count(&c, HANDLER), 0, "{c}");
    assert_eq!(count(&c, "cytlus_cytlus_trap_handler"), 3, "{c}");
}

const STDIO: &str = "#include <stdio.h>";
const STDLIB: &str = "#include <stdlib.h>";
const HOSTED_TRAP: &str = "static void cytlus_trap(void) { abort(); }";
const HANDLER_DECL: &str = "void cytlus_trap_handler(void);";
const FREESTANDING_TRAP: &str =
    "static void cytlus_trap(void) { cytlus_trap_handler(); for (;;) {} }";
const FLOAT_DIVISION_SOURCE: &str =
    "fn f(a: f64, b: f64) -> f64 { return a / b; } fn main() -> i32 { f(1.0, 2.0); return 0; }";
const FLOAT_IDENTITY_SOURCE: &str =
    "fn f(a: f64) -> f64 { return a; } fn main() -> i32 { f(1.0); return 1; }";

const CHECKED_SOURCES: [&str; 7] = [
    "fn f(a: [i32; 3], i: i32) -> i32 { return a[i]; } fn main() -> i32 { return f([1, 2, 3], 1); }",
    "fn main() -> i32 { return 1 + 2; }",
    "fn f(a: i32, b: i32) -> i32 { return a / b; } fn main() -> i32 { return f(4, 2); }",
    "fn f(a: i32, b: i32) -> i32 { return a << b; } fn main() -> i32 { return f(1, 2); }",
    "fn main() -> i32 { let n: i64 = 1; let m: i32 = n as i32; return m; }",
    FLOAT_DIVISION_SOURCE,
    "fn f(s: str, i: i64) -> u8 { return s[i]; } fn main() -> i32 { f(\"a\", 0); return 0; }",
];

const PURE_SOURCES: [&str; 3] = [
    "fn f(a: [i32; 3]) -> i32 { return a[1]; } fn main() -> i32 { return f([1, 2, 3]); }",
    "fn main() -> i32 { return 0; }",
    FLOAT_IDENTITY_SOURCE,
];

fn run(source: &str, profile: TargetProfile) -> Result<String, Vec<(String, usize, usize)>> {
    compile_with_profile(
        CompileInput {
            source_name: "t.cyt",
            source,
        },
        profile,
    )
    .map_err(|failure| {
        failure
            .diagnostics
            .iter()
            .map(|d| (d.message.clone(), d.span.start, d.span.end))
            .collect()
    })
}

fn ok(source: &str, profile: TargetProfile) -> String {
    run(source, profile).unwrap_or_else(|e| panic!("{source}: {e:?}"))
}

fn without(output: &str, removed: &[&str]) -> Vec<String> {
    output
        .lines()
        .filter(|line| !removed.contains(line))
        .map(str::to_string)
        .collect()
}

fn without_hosted_i32_startup(output: &str) -> String {
    let startup = r#"int main(void) {
    i32 cytlus_entry_result = cytlus_entry_body();
#if INT_MIN > INT32_MIN
    if (cytlus_entry_result < INT_MIN) { return EXIT_FAILURE; }
#endif
#if INT_MAX < INT32_MAX
    if (cytlus_entry_result > INT_MAX) { return EXIT_FAILURE; }
#endif
    return (int)cytlus_entry_result;
}"#;
    let body = output
        .strip_suffix(&format!("{startup}\n"))
        .expect("expected i32 startup");
    assert_eq!(body.matches("#include <limits.h>\n").count(), 1);
    assert_eq!(
        body.matches("static i32 cytlus_entry_body(void)").count(),
        2
    );
    body.trim_end_matches('\n')
        .replace("#include <limits.h>\n", "")
        .replace("static i32 cytlus_entry_body(void)", "i32 main(void)")
}

#[test]
fn freestanding_output_has_no_hosted_dependency() {
    for source in CHECKED_SOURCES.iter().chain(&PURE_SOURCES) {
        let output = ok(source, TargetProfile::Freestanding);
        for forbidden in ["stdio", "stdlib", "abort"] {
            assert!(!output.contains(forbidden), "{forbidden}\n{output}");
        }
        let includes: Vec<&str> = output
            .lines()
            .filter(|l| l.starts_with("#include"))
            .collect();
        let expected: &[&str] = if matches!(*source, FLOAT_DIVISION_SOURCE | FLOAT_IDENTITY_SOURCE)
        {
            &[
                "#include <stdint.h>",
                "#include <stdbool.h>",
                "#include <float.h>",
            ]
        } else {
            &["#include <stdint.h>", "#include <stdbool.h>"]
        };
        assert_eq!(includes.as_slice(), expected, "{output}");
    }
}

#[test]
fn hosted_profile_equals_compile() {
    for source in CHECKED_SOURCES.iter().chain(&PURE_SOURCES) {
        let plain = compile(CompileInput {
            source_name: "t.cyt",
            source,
        })
        .unwrap();
        assert_eq!(plain, ok(source, TargetProfile::Hosted), "{source}");
    }
}

#[test]
fn profiles_differ_only_in_includes_trap_and_hosted_startup() {
    for source in CHECKED_SOURCES {
        let hosted = ok(source, TargetProfile::Hosted);
        let freestanding = ok(source, TargetProfile::Freestanding);
        assert!(hosted.contains(HOSTED_TRAP), "{hosted}");
        assert_eq!(
            without(
                &without_hosted_i32_startup(&hosted),
                &[STDIO, STDLIB, HOSTED_TRAP]
            ),
            without(&freestanding, &[HANDLER_DECL, FREESTANDING_TRAP]),
            "{source}"
        );
        // 宣言は定義の直前にあり、位置は hosted の停止の入口と同じ。
        let pair = format!("{HANDLER_DECL}\n{FREESTANDING_TRAP}\n");
        assert!(freestanding.contains(&pair), "{freestanding}");
    }
}

#[test]
fn pure_programs_have_no_trap_entry_or_handler_declaration() {
    for source in PURE_SOURCES {
        let hosted = ok(source, TargetProfile::Hosted);
        let freestanding = ok(source, TargetProfile::Freestanding);
        assert!(!freestanding.contains("cytlus_trap"), "{freestanding}");
        assert_eq!(
            without(&without_hosted_i32_startup(&hosted), &[STDIO, STDLIB]),
            without(&freestanding, &[]),
            "{source}"
        );
    }
}

const FAILING_SOURCES: [&str; 5] = [
    "fn main() -> i32 { return x; }",
    "fn main() -> i32 { return 1 }",
    "fn main() -> i32 { let a: i32 = true; return a; }",
    "fn main() -> i32 { return 0; } fn main() -> i32 { return 1; }",
    "fn main() -> i32 { let a: i32 = 1 @ 2; return y + z; }",
];

#[test]
fn diagnostics_are_identical_across_profiles() {
    for source in FAILING_SOURCES {
        let hosted = run(source, TargetProfile::Hosted).expect_err(source);
        let freestanding = run(source, TargetProfile::Freestanding).expect_err(source);
        assert!(!hosted.is_empty(), "{source}");
        assert_eq!(hosted, freestanding, "{source}");
    }
}

#[test]
fn stdio_and_stdlib_names_are_handled_identically() {
    let sources = [
        "fn abort() -> i32 { return 1; } fn main() -> i32 { return abort(); }",
        "fn EOF() -> i32 { return 1; } fn main() -> i32 { return 0; }",
        "fn main() -> i32 { let EOF: i32 = 1; return EOF; }",
        "fn printf() -> i32 { return 1; } fn main() -> i32 { return printf(); }",
        "fn cytlus_trap_handler() -> i32 { return 1; } fn main() -> i32 { return cytlus_trap_handler(); }",
    ];
    for source in sources {
        let hosted = run(source, TargetProfile::Hosted);
        let freestanding = run(source, TargetProfile::Freestanding);
        match (hosted, freestanding) {
            (Err(h), Err(f)) => assert_eq!(h, f, "{source}"),
            (Ok(h), Ok(f)) => {
                assert_eq!(
                    without(&without_hosted_i32_startup(&h), &[STDIO, STDLIB]),
                    without(&f, &[]),
                    "{source}"
                )
            }
            (h, f) => panic!("{source}: {h:?} / {f:?}"),
        }
    }
}
