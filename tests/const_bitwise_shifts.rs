use cytlus::{
    CompileInput, TargetProfile, compile_program, compile_with_profile,
    modules::InMemoryModuleSource,
};

fn compile_both_apis(source_name: &str, source: &str) {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let single = compile_with_profile(
            CompileInput {
                source_name,
                source,
            },
            profile,
        )
        .unwrap_or_else(|err| panic!("single failed ({profile:?}): {:?}", err.diagnostics));
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", source);
        let multi = compile_program("main.cyt", &sources, profile)
            .unwrap_or_else(|err| panic!("multi failed ({profile:?}): {:?}", err.diagnostics));
        assert_eq!(single, multi);
    }
}

#[test]
fn normal_and_generic_paths_generate_settled_c_without_ctfe_runtime_calls() {
    let normal = r#"
const FLAG: u64 = (1u64 << 63) | 3u64;
const MIN_I64: i64 = 1i64 << 63;
const fn make_mask(lo: u8, hi: u8) -> u8 {
    return (~lo & 0x0Fu8) | ((hi << 4) ^ 0xF0u8);
}
const COMBINED: u8 = make_mask(0x0Cu8, 0x0Au8);
struct Pair { buf: [u8; 1 << 3] }
fn read_flags() -> u64 {
    let p = Pair { buf: [COMBINED, 1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8] };
    return (FLAG ^ (p.buf[0] as u64)) + ((MIN_I64 >> 63) as u64 & 1u64);
}
fn main() -> i32 {
    if read_flags() == 0u64 { return 1; }
    return 0;
}
"#;
    compile_both_apis("normal.cyt", normal);

    let freestanding_c = compile_with_profile(
        CompileInput {
            source_name: "normal.cyt",
            source: normal,
        },
        TargetProfile::Freestanding,
    )
    .unwrap();
    let includes: Vec<_> = freestanding_c
        .lines()
        .filter(|line| line.trim_start().starts_with("#include"))
        .collect();
    assert_eq!(
        includes,
        vec!["#include <stdint.h>", "#include <stdbool.h>"]
    );
    assert!(!freestanding_c.contains("FLAG"), "{freestanding_c}");
    assert!(!freestanding_c.contains("MIN_I64"), "{freestanding_c}");
    assert!(!freestanding_c.contains("COMBINED"), "{freestanding_c}");
    assert!(
        freestanding_c.contains("UINT64_C(9223372036854775811)"),
        "{freestanding_c}"
    );
    assert!(freestanding_c.contains("INT64_MIN"), "{freestanding_c}");
    assert!(freestanding_c.contains("[8]"), "{freestanding_c}");

    // 汎用型経路 (`import std;` + `?` + `Option<[u8; 8 >> 1]>`) でも同一動作
    let generic_with_std = r#"
import std;
const SHIFT_OUT: u8 = (~0u8 >> 6) & 3u8;
fn check_opt(flag: bool) -> std.Option<[u8; 8 >> 1]> {
    if flag {
        return std.Option::<[u8; 4]>::Some([SHIFT_OUT, 1u8, 2u8, 3u8]);
    }
    return std.Option::<[u8; 1 << 2]>::None();
}
fn use_opt(flag: bool) -> std.Option<u8> {
    let arr: [u8; 4] = check_opt(flag)?;
    return std.Option::<u8>::Some(arr[0]);
}
fn main() -> i32 {
    match (use_opt(true)) {
        std.Option::Some(v) => { if v == 3u8 { return 0; } return 1; },
        std.Option::None() => { return 2; },
    }
}
"#;
    compile_both_apis("generic.cyt", generic_with_std);
}

