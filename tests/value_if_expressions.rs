use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[test]
fn value_if_checks_possible_moves_before_codegen() {
    let source = "#[move] struct H { n: i32 } fn consume(h: H) -> i32 { return h.n; } fn test(b: bool) -> i32 { let h = H { n: 5 }; let n = if b { consume(h) } else { 0 }; return consume(h)+n; }";
    let failure = cytlus::compile(cytlus::CompileInput {
        source_name: "value-if-move.cyt",
        source,
    })
    .unwrap_err();
    assert!(
        failure
            .diagnostics
            .iter()
            .any(|d| d.message.contains("use of moved value")),
        "{:?}",
        failure.diagnostics
    );
}

#[test]
fn value_if_keeps_outer_argument_borrow_conflicts() {
    let source = "fn bump(n: &mut i32) -> i32 { n = n + 1; return n; } fn add(a: i32, b: i32) -> i32 { return a+b; } fn test(b: bool) -> i32 { let mut n = 4; return add(if b { n } else { 0 },bump(&mut n)); }";
    let failure = cytlus::compile(cytlus::CompileInput {
        source_name: "borrow.cyt",
        source,
    })
    .unwrap_err();
    assert!(
        failure.diagnostics.iter().any(|d| d
            .message
            .contains("place overlaps a mutable reference call in the same full expression")),
        "{:?}",
        failure.diagnostics
    );
}

fn cli_ownership_case(name: &str, source: &str, expected: Option<&str>) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("value-if-flow-{name}.cyt"));
    fs::write(&path, source).unwrap();
    for freestanding in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        if freestanding {
            command.arg("--freestanding");
        }
        let output = command.arg(&path).output().unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            !stderr.contains("panicked"),
            "{name}/{freestanding}: {stderr}"
        );
        if let Some(message) = expected {
            assert_eq!(
                output.status.code(),
                Some(1),
                "{name}/{freestanding}: {stderr}"
            );
            assert!(output.stdout.is_empty(), "{name}/{freestanding}: emitted C");
            assert!(stderr.contains(message), "{name}/{freestanding}: {stderr}");
        } else {
            assert!(output.status.success(), "{name}/{freestanding}: {stderr}");
            assert!(!output.stdout.is_empty(), "{name}/{freestanding}: no C");
        }
    }
}

#[test]
fn value_if_borrows_respect_exclusive_and_sequential_phases() {
    let definitions = "fn bump(n: &mut i32) -> i32 { n = n + 1; return n; } fn add(a: i32, b: i32) -> i32 { return a+b; }";
    for (name, expression, conflicts) in [
        ("exclusive", "if b { bump(&mut n) } else { n }", false),
        ("condition", "if bump(&mut n) > 0 { n } else { 0 }", false),
        (
            "initializer",
            "if b { let y = bump(&mut n) in y+n } else { 0 }",
            false,
        ),
        (
            "same-initializer",
            "if b { let y = add(n, bump(&mut n)) in y } else { 0 }",
            true,
        ),
        (
            "same-body",
            "if b { let y = 1 in add(n, bump(&mut n))+y } else { 0 }",
            true,
        ),
        (
            "outer-read-before",
            "add(n, if b { bump(&mut n) } else { 0 })",
            true,
        ),
        (
            "outer-read-after",
            "add(if b { bump(&mut n) } else { 0 }, n)",
            true,
        ),
        (
            "outer-write",
            "add(if b { n } else { 0 }, bump(&mut n))",
            true,
        ),
        (
            "outer-write-initializer",
            "add(if b { let x = n in x } else { 0 }, bump(&mut n))",
            true,
        ),
    ] {
        let source = format!(
            "{definitions} fn test(b: bool) -> i32 {{ let mut n = 4; return {expression}; }}"
        );
        cli_ownership_case(
            name,
            &source,
            conflicts
                .then_some("place overlaps a mutable reference call in the same full expression"),
        );
    }
}

#[test]
fn value_if_moves_keep_conditions_initializers_and_local_lifetimes() {
    let definitions = "#[move] struct H { n: i32 } fn consume(h: H) -> i32 { return h.n; }";
    for (name, body, moved) in [
        (
            "exclusive-move",
            "let chosen = if b { h } else { h }; return consume(chosen);",
            false,
        ),
        (
            "possible-move",
            "let n = if b { consume(h) } else { 0 }; return consume(h)+n;",
            true,
        ),
        (
            "condition-move",
            "return if consume(h) > 0 { consume(h) } else { 0 };",
            true,
        ),
        (
            "initializer-move",
            "return if b { let x = h in consume(h)+consume(x) } else { 0 };",
            true,
        ),
        (
            "local-double-move",
            "return if b { let x = h in consume(x)+consume(x) } else { 0 };",
            true,
        ),
        (
            "shadow-initializer",
            "return if b { let h = h in consume(h) } else { consume(h) };",
            false,
        ),
        (
            "shadow-local",
            "let n = if b { let h = H { n: 2 } in consume(h) } else { 0 }; return consume(h)+n;",
            false,
        ),
        (
            "nonselected-move",
            "return if true { 0 } else { consume(h)+consume(h) };",
            true,
        ),
    ] {
        let source =
            format!("{definitions} fn test(b: bool) -> i32 {{ let h = H {{ n: 5 }}; {body} }}");
        cli_ownership_case(name, &source, moved.then_some("use of moved value"));
    }
}

