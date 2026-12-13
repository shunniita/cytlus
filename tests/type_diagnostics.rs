//! 型に由来する診断の表示契約と、カスケード抑止を検証します。
//!
//! 表示先の振り分けと終了コードはライブラリ単体テストでは覆えないため、
//! `CARGO_BIN_EXE_cytlusc` で実際にバイナリを起動します。

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn run(source: &str, stem: &str) -> Output {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{stem}.cyt"));
    fs::write(&path, source).expect("failed to write the test source");

    Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(&path)
        .output()
        .expect("failed to run cytlusc")
}

#[test]
fn oversized_array_reports_the_full_cli_diagnostic() {
    let source =
        "struct Big { items: [i64; 4611686018427387904], }\nfn main() -> i32 { return 0; }\n";
    let output = run(source, "oversized_array");
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("oversized_array.cyt");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(output.stdout.is_empty());
    assert_eq!(
        stderr.replace(path.to_str().unwrap(), "oversized_array.cyt"),
        concat!(
            "error: object size exceeds the Cytlus limit of 9223372036854775807 bytes\n",
            " --> oversized_array.cyt:1:21\n",
            "  |\n",
            "1 | struct Big { items: [i64; 4611686018427387904], }\n",
            "  |                     ^^^^^^^^^^^^^^^^^^^^^^^^^^\n\n",
        )
    );
}

/// stderr から `error:` 行だけを取り出します。
fn error_lines(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .filter(|line| line.starts_with("error:"))
        .map(str::to_string)
        .collect()
}

fn assert_rejected(source: &str, stem: &str, expected_errors: &[&str]) -> String {
    let output = run(source, stem);
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert!(!output.status.success(), "{source}: {stderr}");
    assert!(
        output.stdout.is_empty(),
        "rejected input emitted C: {source}: {:?}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(
        error_lines(&output),
        expected_errors
            .iter()
            .map(|message| format!("error: {message}"))
            .collect::<Vec<_>>(),
        "{source}: {stderr}"
    );

    stderr
}

fn assert_accepted(source: &str, stem: &str) {
    let output = run(source, stem);

    assert!(
        output.status.success(),
        "{source}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !output.stdout.is_empty(),
        "accepted input emitted no C: {source}"
    );
}

#[test]
fn an_array_return_read_through_a_local_is_accepted() {
    let source = "fn make() -> [i32; 2] { let xs: [i32; 2] = [1, 2]; return xs; }\n\
                  fn main() -> i32 { let made: [i32; 2] = make(); return made[0]; }\n";
    assert_accepted(source, "array_return_read_through_local");
}

#[test]
fn an_array_literal_return_and_a_direct_call_read_are_accepted() {
    let source = "fn make() -> [i32; 2] { return [1, 2]; }\n\
                  fn main() -> i32 { return make()[0]; }\n";
    assert_accepted(source, "array_return_literal_and_call_read");
}

fn assert_location(stderr: &str, line: usize, column: usize, source_line: &str) {
    let location = format!(":{line}:{column}");
    assert!(
        stderr.lines().any(|rendered| rendered.ends_with(&location)),
        "missing location {location}: {stderr}"
    );
    let rendered_source = format!("{line} | {source_line}");
    assert!(
        stderr.lines().any(|rendered| rendered == rendered_source),
        "missing source line {rendered_source:?}: {stderr}"
    );
}

#[derive(Debug, PartialEq, Eq)]
struct RenderedDiagnostic {
    message: String,
    line: usize,
    column: usize,
    source_line: String,
    caret_width: usize,
}

fn rendered_diagnostics(stderr: &str) -> Vec<RenderedDiagnostic> {
    stderr
        .trim_end()
        .split("\n\n")
        .map(|chunk| {
            let lines = chunk.lines().collect::<Vec<_>>();
            assert_eq!(lines.len(), 5, "unexpected diagnostic chunk: {chunk:?}");

            let location = lines[1]
                .trim_start()
                .strip_prefix("--> ")
                .expect("diagnostic location");
            let (path_and_line, column) = location.rsplit_once(':').expect("diagnostic column");
            let (_, line) = path_and_line.rsplit_once(':').expect("diagnostic line");
            let (_, source_line) = lines[3]
                .split_once(" | ")
                .expect("rendered diagnostic source line");

            RenderedDiagnostic {
                message: lines[0].to_string(),
                line: line.parse().expect("numeric diagnostic line"),
                column: column.parse().expect("numeric diagnostic column"),
                source_line: source_line.to_string(),
                caret_width: lines[4]
                    .chars()
                    .filter(|character| *character == '^')
                    .count(),
            }
        })
        .collect()
}

fn assert_diagnostic_span(
    stderr: &str,
    message: &str,
    line: usize,
    column: usize,
    source_line: &str,
    caret_width: usize,
) {
    let expected = RenderedDiagnostic {
        message: format!("error: {message}"),
        line,
        column,
        source_line: source_line.to_string(),
        caret_width,
    };
    let diagnostics = rendered_diagnostics(stderr);

    assert!(
        diagnostics.contains(&expected),
        "missing diagnostic {expected:?}: {diagnostics:?}"
    );
}

