use std::{collections::BTreeSet, fs, path::Path, process::Command};

const EVALUATION_ORDER: &str = include_str!("std_core_functions/matrix/evaluation-order.cyt");
const BOUNDS_TRAP: &str = include_str!("std_core_functions/matrix/bounds-trap.cyt");

fn generate(case: &str, source: &str, support: Option<&str>, freestanding: bool) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("std_core_functions")
        .join(case)
        .join(if freestanding {
            "freestanding"
        } else {
            "hosted"
        });
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.cyt"), source).unwrap();
    if let Some(support) = support {
        fs::write(dir.join("support.cyt"), support).unwrap();
    }
    let mut cli = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
    cli.current_dir(&dir);
    if freestanding {
        cli.arg("--freestanding");
    }
    let output = cli.arg("main.cyt").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{case}: {output:?}");
    assert!(output.stderr.is_empty(), "{case}: {output:?}");
    fs::write(dir.join("generated.c"), &output.stdout).unwrap();
    for compiler in ["gcc", "clang"] {
        let mut cc = Command::new(compiler);
        cc.current_dir(&dir).args([
            "-std=c99",
            "-pedantic-errors",
            "-Werror=implicit-function-declaration",
            "-Werror=unused-function",
            "-Werror=parentheses",
            "-Werror=unused-label",
            "-Wall",
            "-Wextra",
            "-Werror",
        ]);
        if freestanding {
            cc.args(["-ffreestanding", "-fno-builtin"]);
        }
        let compiled = cc
            .args(["-c", "generated.c", "-o", &format!("{compiler}.o")])
            .output()
            .unwrap();
        assert!(
            compiled.status.success() && compiled.stderr.is_empty(),
            "{dir:?} with {compiler}: {compiled:?}"
        );
    }
    String::from_utf8(output.stdout)
        .unwrap()
        .replace("\r\n", "\n")
}

fn function_name(signature: &str) -> Option<&str> {
    signature.split_once('(')?.0.split_whitespace().next_back()
}

fn function_body<'a>(c: &'a str, name: &str) -> &'a str {
    let signature = c
        .lines()
        .find(|line| line.ends_with(" {") && function_name(line) == Some(name))
        .unwrap_or_else(|| panic!("missing definition of {name}:\n{c}"));
    let (_, definition) = c.split_once(signature).unwrap();
    definition.split_once("\n}").unwrap().0
}

fn generic_symbols<'a>(c: &'a str, ty: &str, arity: usize, ending: &str) -> Vec<&'a str> {
    let prefix = format!("{ty} ");
    let suffix = format!("){ending}");
    c.lines()
        .filter_map(|line| {
            let signature = line.strip_prefix("static ").unwrap_or(line);
            let (name, parameters) = signature.strip_prefix(&prefix)?.split_once('(')?;
            let types = parameters
                .strip_suffix(&suffix)?
                .split(',')
                .map(|parameter| parameter.split_whitespace().next());
            (name.starts_with("cytlus_generic_fn_")
                && types.eq(std::iter::repeat_n(Some(ty), arity)))
            .then_some(name)
        })
        .collect()
}

fn assert_in_order(mut c: &str, fragments: &[&str]) {
    for fragment in fragments {
        c = c
            .split_once(fragment)
            .unwrap_or_else(|| panic!("expected {fragment:?} in remaining C:\n{c}"))
            .1;
    }
}

#[test]
fn propagation_returns_before_the_later_argument_and_std_call() {
    for freestanding in [false, true] {
        let c = generate("evaluation-order", EVALUATION_ORDER, None, freestanding);
        let min = generic_symbols(&c, "i32", 2, " {");
        let [min] = min.as_slice() else {
            panic!("expected one min<i32> definition: {min:?}");
        };
        let call = format!("{min}(");
        let body = function_body(&c, "min_after_try");
        let (before, guard) = body.split_once("    if (").unwrap();
        let (failure, success) = guard.split_once("\n    }\n").unwrap();
        let (condition, returned) = failure.split_once(") {\n").unwrap();
        assert!(before.contains(" = first(present);"), "{body}");
        assert!(condition.ends_with(".cytlus_tag == UINT64_C(0)"), "{body}");
        assert!(returned.trim_start().starts_with("return ("), "{body}");
        assert_eq!(returned.lines().count(), 1, "{body}");
        assert_in_order(
            success,
            &[
                ".cytlus_payload.",
                &call,
                "argument(81, 42));",
                "record(82);",
            ],
        );
        assert_eq!(body.matches(&call).count(), 1, "{body}");
        assert_eq!(body.matches("argument(").count(), 1, "{body}");
    }
}