#[test]
fn value_if_cleanup_and_function_body_boundaries_are_preserved() {
    let definitions = "#[move] struct H { n: i32 } fn consume(h: H) -> i32 { return h.n; }";
    for (name, source, message) in [
        (
            "defer-initializer",
            format!(
                "{definitions} fn test(h: H) -> i32 {{ defer consume(h); return if true {{ let x = h in consume(x) }} else {{ 0 }}; }}"
            ),
            Some("cannot move a value protected by defer"),
        ),
        (
            "defer-expression",
            format!(
                "{definitions} fn test(h: H) {{ defer (if true {{ consume(h) }} else {{ 0 }}); consume(h); }}"
            ),
            Some("cannot move a value protected by defer"),
        ),
        (
            "errdefer-initializer",
            format!(
                "import std; {definitions} fn test(h: H) -> std.Result<i32,i32> {{ errdefer consume(h); let n = if true {{ let x = h in consume(x) }} else {{ 0 }}; return std.Result::<i32,i32>::Ok(n); }}"
            ),
            Some("cannot move a value protected by errdefer"),
        ),
        (
            "literal-local-move",
            format!(
                "{definitions} fn test() {{ let f = fn() -> i32 {{ let h = H {{ n: 1 }}; return if true {{ consume(h)+consume(h) }} else {{ 0 }}; }}; }}"
            ),
            Some("use of moved value"),
        ),
        (
            "literal-shadow",
            format!(
                "{definitions} fn test(h: H) -> i32 {{ let n = if true {{ let f = fn() -> i32 {{ let h = H {{ n: 1 }}; defer consume(h); return 2; }} in f() }} else {{ 0 }}; return consume(h)+n; }}"
            ),
            None,
        ),
        (
            "unused-generic-move",
            format!(
                "{definitions} fn unused<T>(h: H) -> i32 {{ return if false {{ consume(h)+consume(h) }} else {{ 0 }}; }}"
            ),
            Some("use of moved value"),
        ),
        (
            "instance-move",
            format!(
                "{definitions} fn pick<T>(x: T) -> T {{ let y = if true {{ let z = x in z }} else {{ x }}; return x; }} fn test(h: H) -> H {{ return pick::<H>(h); }}"
            ),
            Some("use of moved value"),
        ),
        (
            "partial-field",
            format!(
                "{definitions} struct Wrapped {{ h: H }} fn test(w: Wrapped) -> H {{ return if true {{ w.h }} else {{ H {{ n: 0 }} }}; }}"
            ),
            Some("cannot move a field out of a struct"),
        ),
        (
            "borrow-versus-branch-move",
            format!(
                "{definitions} fn take(h: &H, n: i32) {{}} fn test(h: H) {{ take(&h, if true {{ consume(h) }} else {{ 0 }}); }}"
            ),
            Some("reference argument overlaps a move in another argument of the same call"),
        ),
    ] {
        cli_ownership_case(name, &source, message);
    }
}

#[test]
fn value_if_propagation_uses_the_current_body_and_preserves_moves() {
    let definitions =
        "import std; #[move] struct H { n: i32 } fn consume(h: H) -> i32 { return h.n; }";
    for (name, source, message) in [
        ("exclusive-propagation", format!("{definitions} fn test(r: std.Result<H,i32>, b: bool) -> std.Result<H,i32> {{ let x = if b {{ r? }} else {{ r? }}; return std.Result::<H,i32>::Ok(x); }}"), None),
        ("propagation-move", format!("{definitions} fn test(r: std.Result<H,i32>, b: bool) -> std.Result<H,i32> {{ let x = if b {{ r? }} else {{ H {{ n: 0 }} }}; return std.Result::<H,i32>::Ok(r?); }}"), Some("use of moved value")),
        ("propagation-cleanup", format!("{definitions} fn test(h: H, r: std.Result<i32,i32>) -> std.Result<i32,i32> {{ errdefer consume(h); return std.Result::<i32,i32>::Ok(if true {{ let n = r? in n }} else {{ 0 }}); }}"), None),
        ("literal-propagation", "import std; fn test() -> i32 { return if true { let f = fn() -> std.Option<i32> { defer {} return std.Option::<i32>::Some(if true { std.Option::<i32>::None()? } else { 2 }); } in match (f()) { std.Option::Some(n) => n, std.Option::None() => 0 } } else { 1 }; }".to_string(), None),
    ] {
        cli_ownership_case(name, &source, message);
    }
}