#[test]
fn a_type_diagnostic_keeps_stdout_empty_and_exits_non_zero() {
    let output = run("fn main() -> i32 {\n    return true;\n}\n", "type_stdout");

    assert!(!output.status.success());
    assert!(
        output.stdout.is_empty(),
        "stdout: {:?}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(
        error_lines(&output),
        vec!["error: expected `i32`, found `bool`"]
    );
}

#[test]
fn a_type_diagnostic_renders_as_five_lines() {
    let output = run(
        "fn main() -> i32 {\n    return true;\n}\n",
        "type_five_lines",
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    // 診断チャンクどうしを分ける末尾の空行は構成に数えない
    let lines: Vec<&str> = stderr.trim_end().lines().collect();

    assert_eq!(lines.len(), 5, "{stderr:?}");
    assert_eq!(lines[0], "error: expected `i32`, found `bool`");
    assert!(lines[1].starts_with(" --> "), "{stderr:?}");
    assert_eq!(lines[2], "  |");
    assert_eq!(lines[3], "2 |     return true;");
    assert_eq!(lines[4], "  |            ^^^^");
}

#[test]
fn independent_type_mistakes_all_appear_in_one_run_in_source_order() {
    let source = concat!(
        "fn main() -> i32 {\n",
        "    let a: bool = 1;\n",
        "    let b: i32 = true;\n",
        "    return 0;\n",
        "}\n"
    );

    let output = run(source, "type_source_order");

    assert_eq!(
        error_lines(&output),
        vec![
            "error: expected `bool`, found `i32`",
            "error: expected `i32`, found `bool`",
        ]
    );
}

#[test]
fn a_syntax_error_gains_no_type_diagnostic() {
    // 構文が壊れた入力に型の診断を足すと、書き手はまず存在しない型の誤りを追うことになる
    let source = "fn main() -> i32 {\n    let x: i32 = ;\n    return true;\n}\n";

    let output = run(source, "type_after_syntax_error");
    let errors = error_lines(&output);

    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("expected an expression"), "{errors:?}");
}

#[test]
fn the_highest_ranked_cause_is_the_only_diagnostic() {
    // 同じ構文要素が複数の基準へ同時に違反したら、優先順位の最上位だけを出す
    for (source, stem, expected) in [
        (
            "fn main() -> i32 {\n    let x: f32 = 1.0f32 % 2i32;\n    return 0;\n}\n",
            "type_priority_remainder",
            "error: `%` does not accept `f32`",
        ),
        (
            "fn main() -> i32 {\n    let x: i16 = 300i8;\n    return 0;\n}\n",
            "type_priority_range",
            "error: `300` does not fit in `i8`",
        ),
    ] {
        let output = run(source, stem);

        assert_eq!(error_lines(&output), vec![expected], "{source}");
    }
}

#[test]
fn independently_faulty_children_keep_their_causes_without_a_parent_mismatch() {
    // 左右それぞれの値域違反が主診断。親の `+` は型の不一致を足さない
    let source = "fn main() -> i32 {\n    let x: i32 = 300i8 + 70000i16;\n    return 0;\n}\n";

    let output = run(source, "type_no_parent_cascade");

    assert_eq!(
        error_lines(&output),
        vec![
            "error: `300` does not fit in `i8`",
            "error: `70000` does not fit in `i16`",
        ]
    );
}

#[test]
fn a_name_that_failed_to_resolve_gains_no_type_diagnostic() {
    let source = "fn main() -> i32 {\n    let x: i32 = missing_a + missing_b;\n    return 0;\n}\n";

    let output = run(source, "type_no_cascade_from_names");

    assert_eq!(
        error_lines(&output),
        vec![
            "error: undefined variable `missing_a`",
            "error: undefined variable `missing_b`",
        ]
    );
}

#[test]
fn an_out_of_range_conversion_is_reported_at_the_whole_conversion() {
    let source = "fn main() -> i32 {\n    let x: u8 = -1 as u8;\n    return 0;\n}\n";

    let output = run(source, "type_cast_out_of_range");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = stderr.lines().collect();

    assert_eq!(lines[0], "error: `-1` does not fit in `u8`");
    // キャレットは変換式の全体を覆う
    assert_eq!(lines[4], "  |                 ^^^^^^^^");
}

#[test]
fn a_value_that_is_not_a_function_cannot_be_called() {
    // 診断が 1 件も無いまま gate を通ると、`1(2);` がそのまま C になる
    for (source, stem, expected) in [
        (
            "fn main() -> i32 {\n    1(2);\n    return 0;\n}\n",
            "call_integer",
            "error: `i32` is not callable",
        ),
        (
            "fn main() -> i32 {\n    true();\n    return 0;\n}\n",
            "call_bool",
            "error: `bool` is not callable",
        ),
        (
            concat!(
                "struct P { x: i32 }\n",
                "fn main() -> i32 {\n",
                "    let p: P = P { x: 1 };\n",
                "    p.x();\n",
                "    return 0;\n",
                "}\n"
            ),
            "call_member",
            "error: `i32` is not callable",
        ),
    ] {
        let output = run(source, stem);

        assert!(!output.status.success(), "{source}");
        assert!(output.stdout.is_empty(), "{source}");
        assert_eq!(error_lines(&output), vec![expected], "{source}");
    }
}