#[test]
fn bounds_trap_does_not_resume_argument_evaluation() {
    let c = generate("bounds-trap", BOUNDS_TRAP, None, true);
    let clamp = generic_symbols(&c, "i32", 3, " {");
    let [clamp] = clamp.as_slice() else {
        panic!("expected one clamp<i32> definition: {clamp:?}");
    };
    let call = format!("{clamp}(");
    let main = function_body(&c, "main");
    // コンマ演算子で添字検査を先に完了させ、最後の引数は関数本体に入る前に評価する
    assert_in_order(
        main,
        &[
            "return ",
            "[cytlus_index_i64(i, 1u)], ",
            " = cytlus_lo(), ",
            &call,
            "cytlus_hi());",
        ],
    );
    for callee in ["cytlus_index_i64(", "cytlus_lo(", "cytlus_hi(", &call] {
        assert_eq!(main.matches(callee).count(), 1, "{main}");
    }
    let index = function_body(&c, "cytlus_index_i64");
    assert_in_order(
        index,
        &[
            "if (index < 0 || (uint64_t)index >= length) { cytlus_trap(); }",
            "return (uint64_t)index;",
        ],
    );
    assert!(c.contains("static void cytlus_trap(void) { cytlus_trap_handler(); for (;;) {} }"));
}

#[test]
fn min_instances_are_shared_and_emitted_only_when_reachable() {
    let root = "
import std;
import support;

#[export] fn root_min(a: i32, b: i32, c: i32) -> i32 {
    let low = std.min::<i32>(a, b);
    return std.min::<i32>(low, c);
}
";
    let support = "
import std;

pub fn wide_min(a: i64, b: i64) -> i64 {
    return std.min::<i64>(a, b);
}
";
    let control = format!(
        "{root}
#[export] fn root_wide_min(a: i64, b: i64) -> i64 {{
    return support.wide_min(a, b);
}}
"
    );
    for freestanding in [false, true] {
        for (case, source, reaches_wide) in [
            ("unreachable", root, false),
            ("reachable", control.as_str(), true),
        ] {
            let c = generate(case, source, Some(support), freestanding);
            let min32 = generic_symbols(&c, "i32", 2, ";");
            assert_eq!(min32.len(), 1, "{case}: {c}");
            assert_eq!(generic_symbols(&c, "i32", 2, " {"), min32, "{case}: {c}");
            let call32 = format!("{}(", min32[0]);
            assert_eq!(function_body(&c, "root_min").matches(&call32).count(), 2);

            let min64 = generic_symbols(&c, "i64", 2, ";");
            assert_eq!(min64.len(), usize::from(reaches_wide), "{case}: {c}");
            assert_eq!(generic_symbols(&c, "i64", 2, " {"), min64, "{case}: {c}");
            if let [min64] = min64.as_slice() {
                let call64 = format!("{min64}(");
                assert!(function_body(&c, "root_wide_min").contains("return wide_min("));
                assert_eq!(function_body(&c, "wide_min").matches(&call64).count(), 1);
            }
        }
    }
}

fn call_names(c: &str) -> BTreeSet<&str> {
    c.split_inclusive('(')
        .filter_map(|part| {
            part.strip_suffix('(')?
                .trim_end()
                .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .next()
        })
        .filter(|name| !matches!(*name, "" | "if" | "return" | "UINT64_C"))
        .collect()
}

#[test]
fn bundled_std_functions_need_no_libc_or_runtime_calls() {
    let source = "
import std;

#[export] fn standard_only() -> i32 {
    let mut a = std.min::<i32>(42, 80);
    let mut b = std.max::<i32>(2, 9);
    std.swap::<i32>(&mut a, &mut b);
    let bounded = std.clamp::<i32>(b, 0, 70);
    let some = std.Option::<i32>::Some(bounded);
    let none = std.Option::<i32>::None();
    if !std.is_some::<i32>(&some) || !std.is_none::<i32>(&none) { return 1; }
    let result = std.ok_or::<i32, i32>(some, 10);
    let err = std.Result::<i32, i32>::Err(11);
    if !std.is_ok::<i32, i32>(&result) || !std.is_err::<i32, i32>(&err) { return 2; }
    return std.unwrap_or::<i32>(std.ok::<i32, i32>(result), a);
}
";
    for freestanding in [false, true] {
        let c = generate("std-only", source, None, freestanding);
        if freestanding {
            let mut includes: Vec<_> = c
                .lines()
                .filter_map(|line| line.trim_start().strip_prefix('#'))
                .filter_map(|directive| directive.trim_start().strip_prefix("include"))
                .map(str::trim)
                .collect();
            includes.sort_unstable();
            assert_eq!(includes, ["<stdbool.h>", "<stdint.h>"]);
        }
        let definitions: BTreeSet<_> = c
            .lines()
            .filter(|line| line.ends_with(" {"))
            .filter_map(function_name)
            .filter(|name| name.starts_with("cytlus_generic_fn_"))
            .collect();
        assert_eq!(definitions.len(), 11, "{c}");
        assert_eq!(
            call_names(function_body(&c, "standard_only")),
            definitions,
            "{c}"
        );
        let mut allowed = definitions;
        allowed.insert("standard_only");
        assert_eq!(call_names(&c), allowed, "{c}");
    }
}