#[test]
fn multi_module_public_constants_and_unicode_diagnostics_match_across_routes() {
    for with_generic in [false, true] {
        let std_import = if with_generic { "import std;\n" } else { "" };
        let helper_user = if with_generic {
            "fn touch(x: std.Option<i32>) -> std.Option<i32> { let v = x?; return std.Option::<i32>::Some(v); }\n"
        } else {
            ""
        };
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            format!(
                "{std_import}import hw;\n{helper_user}fn main() -> i32 {{\n    let buf: [u8; hw.BUF_LEN] = [1u8, 2u8, 3u8, 4u8];\n    return (hw.MASK as i32) - (buf[0] as i32);\n}}\n"
            ),
        );
        sources.add_file(
            "hw.cyt",
            "pub const MASK: u8 = shift_bit(2u8) | 1u8;\npub const fn shift_bit(pos: u8) -> u8 { return 1u8 << pos; }\npub const BUF_LEN: i32 = 1 << 2;\n",
        );
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let compiled = compile_program("main.cyt", &sources, profile)
                .unwrap_or_else(|err| panic!("failed: {:?}", err.diagnostics));
            assert!(compiled.contains("((u8)(5))"), "{compiled}");
            assert!(compiled.contains("[4]"), "{compiled}");
        }

        // Unicode コメントを含む外部モジュールの動的範囲外シフト位置が正確に維持されること
        let bad_hw = "// 範囲外のシフト位置\npub const BAD: i8 = shift_over(8i8);\nconst fn shift_over(n: i8) -> i8 { return 1i8 << n; }\n";
        let single_bad = compile_with_profile(
            CompileInput {
                source_name: "hw.cyt",
                source: bad_hw,
            },
            TargetProfile::Freestanding,
        )
        .unwrap_err();
        sources.add_file("hw.cyt", bad_hw);
        sources.add_file(
            "main.cyt",
            format!("{std_import}import hw;\n{helper_user}fn main() -> i32 {{ return 0; }}\n"),
        );
        let multi_bad =
            compile_program("main.cyt", &sources, TargetProfile::Freestanding).unwrap_err();
        assert_eq!(single_bad.diagnostics.len(), 1);
        assert_eq!(multi_bad.diagnostics.len(), 1);
        let s = &single_bad.diagnostics[0];
        let (file, span) = multi_bad.sources.locate(multi_bad.diagnostics[0].span);
        assert!(file.display_path.ends_with("hw.cyt"));
        assert_eq!(s.message, "constant evaluation shift count out of range");
        assert_eq!(multi_bad.diagnostics[0].message, s.message);
        assert_eq!(span, s.span);
        assert_eq!(&file.source[span.start..span.end], "1i8 << n");
    }
}

#[test]
fn public_api_enforces_precedence_and_post_bitwise_errors_on_both_routes() {
    for with_std in [false, true] {
        let prefix = if with_std {
            "import std;\nfn g(x: std.Option<i32>) -> std.Option<i32> { let v = x?; return std.Option::<i32>::Some(v); }\n"
        } else {
            ""
        };
        for (body, expected) in [
            (
                "const BAD: u8 = 1u8 << -1;",
                "unary `-` does not accept `u8`",
            ),
            ("const BAD: i8 = 1i8 << 8i32;", "expected `i8`, found `i32`"),
            ("const BAD: i8 = 1i8 << 200;", "`200` does not fit in `i8`"),
            (
                "const BAD: i8 = 1i8 << -129;",
                "`-129` does not fit in `i8`",
            ),
            (
                "const BAD: u8 = 1u8 << (8);",
                "shift count `8` is out of range for `u8`: expected 0 to 7",
            ),
            (
                "const BAD: i32 = -(~2147483647i32);",
                "constant evaluation overflow",
            ),
            (
                "const BAD: i32 = 1 / (~(-1i32));",
                "constant evaluation division by zero",
            ),
            (
                "const BAD: i32 = if true { 1 } else { wrapping_add(1, 2) };",
                "undefined const function `wrapping_add`",
            ),
        ] {
            let source = format!("{prefix}{body}\nfn main() -> i32 {{ return 0; }}\n");
            for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
                let err = compile_with_profile(
                    CompileInput {
                        source_name: "case.cyt",
                        source: &source,
                    },
                    profile,
                )
                .unwrap_err();
                assert!(
                    err.diagnostics.iter().any(|d| d.message.contains(expected)),
                    "{body}: expected `{expected}`, got {:?}",
                    err.diagnostics
                );
            }
        }
    }
}