#[test]
fn value_if_compiles_through_the_cli_in_both_profiles() {
    for (name, source) in [
        (
            "direct",
            include_str!("../.kiro/specs/value-if-expressions/verification/direct.cyt"),
        ),
        (
            "let-in",
            include_str!("../.kiro/specs/value-if-expressions/verification/let-in.cyt"),
        ),
        (
            "unused-generic",
            "fn unused<T>(x: T) -> T { return if true { let y = x in y } else { x }; } fn main() -> i32 { return 0; }",
        ),
        (
            "instantiated-generic",
            "fn pick<T>(x: T) -> T { return if true { x } else { x }; } fn main() -> i32 { return pick::<i32>(1); }",
        ),
        (
            "literal",
            "fn apply(f: fn() -> i32) -> i32 { return f(); } fn main() -> i32 { return apply(fn() -> i32 { return if true { 1 } else { 2 }; }); }",
        ),
        (
            "nested-argument",
            "fn f(n: i32) -> i32 { return n; } fn main() -> i32 { return f(if true { 1 } else { 2 }); }",
        ),
    ] {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("value-if-{name}.cyt"));
        fs::write(&path, source).unwrap();
        for freestanding in [false, true] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
            if freestanding {
                command.arg("--freestanding");
            }
            let output = command.arg(&path).output().unwrap();
            let stderr = String::from_utf8(output.stderr).unwrap();
            assert_eq!(
                output.status.code(),
                Some(0),
                "{name}/{freestanding}: {stderr}"
            );
            assert!(!output.stdout.is_empty(), "{name}/{freestanding}: no C");
            assert!(
                !stderr.contains("panicked"),
                "{name}/{freestanding}: {stderr}"
            );
        }
    }
}

#[test]
fn value_if_c99_preserves_shadowing_captures_and_discarded_effects() {
    let source = r#"
#[move] struct H { n: i32 }
fn bump(n: &mut i32) -> i32 { n = n + 1; return n; }
fn mark(n: &mut i32) { n = n + 1; }
#[export] fn check(b: bool) -> i32 {
    let mut ticks = 0;
    let x = 4;
    let pair: [i32; 2] = if b {
        let x = x in let ignored = bump(&mut ticks) in [x, ticks]
    } else { [x, 0] };
    let chosen = if b {
        let x = pair[0] in let f = fn() -> i32 { return x; } in
        if b { f() } else { 0 }
    } else { pair[0] };
    (if b { let unused = bump(&mut ticks) in bump(&mut ticks) } else { 0 });
    (if b { mark(&mut ticks) } else { mark(&mut ticks) });
    let h = H { n: chosen };
    let selected = if b { let h = h in h } else { h };
    let expected = if b { 4 } else { 1 };
    let expected_pair = if b { 1 } else { 0 };
    return if selected.n == 4 && ticks == expected && pair[1] == expected_pair && x == 4 {
        0
    } else { 1 };
}
"#;
    for profile in [
        cytlus::TargetProfile::Hosted,
        cytlus::TargetProfile::Freestanding,
    ] {
        let generated = cytlus::compile_with_profile(
            cytlus::CompileInput {
                source_name: "value-if-runtime.cyt",
                source,
            },
            profile,
        )
        .unwrap();
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("value-if-runtime-{profile:?}"));
        fs::create_dir_all(&directory).unwrap();
        let c_path = directory.join("flow.c");
        let executable = directory.join("flow.exe");
        fs::write(&c_path, format!("{generated}\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) {{ _Exit(42); }}\nint main(void) {{ return check(true) + check(false); }}\n")).unwrap();
        let mut compiler = Command::new("gcc");
        compiler.args([
            "-std=c99",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-pedantic-errors",
        ]);
        if profile == cytlus::TargetProfile::Freestanding {
            compiler.args(["-ffreestanding", "-fno-builtin"]);
        }
        let output = compiler
            .arg(&c_path)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{profile:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let output = Command::new(&executable).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{profile:?}: {output:?}");
    }
}

#[test]
fn invalid_branch_syntax_has_a_positioned_cli_error_and_no_c() {
    let source = "fn main() -> i32 { return if true { let n = 1; n } else { 0 }; }";
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("value-if-invalid.cyt");
    fs::write(&path, source).unwrap();
    for freestanding in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        if freestanding {
            command.arg("--freestanding");
        }
        let output = command.arg(&path).output().unwrap();
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{stderr}");
        assert!(output.stdout.is_empty());
        assert!(
            stderr.contains("error: expected `in` after the local binding initializer, found `;`"),
            "{stderr}"
        );
        assert!(stderr.contains(":1:46\n"), "{stderr}");
    }
}
