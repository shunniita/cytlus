use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::{CompileInput, TargetProfile, compile_with_profile};
use std::{fs, path::Path, process::Command};

#[path = "test_support/c_float_audit.rs"]
mod c_float_audit;

use c_float_audit::{assert_width_checks, emitted_widths};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

const F32_CHECK: &str = "#if FLT_RADIX != 2 || FLT_MANT_DIG != 24 || FLT_MIN_EXP != -125 || FLT_MAX_EXP != 128\n#error \"Cytlus f32 requires C float to be IEEE 754 binary32; see docs/LANGUAGE_SPEC.md#c-float-format\"\n#endif";
const F64_CHECK: &str = "#if FLT_RADIX != 2 || DBL_MANT_DIG != 53 || DBL_MIN_EXP != -1021 || DBL_MAX_EXP != 1024\n#error \"Cytlus f64 requires C double to be IEEE 754 binary64; see docs/LANGUAGE_SPEC.md#c-float-format\"\n#endif";

#[test]
fn float_format_checks_follow_used_widths_in_both_profiles() {
    let narrow = "#[export] fn narrow(x: f32) -> f32 { return x + 1.0; }";
    let wide = "#[export] fn wide(x: f64) -> f64 { return x + 1.0; }";
    for (source, f32_used, f64_used) in [
        (narrow.to_string(), true, false),
        (wide.to_string(), false, true),
        (format!("{narrow}\n{wide}"), true, true),
        (
            "#[export] fn integer(x: i32) -> i32 { return x; }".to_string(),
            false,
            false,
        ),
    ] {
        for profile in PROFILES {
            let generated = compile(&source, profile).unwrap();
            assert_eq!(
                generated.matches("#include <float.h>").count(),
                usize::from(f32_used || f64_used),
                "{profile:?}: {generated}"
            );
            for (check, used) in [(F32_CHECK, f32_used), (F64_CHECK, f64_used)] {
                assert_eq!(
                    generated.matches(check).count(),
                    usize::from(used),
                    "{profile:?}: {generated}"
                );
                if used {
                    assert!(
                        generated.find(check).unwrap()
                            < generated.find("// Basic Type Definitions").unwrap(),
                        "{generated}"
                    );
                    assert!(check.is_ascii());
                }
            }
        }
    }
}