#[test]
fn a_callee_that_was_already_diagnosed_does_not_gain_a_second_diagnostic() {
    let source = "fn main() -> i32 {\n    missing(1);\n    return 0;\n}\n";

    let output = run(source, "call_missing_callee");

    assert_eq!(
        error_lines(&output),
        vec!["error: undefined function `missing`"]
    );
}

#[test]
fn a_unit_function_returning_a_value_reports_only_the_highest_ranked_cause() {
    // 不正な接尾辞は優先順位1、戻り値との不一致は優先順位5。同じ構文要素へ2件出さない
    for (source, stem, expected) in [
        (
            "fn wrapper() -> Unit {\n    return 42usize;\n}\nfn main() -> i32 { return 0; }\n",
            "unit_return_suffix",
            "error: `usize` is not a Cytlus type name",
        ),
        (
            concat!(
                "fn noop() { }\n",
                "fn wrapper() -> Unit {\n    return noop();\n}\n",
                "fn main() -> i32 { return 0; }\n"
            ),
            "unit_return_unit_call",
            "error: a function without a return type cannot return a value",
        ),
        (
            "fn wrapper() -> Unit {\n    return 1;\n}\nfn main() -> i32 { return 0; }\n",
            "unit_return_plain",
            "error: a function without a return type cannot return a value",
        ),
    ] {
        let output = run(source, stem);

        assert_eq!(error_lines(&output), vec![expected], "{source}");
    }
}

#[test]
fn an_if_written_where_a_value_is_needed_is_accepted() {
    for (source, stem) in [
        (
            "fn main() -> i32 { let x: i32 = if true { 1 } else { 2 }; return 0; }\n",
            "value_if_let",
        ),
        (
            "fn main() -> i32 { return if true { 1 } else { 2 }; }\n",
            "value_if_return",
        ),
    ] {
        let output = run(source, stem);
        assert!(
            output.status.success(),
            "{source}: {:?}",
            error_lines(&output)
        );
        assert!(!output.stdout.is_empty(), "{source}: no C");
    }
}

#[test]
fn an_if_used_as_a_statement_stays_accepted() {
    let source = "fn main() -> i32 { if true { return 1; } else { return 2; } }\n";

    let output = run(source, "statement_if_still_ok");

    assert!(output.status.success(), "{:?}", error_lines(&output));
}

#[test]
fn an_unresolved_return_type_does_not_reject_a_unit_value() {
    let source = concat!(
        "fn noop() -> Unit {}\n",
        "fn bad() -> Missing { return noop(); }\n",
        "fn main() -> i32 { return 0; }\n"
    );

    let output = run(source, "unknown_return_unit_value");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        error_lines(&output),
        vec!["error: undefined type name `Missing`"]
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains("unknown_return_unit_value.cyt:2:13"));
}

#[test]
fn an_unresolved_return_type_does_not_add_a_return_side_diagnostic() {
    // 戻り値型が決まらない関数は宣言時に診断済み。値が正常なら 1 件のまま
    let source = concat!(
        "fn bad() -> Missing { return 1; }\n",
        "fn main() -> i32 { return 0; }\n"
    );

    let output = run(source, "unknown_return_plain_value");

    assert_eq!(
        error_lines(&output),
        vec!["error: undefined type name `Missing`"]
    );
}

#[test]
fn pending_shift_counts_default_to_i32_before_range_diagnosis() {
    for (operator, stem) in [("<<", "shl"), (">>", "shr")] {
        for count in [40, 50] {
            let source_line = format!("    let z = 1 {operator} {count};");
            let source = format!("fn main() -> i32 {{\n{source_line}\n    return 0;\n}}\n");
            let message =
                format!("shift count `{count}` is out of range for `i32`: expected 0 to 31");
            let stderr = assert_rejected(
                &source,
                &format!("shift_pending_default_{count}_{stem}"),
                &[&message],
            );
            let column = source_line
                .rfind(&count.to_string())
                .expect("count literal")
                + 1;

            assert_location(&stderr, 2, column, &source_line);
            assert_diagnostic_span(&stderr, &message, 2, column, &source_line, 2);
        }
    }
}

#[test]
fn pending_shift_counts_take_comparison_and_annotation_types() {
    for (operator, stem) in [("<<", "shl"), (">>", "shr")] {
        let compared_as_u64 = format!(
            "fn compare(y: u64) -> bool {{ return (1 {operator} 40) < y; }}\n\
             fn main() -> i32 {{ return 0; }}\n"
        );
        assert_accepted(
            &compared_as_u64,
            &format!("shift_pending_compare_u64_{stem}"),
        );

        let compared_as_u8 = format!(
            "fn compare(y: u8) -> bool {{ return (1 {operator} 8) < y; }}\n\
             fn main() -> i32 {{ return 0; }}\n"
        );
        let stderr = assert_rejected(
            &compared_as_u8,
            &format!("shift_pending_compare_u8_{stem}"),
            &["shift count `8` is out of range for `u8`: expected 0 to 7"],
        );
        let source_line = compared_as_u8
            .lines()
            .next()
            .expect("comparison source line");
        assert_location(
            &stderr,
            1,
            source_line.rfind('8').expect("count literal") + 1,
            source_line,
        );
        assert_diagnostic_span(
            &stderr,
            "shift count `8` is out of range for `u8`: expected 0 to 7",
            1,
            source_line.rfind('8').expect("count literal") + 1,
            source_line,
            1,
        );

        let annotated =
            format!("fn main() -> i32 {{\n    let x: u64 = 1 {operator} 40;\n    return 0;\n}}\n");
        assert_accepted(&annotated, &format!("shift_annotated_u64_{stem}"));
    }
}

#[test]
fn accepted_shift_paths_do_not_extend_constant_folding() {
    for (operator, stem) in [("<<", "shl"), (">>", "shr")] {
        let returned = format!(
            "fn shifted() -> i32 {{ return 1 {operator} 3; }}\n\
             fn main() -> i32 {{ return shifted(); }}\n"
        );
        assert_accepted(&returned, &format!("shift_return_context_{stem}"));

        let known =
            format!("fn main() -> i32 {{\n    let x: i8 = 1i8 {operator} 7;\n    return 0;\n}}\n");
        assert_accepted(&known, &format!("shift_known_in_range_{stem}"));

        let variable = format!(
            "fn shift(x: i8, n: i8) -> i8 {{ return x {operator} n; }}\n\
             fn main() -> i32 {{ return 0; }}\n"
        );
        assert_accepted(&variable, &format!("shift_variable_count_{stem}"));

        let call = format!(
            "fn count() -> i8 {{ return 7i8; }}\n\
             fn main() -> i32 {{ let x: i8 = 1i8 {operator} count(); return 0; }}\n"
        );
        assert_accepted(&call, &format!("shift_call_count_{stem}"));

        let binary =
            format!("fn main() -> i32 {{\n    let x = 1 {operator} (1 + 2);\n    return x;\n}}\n");
        assert_accepted(&binary, &format!("shift_binary_count_{stem}"));
    }
}

#[test]
fn known_shift_failures_keep_the_highest_ranked_diagnostic() {
    for (operator, stem) in [("<<", "shl"), (">>", "shr")] {
        let cases = [
            (
                format!(
                    "fn main() -> i32 {{\n    let x: u8 = 1u8 {operator} 8;\n    return 0;\n}}\n"
                ),
                format!("shift_known_u8_count_{stem}"),
                "shift count `8` is out of range for `u8`: expected 0 to 7",
            ),
            (
                format!(
                    "fn main() -> i32 {{\n    let x: i32 = 1i32 {operator} 32;\n    return 0;\n}}\n"
                ),
                format!("shift_known_i32_count_{stem}"),
                "shift count `32` is out of range for `i32`: expected 0 to 31",
            ),
            (
                format!(
                    "fn main() -> i32 {{\n    let x: i32 = 1i32 {operator} -1;\n    return 0;\n}}\n"
                ),
                format!("shift_known_i32_negative_{stem}"),
                "shift count `-1` is out of range for `i32`: expected 0 to 31",
            ),
            (
                format!(
                    "fn main() -> i32 {{\n    let x: u8 = 1u8 {operator} -1;\n    return 0;\n}}\n"
                ),
                format!("shift_unsigned_negative_{stem}"),
                "unary `-` does not accept `u8`",
            ),
            (
                format!(
                    "fn main() -> i32 {{\n    let x: i8 = 1i8 {operator} 8i32;\n    return 0;\n}}\n"
                ),
                format!("shift_type_mismatch_{stem}"),
                "expected `i8`, found `i32`",
            ),
            (
                format!(
                    "fn main() -> i32 {{\n    let x: i8 = 1i8 {operator} 200;\n    return 0;\n}}\n"
                ),
                format!("shift_literal_fit_{stem}"),
                "`200` does not fit in `i8`",
            ),
            (
                format!(
                    "fn main() -> i32 {{\n    let x: i8 = 1i8 {operator} -129;\n    return 0;\n}}\n"
                ),
                format!("shift_negative_literal_fit_{stem}"),
                "`-129` does not fit in `i8`",
            ),
        ];

        for (source, case_stem, expected) in cases {
            let stderr = assert_rejected(&source, &case_stem, &[expected]);
            if expected.starts_with("shift count `8`") {
                let source_line = format!("    let x: u8 = 1u8 {operator} 8;");
                let column = source_line.rfind('8').expect("count literal") + 1;
                assert_location(&stderr, 2, column, &source_line);
                assert_diagnostic_span(&stderr, expected, 2, column, &source_line, 1);
            } else if expected.starts_with("shift count `32`") {
                let source_line = format!("    let x: i32 = 1i32 {operator} 32;");
                let column = source_line.rfind("32").expect("count literal") + 1;
                assert_location(&stderr, 2, column, &source_line);
                assert_diagnostic_span(&stderr, expected, 2, column, &source_line, 2);
            } else if expected.starts_with("shift count `-1`") {
                let source_line = format!("    let x: i32 = 1i32 {operator} -1;");
                let column = source_line.find("-1").expect("negative count") + 1;
                assert_location(&stderr, 2, column, &source_line);
                assert_diagnostic_span(&stderr, expected, 2, column, &source_line, 2);
            } else if expected.starts_with("`200`") {
                let source_line = format!("    let x: i8 = 1i8 {operator} 200;");
                let column = source_line.rfind("200").expect("literal") + 1;
                assert_diagnostic_span(&stderr, expected, 2, column, &source_line, 3);
            } else if expected.starts_with("`-129`") {
                let source_line = format!("    let x: i8 = 1i8 {operator} -129;");
                let column = source_line.find("-129").expect("negative literal") + 1;
                assert_location(&stderr, 2, column, &source_line);
                assert_diagnostic_span(&stderr, expected, 2, column, &source_line, 4);
            }
        }
    }
}