#[test]
fn float_format_checks_stay_inside_limits_guard_and_compile_with_gcc() {
    let source = r#"
extern "C" fn LONG_WIDTH() -> c_int;
#[export] fn narrow(x: f32) -> f32 { return x; }
#[export] fn wide(x: f64) -> f64 { return x; }
"#;
    for profile in PROFILES {
        let generated = compile(source, profile).unwrap();
        let guard = generated.find("#if defined(LONG_WIDTH)").unwrap();
        let guard_else = guard + generated[guard..].find("#else").unwrap();
        let include = generated.find("#include <float.h>").unwrap();
        let types = generated.find("// Basic Type Definitions").unwrap();
        assert!(guard_else < include && include < types, "{generated}");
        for check in [F32_CHECK, F64_CHECK] {
            assert_eq!(generated.matches(check).count(), 1, "{generated}");
            let position = generated.find(check).unwrap();
            assert!(include < position && position < types, "{generated}");
        }
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("c_float_boundary_limits")
            .join(format!("{profile:?}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("generated.c"), &generated).unwrap();
        let output = std::process::Command::new("gcc")
            .current_dir(&dir)
            .args([
                "-std=c11",
                "-pedantic-errors",
                "-c",
                "generated.c",
                "-o",
                "generated.o",
            ])
            .output()
            .expect("gcc is required for the limits-guard integration test");
        assert!(
            output.status.success(),
            "{profile:?}: {}\n{}\n{generated}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn compile(source: &str, profile: TargetProfile) -> Result<String, Vec<Diagnostic>> {
    compile_with_profile(
        CompileInput {
            source_name: "c_float_boundary.cyt",
            source,
        },
        profile,
    )
    .map_err(|failure| failure.diagnostics)
}

fn at(source: &str, needle: &str) -> Span {
    let start = source.rfind(needle).expect("fixture contains the location");
    Span::new(start, start + needle.len())
}

#[test]
fn float_parameters_and_returns_keep_their_width_at_both_c_boundaries() {
    for profile in PROFILES {
        for ty in ["f32", "f64"] {
            let source = format!(
                r#"
extern "C" fn c_identity(value: {ty}) -> {ty};
#[export]
fn public_identity(value: {ty}) -> {ty} {{ return c_identity(value); }}
"#
            );
            let generated = compile(&source, profile).unwrap_or_else(|d| panic!("{source}: {d:?}"));
            assert!(
                generated.contains(&format!("extern {ty} c_identity({ty} value);")),
                "{generated}"
            );
            assert!(
                generated.contains(&format!("{ty} public_identity({ty} value)")),
                "{generated}"
            );
            assert!(
                generated.contains("return c_identity(value);"),
                "{generated}"
            );
        }
    }
}

#[test]
fn external_float_references_remain_rejected() {
    for profile in PROFILES {
        for ty in ["f32", "f64"] {
            for access in ["&", "&mut "] {
                let source = format!("extern \"C\" fn c_read(value: {access}{ty});");
                assert_eq!(
                    compile(&source, profile).unwrap_err(),
                    [Diagnostic::new(
                        "references cannot be used at the external C boundary",
                        at(&source, "&"),
                    )],
                    "{source}"
                );
            }
        }
    }
}

#[test]
fn external_calls_reject_implicit_float_width_changes() {
    for profile in PROFILES {
        for (parameter, argument) in [("f32", "f64"), ("f64", "f32")] {
            let source = format!(
                "extern \"C\" fn c_take(value: {parameter}); fn caller(value: {argument}) {{ c_take(value); }}"
            );
            assert_eq!(
                compile(&source, profile).unwrap_err(),
                [Diagnostic::new(
                    format!("expected `{parameter}`, found `{argument}`"),
                    at(&source, "value"),
                )],
                "{source}"
            );
        }
    }
}

#[test]
fn long_double_has_no_cytlus_type_name() {
    for profile in PROFILES {
        for name in ["long_double", "c_longdouble", "f128"] {
            let source = format!("extern \"C\" fn c_read() -> {name};");
            assert_eq!(
                compile(&source, profile).unwrap_err(),
                [Diagnostic::new(
                    format!("undefined type name `{name}`"),
                    at(&source, name),
                )],
                "{source}"
            );
        }
    }
}

#[test]
fn repr_c_float_fields_keep_their_order_through_c_boundaries() {
    let source = r#"
#[repr(C)]
struct Sample { narrow: f32, wide: f64, tag: i8 }
extern "C" fn c_value(value: Sample) -> Sample;
extern "C" fn c_read(value: &Sample);
extern "C" fn c_write(value: &mut Sample);
#[export]
fn public_value(value: Sample) -> Sample {
    let mut copy: Sample = value;
    c_read(&copy);
    c_write(&mut copy);
    return c_value(copy);
}
"#;
    for profile in PROFILES {
        let generated = compile(source, profile).unwrap_or_else(|d| panic!("{d:?}"));
        assert!(
            generated.contains(
                "struct Sample {\n    f32 narrow;\n    f64 wide;\n    i8 tag;\n} Sample;"
            ),
            "{generated}"
        );
        for declaration in [
            "extern Sample c_value(Sample value);",
            "extern void c_read(const Sample *value);",
            "extern void c_write(Sample *value);",
            "Sample public_value(Sample value) {",
            "c_read(&copy);",
            "c_write(&copy);",
            "return c_value(copy);",
        ] {
            assert!(
                generated.contains(declaration),
                "{declaration}: {generated}"
            );
        }
    }
}

#[test]
fn repr_c_c_integer_fields_remain_rejected() {
    let source = "#[repr(C)] struct Sample { value: c_int }";
    for profile in PROFILES {
        assert_eq!(
            compile(source, profile).unwrap_err(),
            [Diagnostic::new(
                "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
                at(source, "c_int"),
            )],
        );
    }
}

#[test]
fn float_width_audit_ignores_non_code_tokens() {
    let ignored = r#"
#include <float.h>
#define PREPROCESSOR_FLOAT \
    f32 0x1p0f
typedef float f32;
typedef double f64;
/* f32 and
   double */ // 0x1p0f and f64
const char *text = "float \" 0x1p+0f";
int character = 'f';
int my_float = float_value(0xff);
"#;
    assert_eq!(emitted_widths(ignored), (false, false));
    assert_eq!(emitted_widths("/* double */ float next;"), (true, false));
    assert_eq!(emitted_widths(r#" "f32" -0x4.8P-2 "#), (false, true));
    assert_eq!(emitted_widths("0x4.8p-2F 0x3p+4"), (true, true));
}

#[test]
fn e2e_generated_c_checks_every_emitted_float_width() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cases: Vec<_> = fs::read_dir(root.join("tests/e2e/cases"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "cyt"))
        .collect();
    cases.sort();
    assert!(!cases.is_empty());
    for case in cases {
        for profile in PROFILES {
            let mut compiler = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
            if profile == TargetProfile::Freestanding {
                compiler.arg("--freestanding");
            }
            let result = compiler.current_dir(root).arg(&case).output().unwrap();
            let context = format!("{} {profile:?}", case.display());
            assert!(
                result.status.success() && result.stderr.is_empty(),
                "{context}: {}\n{}",
                result.status,
                String::from_utf8_lossy(&result.stderr)
            );
            assert_width_checks(&String::from_utf8(result.stdout).unwrap(), &context);
        }
    }
}

#[test]
fn dedicated_float_uses_emit_their_width_checks() {
    for (label, source, expected) in [
        (
            "narrow literals",
            "#[export] fn check() { if 1.0f32 == 2.0f32 {} }",
            (true, false),
        ),
        (
            "wide literals",
            "#[export] fn check() { if 1.0f64 == 2.0f64 {} }",
            (false, true),
        ),
        (
            "enum payload",
            "enum Sample { Number(f32), Empty } fn check(value: Sample) {} fn main() -> i32 { check(Sample::Number(1.0)); return 0; }",
            (true, false),
        ),
        (
            "tuple element",
            "fn check(value: (i32, f64)) {} fn main() -> i32 { check((1, 2.0)); return 0; }",
            (false, true),
        ),
        (
            "array element",
            "fn check(value: [f32; 2]) {} fn main() -> i32 { check([1.0, 2.0]); return 0; }",
            (true, false),
        ),
        (
            "slice element",
            "fn check(value: &[f64]) {} fn main() -> i32 { let values: [f64; 1] = [1.0]; check(&values); return 0; }",
            (false, true),
        ),
        (
            "closure signature",
            "#[export] fn check() { let echo = fn(value: f32) -> f32 { return value; }; }",
            (true, false),
        ),
        (
            "extern declaration",
            r#"extern "C" fn c_identity(value: f64) -> f64;"#,
            (false, true),
        ),
    ] {
        for profile in PROFILES {
            let context = format!("{label} {profile:?}");
            let output =
                compile(source, profile).unwrap_or_else(|errors| panic!("{context}: {errors:?}"));
            assert_eq!(emitted_widths(&output), expected, "{context}\n{output}");
            assert_width_checks(&output, &context);
        }
    }
}

#[test]
fn deep_float_expression_checks_the_width_used_by_spill_declarations() {
    let source = format!(
        "fn check(value: f32) -> f32 {{ return {}value{}; }} fn main() -> i32 {{ check(1.0); return 0; }}",
        "1.0 + (".repeat(128),
        ")".repeat(128),
    );
    for profile in PROFILES {
        let output = compile(&source, profile).unwrap();
        assert!(
            output.contains("float cytlus_float_spills_f32["),
            "{output}"
        );
        assert_width_checks(&output, "deep float expression");
    }
}