#[test]
fn float_shift_diagnostics_stay_at_the_operator_and_do_not_panic() {
    for (operator, stem) in [("<<", "shl"), (">>", "shr")] {
        let cases = [
            ("1.0", "2.0", "f64", 17usize, "float64"),
            ("1.0f32", "2.0f32", "f32", 20usize, "float32"),
            ("1", "2.0", "f64", 15usize, "mixed_right"),
            ("1.0", "2", "f64", 17usize, "mixed_left"),
        ];

        for (left, right, ty, column, case_name) in cases {
            let source_line = format!("    let x = {left} {operator} {right};");
            let source = format!("fn main() -> i32 {{\n{source_line}\n    return 0;\n}}\n");
            let stderr = assert_rejected(
                &source,
                &format!("shift_{case_name}_{stem}"),
                &[&format!("`{operator}` does not accept `{ty}`")],
            );

            assert_location(&stderr, 2, column, &source_line);
            assert_diagnostic_span(
                &stderr,
                &format!("`{operator}` does not accept `{ty}`"),
                2,
                column,
                &source_line,
                2,
            );
        }

        let source_line = format!("    let x: i32 = 1.0 {operator} 2.0;");
        let source = format!("fn main() -> i32 {{\n{source_line}\n    return 0;\n}}\n");
        let stderr = assert_rejected(
            &source,
            &format!("shift_expected_i32_float_{stem}"),
            &[&format!("`{operator}` does not accept `f64`")],
        );
        assert_location(&stderr, 2, 22, &source_line);
        assert_diagnostic_span(
            &stderr,
            &format!("`{operator}` does not accept `f64`"),
            2,
            22,
            &source_line,
            2,
        );
    }
}

#[test]
fn aggregate_shift_operands_are_each_rejected_without_panicking() {
    for (operator, stem) in [("<<", "shl"), (">>", "shr")] {
        for (ty, case_name, diagnostic_line, source) in [
            (
                "Pair",
                "struct",
                5,
                format!(
                    "struct Pair {{ value: i32 }}\nfn main() -> i32 {{\n    let left: Pair = Pair {{ value: 1 }};\n    let right: Pair = Pair {{ value: 2 }};\n    left {operator} right;\n    return 0;\n}}\n"
                ),
            ),
            (
                "[i32; 1]",
                "array",
                4,
                format!(
                    "fn main() -> i32 {{\n    let left: [i32; 1] = [1];\n    let right: [i32; 1] = [2];\n    left {operator} right;\n    return 0;\n}}\n"
                ),
            ),
        ] {
            let source_line = format!("    left {operator} right;");
            let message = format!("`{operator}` does not accept `{ty}`");
            let stderr = assert_rejected(
                &source,
                &format!("shift_{case_name}_operands_{stem}"),
                &[&message, &message],
            );
            let left_column = source_line.find("left").expect("left operand") + 1;
            let right_column = source_line.find("right").expect("right operand") + 1;

            assert_location(&stderr, diagnostic_line, left_column, &source_line);
            assert_location(&stderr, diagnostic_line, right_column, &source_line);
            assert_diagnostic_span(
                &stderr,
                &message,
                diagnostic_line,
                left_column,
                &source_line,
                "left".len(),
            );
            assert_diagnostic_span(
                &stderr,
                &message,
                diagnostic_line,
                right_column,
                &source_line,
                "right".len(),
            );
        }
    }
}

#[test]
fn boolean_shift_diagnostics_point_to_both_operands() {
    for (operator, stem) in [("<<", "shl"), (">>", "shr")] {
        let source_line = format!("    let x = true {operator} false;");
        let source = format!("fn main() -> i32 {{\n{source_line}\n    return 0;\n}}\n");
        let message = format!("`{operator}` does not accept `bool`");
        let stderr = assert_rejected(
            &source,
            &format!("shift_boolean_operands_{stem}"),
            &[&message, &message],
        );

        assert_location(&stderr, 2, 13, &source_line);
        assert_location(&stderr, 2, 21, &source_line);
        let lines = stderr.lines().collect::<Vec<_>>();
        assert!(lines.contains(&"  |             ^^^^"), "{stderr}");
        assert!(lines.contains(&"  |                     ^^^^^"), "{stderr}");
    }
}

#[test]
fn shift_count_diagnostics_suppress_context_and_group_cascades() {
    for (operator, stem) in [("<<", "shl"), (">>", "shr")] {
        let count_error = "shift count `40` is out of range for `i32`: expected 0 to 31";

        let boolean_context =
            format!("fn main() -> i32 {{\n    let b: bool = 1 {operator} 40;\n    return 0;\n}}\n");
        let stderr = assert_rejected(
            &boolean_context,
            &format!("shift_bool_context_{stem}"),
            &[count_error],
        );
        let source_line = boolean_context
            .lines()
            .nth(1)
            .expect("boolean-context source line");
        let column = source_line.find("40").expect("count literal") + 1;
        assert_diagnostic_span(&stderr, count_error, 2, column, source_line, 2);

        let annotated = format!(
            "fn main() -> i32 {{\n    let z: i32 = (1 {operator} 40) + 3000000000;\n    return 0;\n}}\n"
        );
        let stderr = assert_rejected(
            &annotated,
            &format!("shift_annotated_group_{stem}"),
            &[count_error],
        );
        let source_line = annotated
            .lines()
            .nth(1)
            .expect("annotated-group source line");
        let column = source_line.find("40").expect("count literal") + 1;
        assert_diagnostic_span(&stderr, count_error, 2, column, source_line, 2);

        let unannotated = format!(
            "fn main() -> i32 {{\n    let z = (1 {operator} 40) + 3000000000;\n    return 0;\n}}\n"
        );
        assert_rejected(
            &unannotated,
            &format!("shift_unannotated_group_{stem}"),
            &["`3000000000` does not fit in `i32` and needs a type annotation"],
        );

        let multiple = format!(
            "fn main() -> i32 {{\n    let z = (1 {operator} 40) + (1 {operator} 50);\n    return 0;\n}}\n"
        );
        let output = run(&multiple, &format!("shift_multiple_bad_counts_{stem}"));
        let stderr = String::from_utf8_lossy(&output.stderr);
        let errors = error_lines(&output);
        let permitted = [
            "error: shift count `40` is out of range for `i32`: expected 0 to 31",
            "error: shift count `50` is out of range for `i32`: expected 0 to 31",
        ];
        assert!(!output.status.success(), "{multiple}");
        assert!(output.stdout.is_empty(), "{multiple}");
        assert!((1..=2).contains(&errors.len()), "{multiple}: {errors:?}");
        assert!(
            errors
                .iter()
                .all(|error| permitted.contains(&error.as_str())),
            "{multiple}: {errors:?}"
        );
        if errors.len() == 2 {
            assert_ne!(errors[0], errors[1], "{multiple}: {errors:?}");
        }

        let source_line = multiple.lines().nth(1).expect("multiple-count source line");
        let diagnostics = rendered_diagnostics(&stderr);
        assert_eq!(diagnostics.len(), errors.len(), "{multiple}: {stderr}");
        for diagnostic in diagnostics {
            let (count, column) = if diagnostic.message == permitted[0] {
                ("40", source_line.find("40").expect("40 literal") + 1)
            } else {
                ("50", source_line.find("50").expect("50 literal") + 1)
            };
            assert_eq!(diagnostic.line, 2, "{count}: {diagnostic:?}");
            assert_eq!(diagnostic.column, column, "{count}: {diagnostic:?}");
            assert_eq!(
                diagnostic.source_line, source_line,
                "{count}: {diagnostic:?}"
            );
            assert_eq!(diagnostic.caret_width, 2, "{count}: {diagnostic:?}");
        }
    }
}

#[test]
fn unsupported_character_position_diagnostic_is_kept() {
    let source_line = "    let x = 1 @ 2;".to_string();
    let source = format!("fn main() -> i32 {{\n{source_line}\n    return 0;\n}}\n");
    let stderr = assert_rejected(
        &source,
        "unsupported_character_at",
        &["unknown character `@`"],
    );

    let column = source_line.find('@').expect("@ literal in source line") + 1;
    assert_location(&stderr, 2, column, &source_line);
}

#[test]
fn bitwise_expressions_are_accepted_and_emit_c() {
    // design.md「字句の移行」: 終了コード0・診断なし・C出力ありを、4演算子それぞれで
    // 確認する。
    for (operator, stem) in [("&", "and"), ("|", "or"), ("^", "xor")] {
        let source = format!(
            "fn main() -> i32 {{\n    let x: u8 = 3u8 {operator} 5u8;\n    return 0;\n}}\n"
        );
        assert_accepted(&source, &format!("bitwise_binary_{stem}"));
    }

    let prefix_source = "fn main() -> i32 {\n    let x: u8 = ~3u8;\n    return 0;\n}\n";
    assert_accepted(prefix_source, "bitwise_prefix_not");
}

#[test]
fn compound_shift_assignments_reach_semantic_analysis() {
    for (operator, stem) in [("<<=", "shl"), (">>=", "shr")] {
        let source_line = format!("    x {operator} 2;");
        let source =
            format!("fn main() -> i32 {{\n    let x: i32 = 1;\n{source_line}\n    return 0;\n}}\n");
        let stderr = assert_rejected(
            &source,
            &format!("shift_compound_assignment_{stem}"),
            &["cannot assign to immutable variable `x`"],
        );

        assert_location(&stderr, 3, 5, &source_line);
    }
}

#[test]
fn compound_bitwise_assignments_reach_semantic_analysis() {
    for (operator, stem) in [("&=", "and"), ("|=", "or"), ("^=", "xor")] {
        let source_line = format!("    x {operator} 2;");
        let source =
            format!("fn main() -> i32 {{\n    let x: i32 = 1;\n{source_line}\n    return 0;\n}}\n");
        let stderr = assert_rejected(
            &source,
            &format!("bitwise_compound_assignment_{stem}"),
            &["cannot assign to immutable variable `x`"],
        );

        assert_location(&stderr, 3, 5, &source_line);
    }
}

/// 1 件だけの診断を、文言・位置・下線幅まで完全一致で固定する。
fn assert_single_diagnostic(
    source: &str,
    stem: &str,
    message: &str,
    line: usize,
    column: usize,
    caret_width: usize,
) {
    let stderr = assert_rejected(source, stem, &[message]);
    let source_line = source.lines().nth(line - 1).expect("source line");

    assert_diagnostic_span(&stderr, message, line, column, source_line, caret_width);
    assert_eq!(rendered_diagnostics(&stderr).len(), 1, "{stderr}");
}

const TAKE2: &str = "fn take(xs: [i32; 2]) -> i32 { return xs[0]; }\n";

#[test]
fn an_array_argument_of_the_wrong_type_is_reported_at_the_argument() {
    for (stem, decl, message) in [
        (
            "element_type",
            "let ys: [i64; 2] = [1, 2];",
            "expected `[i32; 2]`, found `[i64; 2]`",
        ),
        (
            "outer_length",
            "let ys: [i32; 3] = [1, 2, 3];",
            "expected `[i32; 2]`, found `[i32; 3]`",
        ),
    ] {
        let source = format!("{TAKE2}fn main() -> i32 {{\n    {decl}\n    return take(ys);\n}}\n");
        assert_single_diagnostic(&source, &format!("array_arg_{stem}"), message, 4, 17, 2);
    }
}

#[test]
fn an_array_argument_differing_only_in_the_inner_length_is_reported() {
    let source = "fn take(xs: [[i32; 2]; 2]) -> i32 { return xs[0][0]; }\n\
                  fn main() -> i32 {\n    let m: [[i32; 3]; 2] = [[1, 2, 3], [4, 5, 6]];\n    return take(m);\n}\n";
    assert_single_diagnostic(
        source,
        "array_arg_inner_length",
        "expected `[[i32; 2]; 2]`, found `[[i32; 3]; 2]`",
        4,
        17,
        1,
    );
}

#[test]
fn an_array_literal_argument_with_a_wrong_length_is_reported_at_the_literal() {
    let source = format!("{TAKE2}fn main() -> i32 {{\n    return take([1, 2, 3]);\n}}\n");
    assert_single_diagnostic(
        &source,
        "array_literal_arg_length",
        "expected 2 elements, found 3",
        3,
        17,
        9,
    );
}

#[test]
fn a_nested_array_literal_argument_reports_the_inner_literal_with_the_wrong_length() {
    let source = "fn take(xs: [[i32; 2]; 2]) -> i32 { return xs[0][0]; }\n\
                  fn main() -> i32 {\n    return take([[1, 2], [3, 4, 5]]);\n}\n";
    assert_single_diagnostic(
        source,
        "array_literal_arg_inner_length",
        "expected 2 elements, found 3",
        3,
        26,
        9,
    );
}

#[test]
fn an_array_literal_argument_with_a_wrong_element_type_is_reported_at_the_element() {
    let source =
        format!("{TAKE2}fn main() -> i32 {{\n    let a: i64 = 1;\n    return take([a, 2]);\n}}\n");
    assert_single_diagnostic(
        &source,
        "array_literal_arg_element",
        "expected `i32`, found `i64`",
        4,
        18,
        1,
    );
}

#[test]
fn an_array_return_of_the_wrong_type_is_reported_at_the_returned_value() {
    let place = "fn f() -> [i32; 2] {\n    let values: [i32; 3] = [1, 2, 3];\n    return values;\n}\nfn main() -> i32 { return 0; }\n";
    assert_single_diagnostic(
        place,
        "array_return_place",
        "expected `[i32; 2]`, found `[i32; 3]`",
        3,
        12,
        6,
    );

    let length = "fn f() -> [i32; 2] {\n    return [1, 2, 3];\n}\nfn main() -> i32 { return 0; }\n";
    assert_single_diagnostic(
        length,
        "array_return_literal_length",
        "expected 2 elements, found 3",
        2,
        12,
        9,
    );

    let element = "fn f() -> [i32; 2] {\n    let a: i64 = 1;\n    return [a, 2];\n}\nfn main() -> i32 { return 0; }\n";
    assert_single_diagnostic(
        element,
        "array_return_literal_element",
        "expected `i32`, found `i64`",
        3,
        13,
        1,
    );
}

#[test]
fn a_call_result_of_the_wrong_type_is_reported_at_the_call_in_every_position() {
    const MAKE: &str = "fn make() -> [i32; 2] { return [1, 2]; }\n";
    const MISMATCH: &str = "expected `[i32; 3]`, found `[i32; 2]`";
    for (stem, body, line, column) in [
        (
            "let",
            "fn main() -> i32 {\n    let v: [i32; 3] = make();\n    return 0;\n}\n",
            3,
            23,
        ),
        (
            "assign",
            "fn main() -> i32 {\n    let mut v: [i32; 3] = [1, 2, 3];\n    v = make();\n    return 0;\n}\n",
            4,
            9,
        ),
        (
            "argument",
            "fn take(xs: [i32; 3]) -> i32 { return xs[0]; }\nfn main() -> i32 {\n    return take(make());\n}\n",
            4,
            17,
        ),
        (
            "return",
            "fn f() -> [i32; 3] {\n    return make();\n}\nfn main() -> i32 { return 0; }\n",
            3,
            12,
        ),
    ] {
        let source = format!("{MAKE}{body}");
        assert_single_diagnostic(
            &source,
            &format!("call_result_{stem}"),
            MISMATCH,
            line,
            column,
            6,
        );
    }
}

#[test]
fn an_unannotated_let_takes_the_array_return_type_of_the_call() {
    // 注釈のない `let` の型が `[i32; 2]` でなければ、この不一致は出ない。
    let source = "fn make() -> [i32; 2] { return [1, 2]; }\n\
                  fn take(xs: [i32; 3]) -> i32 { return xs[0]; }\n\
                  fn main() -> i32 {\n    let v = make();\n    return take(v);\n}\n";
    assert_single_diagnostic(
        source,
        "call_result_unannotated_let",
        "expected `[i32; 3]`, found `[i32; 2]`",
        5,
        17,
        1,
    );
}

#[test]
fn a_call_result_cannot_be_assigned_to_an_immutable_local() {
    let source = "fn make() -> [i32; 2] { return [1, 2]; }\n\
                  fn main() -> i32 {\n    let v: [i32; 2] = [0, 0];\n    v = make();\n    return 0;\n}\n";
    assert_single_diagnostic(
        source,
        "call_result_to_immutable_local",
        "cannot assign to immutable variable `v`",
        4,
        5,
        1,
    );
}

#[test]
fn assignments_to_an_array_parameter_are_rejected_at_the_target() {
    for (stem, params, statement, message, width) in [
        (
            "itself",
            "xs: [i32; 2], ys: [i32; 2]",
            "xs = ys;",
            "cannot assign to parameter `xs`; parameters are immutable",
            2,
        ),
        (
            "element",
            "xs: [i32; 2]",
            "xs[0] = 1;",
            "cannot assign to a field or element of parameter `xs`; parameters are immutable",
            5,
        ),
        (
            "row",
            "m: [[i32; 2]; 2], row: [i32; 2]",
            "m[0] = row;",
            "cannot assign to a field or element of parameter `m`; parameters are immutable",
            4,
        ),
    ] {
        let source = format!(
            "fn f({params}) -> i32 {{\n    {statement}\n    return 0;\n}}\nfn main() -> i32 {{ return 0; }}\n"
        );
        assert_single_diagnostic(
            &source,
            &format!("array_parameter_assign_{stem}"),
            message,
            2,
            5,
            width,
        );
    }
}

#[test]
fn mutable_parameter_and_array_equality_stay_rejected_for_array_types() {
    assert_single_diagnostic(
        "fn f(mut xs: [i32; 2]) -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n",
        "array_mut_parameter",
        "mutable parameter is unsupported",
        1,
        6,
        3,
    );

    // 両オペランドがそれぞれ拒否される既存の挙動
    let source = "fn f(xs: [i32; 2], ys: [i32; 2]) -> bool { return xs == ys; }\nfn main() -> i32 { return 0; }\n";
    let stderr = assert_rejected(
        source,
        "array_equality",
        &[
            "`==` does not accept `[i32; 2]`",
            "`==` does not accept `[i32; 2]`",
        ],
    );
    let source_line = source.lines().next().expect("source line");
    let spans: Vec<_> = rendered_diagnostics(&stderr)
        .into_iter()
        .map(|d| (d.line, d.column, d.source_line, d.caret_width))
        .collect();
    assert_eq!(
        spans,
        [
            (1, 51, source_line.to_string(), 2),
            (1, 57, source_line.to_string(), 2)
        ]
    );
}
