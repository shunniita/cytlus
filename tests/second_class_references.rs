use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::validated::validate_program;
use cytlus::{CompileInput, compile};

fn at(source: &str, needle: &str) -> Span {
    let start = source.find(needle).unwrap();
    Span::new(start, start + needle.len())
}

fn rejects(source: &str) -> Vec<Diagnostic> {
    compile(CompileInput {
        source_name: "references.cyt",
        source,
    })
    .expect_err("invalid references must not produce C")
    .diagnostics
}

fn accepts(source: &str) {
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "{source}\n{:?}",
        parser.diagnostics
    );
    validate_program(&program).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
}

fn generated(source: &str) -> String {
    compile(CompileInput {
        source_name: "references.cyt",
        source,
    })
    .unwrap_or_else(|d| panic!("{source}\n{d:?}"))
}

fn compile_c(case: &str, c: &str, harness: &str) -> std::process::Output {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/ref-task12/generated")
        .join(case);
    std::fs::create_dir_all(&directory).unwrap();
    let source = directory.join("generated.c");
    let executable = directory.join("check.exe");
    std::fs::write(&source, format!("{c}\n{harness}")).unwrap();
    let result = std::process::Command::new("gcc")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .arg(&source)
        .arg("-o")
        .arg(&executable)
        .output()
        .expect("gcc is required for reference execution tests");
    std::fs::write(source.with_extension("stdout.log"), &result.stdout).unwrap();
    std::fs::write(source.with_extension("stderr.log"), &result.stderr).unwrap();
    assert!(
        result.status.success(),
        "{case}: {}\n{}\n{c}",
        result.status,
        String::from_utf8_lossy(&result.stderr)
    );
    let result = std::process::Command::new(executable).output().unwrap();
    std::fs::write(directory.join("run.stdout.log"), &result.stdout).unwrap();
    std::fs::write(directory.join("run.stderr.log"), &result.stderr).unwrap();
    result
}

#[test]
fn reference_c_signatures_projections_and_reborrows_preserve_const() {
    let c = generated(concat!(
        "struct S { x: i32 } ",
        "fn read(p: &i32) -> i32 { return p; } ",
        "fn inc(p: &mut i32) { p = p + 1; } ",
        "fn strings(p: &str, q: &mut str) { q = p; } ",
        "fn arrays(p: &[i32; 2], q: &mut [i32; 2]) { q = p; } ",
        "fn project(p: &mut S, a: &mut [i32; 2]) { inc(&mut p.x); a[0] = read(&p.x); } ",
        "fn forward(p: &mut i32) -> i32 { inc(&mut p); return read(&p); } ",
        "#[export] fn entry() -> i32 { let x = 4; return read(&x); } ",
        "#[export] fn check_forward() -> i32 { let mut s = S { x: 1 }; let mut a: [i32; 2] = [0, 0]; let b: [i32; 2] = [1, 2]; let text = \"a\"; let mut other = \"b\"; strings(&text, &mut other); arrays(&b, &mut a); project(&mut s, &mut a); let mut value = 5; let r = forward(&mut value); if (r == 6 && value == 6) { return 1; } return 0; }"
    ));
    for shape in [
        "i32 read(const i32 *p)",
        "void inc(i32 *p)",
        "const cytlus_array_i32_2 *p, cytlus_array_i32_2 *q",
        "(*p).x",
        "(*a).cytlus_items[0]",
        "inc(&(*p))",
        "read(&(*p))",
        "read(&x)",
        "(*q) = (*p)",
    ] {
        assert!(c.contains(shape), "missing {shape}:\n{c}");
    }
    let strings = c
        .lines()
        .find(|line| line.contains("strings("))
        .unwrap_or_else(|| panic!("{c}"));
    assert!(
        strings.contains("const ") && strings.contains(" *p, ") && strings.contains(" *q)"),
        "{strings}"
    );
    let result = compile_c(
        "signatures",
        &c,
        "int main(void) { if (entry() != 4) return 1; return check_forward() == 1 ? 0 : 2; }",
    );
    assert!(result.status.success(), "{result:?}");
}

#[test]
fn reference_updates_and_value_copies_reach_original_storage() {
    let c = generated(concat!(
        "struct S { x: i32, y: i32 } ",
        "fn inc(p: &mut i32) { p = p + 1; } ",
        "fn read(p: &i32) -> i32 { return p; } ",
        "fn copy(p: &S) -> S { return p; } ",
        "fn replace(p: &mut S) { p = S { x: 5, y: 6 }; } ",
        "fn replace_array(p: &mut [i32; 2]) { p = [7, 8]; } ",
        "fn snapshot(p: &mut i32, value: i32) -> i32 { inc(&mut p); return value; } ",
        "fn recurse(p: &mut i32, n: i32) { if (n > 0) { inc(&mut p); recurse(&mut p, n - 1); } } ",
        "#[export] fn entry() -> i32 { let mut x = 1; inc(&mut x); let before = read(&x); ",
        "let saved = snapshot(&mut x, x); recurse(&mut x, 2); ",
        "let mut s = S { x: 1, y: 2 }; replace(&mut s); let old = copy(&s); inc(&mut s.x); ",
        "let mut a: [i32; 2] = [1, 2]; replace_array(&mut a); inc(&mut a[1]); ",
        "if (before != 2 || saved != 2 || x != 5 || old.x != 5 || s.x != 6 || s.y != 6 || a[0] != 7 || a[1] != 9) { return 1; } return 0; }"
    ));
    let result = compile_c("updates", &c, "int main(void) { return entry(); }");
    assert!(result.status.success(), "{result:?}");
}

#[test]
fn reference_addresses_and_checks_precede_later_arguments() {
    let c = generated(concat!(
        "extern \"C\" fn event(n: i32) -> i32; ",
        "fn i() -> i32 { return event(1); } fn j() -> i32 { return event(2); } ",
        "fn g(p: &mut i32, n: i32) { p = n; event(3); } ",
        "fn shared(p: &i32, n: i32) -> i32 { return p + n; } ",
        "#[export] fn entry() -> i32 { let mut a: [i32; 2] = [4, 5]; g(&mut a[i()], j()); ",
        "let b: [i32; 2] = [6, 7]; let n = shared(&b[i()], j()); return a[0] + n; }"
    ));
    assert!(c.contains("const i32 *"), "{c}");
    // コンマ式全体のアドレスは取らない。tempを通す`&(*tempN)`だけを許す。
    assert!(!c.contains("&(cytlus_temp"), "{c}");
    let result = compile_c(
        "order",
        &c,
        concat!(
            "static int step; static int bad;\n",
            "i32 event(i32 n) { static const i32 expected[] = {1, 2, 3, 1, 2}; if (step >= 5 || n != expected[step]) bad = 1; ++step; return n == 1 ? 0 : 9; }\n",
            "int main(void) { i32 n = entry(); return n == 24 && step == 5 && !bad ? 0 : 1; }"
        ),
    );
    assert!(result.status.success(), "{result:?}");
}

#[test]
fn out_of_bounds_reference_stops_before_later_indices_arguments_and_call() {
    for (case, call) in [
        ("outer_bounds", "g(&mut a[index(1)][index(2)], index(3));"),
        ("inner_bounds", "g(&mut a[0][index(1)], index(3));"),
    ] {
        let c = generated(&format!(
            "extern \"C\" fn index(n: i32) -> i32; fn g(p: &mut i32, n: i32) {{ p = n; index(4); }} #[export] fn entry() {{ let mut a: [[i32; 2]; 2] = [[1, 2], [3, 4]]; {call} }}"
        ));
        let result = compile_c(
            case,
            &c,
            concat!(
                "#include <stdio.h>\n",
                "i32 index(i32 n) { printf(\"%d\\n\", (int)n); fflush(stdout); return 2; }\n",
                "int main(void) { entry(); return 0; }"
            ),
        );
        assert!(!result.status.success(), "{result:?}");
        assert_eq!(
            String::from_utf8_lossy(&result.stdout)
                .lines()
                .collect::<Vec<_>>(),
            ["1"]
        );
    }
}

#[test]
fn constant_out_of_bounds_indices_on_reference_parameters_are_rejected() {
    for source in [
        "fn read(p: &[i32; 2]) -> i32 { return p[2]; }",
        "fn write(p: &mut [i32; 2]) { p[2] = 9; }",
    ] {
        let diagnostics = rejects(source);
        let start = source.rfind("p[2]").unwrap() + 2;
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        assert_eq!(
            diagnostics[0].message,
            "array index `2` is out of range for array of length 2"
        );
    }
}

#[test]
fn reference_array_bounds_are_checked_at_the_referent_length() {
    let c = generated(concat!(
        "extern \"C\" fn index() -> i32; ",
        "fn read(p: &[i32; 2]) -> i32 { return p[index()]; } ",
        "fn write(p: &mut [i32; 2]) { p[index()] = 9; } ",
        "#[export] fn entry() -> i32 { let mut a: [i32; 2] = [1, 2]; write(&mut a); return read(&a); }"
    ));
    let result = compile_c(
        "referent_bounds_ok",
        &c,
        "i32 index(void) { return 1; } int main(void) { return entry() == 9 ? 0 : 1; }",
    );
    assert!(result.status.success(), "{result:?}");
    let result = compile_c(
        "referent_bounds_bad",
        &c,
        "i32 index(void) { return 2; } int main(void) { return entry(); }",
    );
    assert!(!result.status.success(), "{result:?}");
}

#[test]
fn deferred_references_evaluate_after_return_and_reuse_rendered_plans() {
    let c = generated(concat!(
        "extern \"C\" fn record(n: i32); extern \"C\" fn index() -> i32; ",
        "fn inc(p: &mut i32) { p = p + 1; } ",
        "fn update(p: &mut i32, n: i32) { p = p + n; } ",
        "fn amount() -> i32 { return 2; } ",
        "fn read(p: &i32) -> i32 { return p; } ",
        "fn f(p: &mut [i32; 2], early: bool) -> i32 { ",
        "defer { update(&mut p[index()], amount()); record(p[1]); } ",
        "defer inc(&mut p[0]); if (early) { return read(&p[0]); } return read(&p[1]); } ",
        "#[export] fn entry() -> i32 { let mut a: [i32; 2] = [3, 5]; let x = f(&mut a, true); let y = f(&mut a, false); ",
        "if (x != 3 || y != 7 || a[0] != 5 || a[1] != 9) { return 1; } return 0; }"
    ));
    let result = compile_c(
        "defer",
        &c,
        concat!(
            "static int count; static int bad; static int indices;\n",
            "i32 index(void) { ++indices; return 1; }\n",
            "void record(i32 n) { if (n != (count == 0 ? 7 : 9)) bad = 1; ++count; }\n",
            "int main(void) { return entry() == 0 && count == 2 && indices == 2 && !bad ? 0 : 1; }"
        ),
    );
    assert!(result.status.success(), "{result:?}");
}

#[test]
fn imported_reference_function_called_only_by_defer_is_kept() {
    let mut sources = cytlus::modules::InMemoryModuleSource::new();
    sources.add_file("root.cyt", "import util; fn main() -> i32 { let mut a: [i32; 2] = [1, 2]; defer util.update(&mut a[util.index()], util.amount()); return 0; }");
    sources.add_file("util.cyt", "extern \"C\" fn record(n: i32); pub fn update(p: &mut i32, n: i32) { p = p + n; record(p); } pub fn index() -> i32 { return 1; } pub fn amount() -> i32 { return 4; } pub fn unused(p: &i32) { record(99); }");
    let c = cytlus::compile_program("root.cyt", &sources, cytlus::TargetProfile::Hosted).unwrap();
    assert!(!c.contains("record(99)"), "{c}");
    let result = compile_c("module", &c, "void record(i32 n) { if (n != 6) abort(); }");
    assert!(result.status.success(), "{result:?}");
}

fn rejects_at(source: &str, needle: &str, message: &str) {
    let diagnostics = rejects(source);
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
    assert_eq!(
        diagnostics[0].span,
        at(source, needle),
        "{source}\n{diagnostics:?}"
    );
    assert!(
        diagnostics[0].message.contains(message),
        "{source}\n{diagnostics:?}"
    );
}

#[test]
fn references_are_only_parameter_types() {
    for source in [
        "fn f() -> &i32 { return 1; }",
        "fn f() { let x: &i32 = 1; }",
        "struct S { x: &i32 }",
        "fn f(x: [&i32; 2]) {}",
        "fn f() { let x = 1 as &i32; }",
        "fn f(x: &[&i32; 2]) {}",
    ] {
        let start = source.rfind('&').unwrap();
        let diagnostics = rejects(source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        assert!(
            diagnostics[0]
                .message
                .contains("reference types are only allowed"),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn nested_references_point_to_the_inner_ampersand() {
    for (ty, needle) in [("& &i32", "&i32"), ("&&i32", "&&"), ("&mut &i32", "&i32")] {
        let source = format!("fn f(x: {ty}) {{}}");
        let diagnostics = rejects(&source);
        let start = source.find(needle).unwrap();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + if needle == "&&" { 2 } else { 1 })
        );
        assert!(diagnostics[0].message.contains("references to references"));
    }
}

#[test]
fn c_boundaries_reject_references_before_abi_checks() {
    for source in [
        "extern \"C\" fn f(x: &bool);",
        "extern \"C\" fn f(x: &mut [i32; 2]);",
        "#[export] fn f(x: &str) {}",
        "#[export] fn f(x: &&i32) {}",
    ] {
        let start = source.find('&').unwrap();
        let diagnostics = rejects(source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        let width = if source[start..].starts_with("&&") {
            2
        } else {
            1
        };
        assert_eq!(diagnostics[0].span, Span::new(start, start + width));
        assert!(
            diagnostics[0].message.contains("C boundary"),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn all_value_types_can_be_referents() {
    accepts(
        "struct S { x: i32 } fn f(a: &i8, b: &u64, c: &bool, d: &f32, e: &f64, s: &str, p: &S, xs: &[i32; 2], i: &i16, j: &i32, k: &i64, u: &u8, v: &u16, w: &u32, m: &[[i32; 2]; 2]) {}",
    );
    accepts("fn f(p: &mut i32) { p = 3; } fn g() { let mut x = 1; f((&mut x)); }");
    accepts("fn f(p: &i32) -> i32 { return p; } fn g() -> i32 { let x = 1; return f((&x)); }");
}

#[test]
fn passing_modes_must_match_exactly() {
    for (parameter, argument) in [
        ("&i32", "x"),
        ("&i32", "&mut x"),
        ("&mut i32", "&x"),
        ("i32", "&x"),
    ] {
        let source =
            format!("fn f(p: {parameter}) {{}} fn g() {{ let mut x = 1; f({argument}); }}");
        let start = source.rfind(argument).unwrap();
        let diagnostics = rejects(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert_eq!(
            diagnostics[0].span,
            Span::new(start, start + argument.len())
        );
        assert!(
            diagnostics[0].message.contains("argument"),
            "{diagnostics:?}"
        );
    }
    let source = "fn f(p: &i32) {} fn g(q: &i32) { f(q); }";
    let diagnostics = rejects(source);
    let start = source.rfind('q').unwrap();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
    assert!(diagnostics[0].message.contains("argument"));
}

#[test]
fn prefix_references_are_rejected_outside_direct_arguments() {
    for body in [
        "let y = &x;",
        "return &x;",
        "x = &x;",
        "let y = (&x) + 1;",
        "f((&x) + 1);",
    ] {
        let source = format!("fn f(v: i32) {{}} fn g() {{ let mut x = 1; {body} }}");
        rejects_at(&source, "&", "only allowed as call arguments");
    }
}

#[test]
fn reference_targets_must_be_places() {
    for target in ["1", "(x + 1)", "make()", "s[0]", "s.len"] {
        let source = format!(
            "fn make() -> i32 {{ return 1; }} fn f(p: &i32) {{}} fn g() {{ let x = 1; let s = \"hi\"; f(&{target}); }}"
        );
        let diagnostics = rejects(&source);
        let start = source.rfind('&').unwrap();
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        assert!(diagnostics[0].message.contains("requires a place"));
    }
}

#[test]
fn mutable_references_require_update_permission() {
    for (params, declaration) in [("", "let x = 1;"), ("x: i32", ""), ("x: &i32", "")] {
        let source =
            format!("fn f(p: &mut i32) {{}} fn g({params}) {{ {declaration} f(&mut x); }}");
        let start = source.rfind("x);").unwrap();
        let diagnostics = rejects(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        assert!(
            diagnostics[0]
                .message
                .contains("cannot create mutable reference"),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn reference_type_mismatches_use_argument_diagnostics() {
    rejects_at(
        "fn f(p: &bool) {} fn g() { let x = 1; f(&x); }",
        "&x",
        "expected `bool`, found `i32`",
    );
}

#[test]
fn reference_parameters_support_reads_updates_and_reborrows() {
    accepts(
        "struct S { x: i32 } fn read(p: &i32) -> i32 { return p; } fn write(p: &mut i32) { p = 2; } fn f(p: &mut S, a: &mut [i32; 2], q: &i32) { p.x = read(&p.x); write(&mut p.x); a[0] = q; write(&mut a[1]); read(&q); read(&a[0]); }",
    );
    accepts(
        "fn read(p: &i32) {} fn write(p: &mut i32) {} fn f(p: &mut i32) { read(&p); write(&mut p); }",
    );
    accepts(
        "fn copy(x: i32) -> i32 { return x; } fn f(p: &i32) -> i32 { let x = p; return copy(x); }",
    );
    accepts("fn f(s: &mut str) { s = \"new\"; }");
}

#[test]
fn shared_parameters_cannot_be_assigned() {
    for (ty, target, value) in [
        ("i32", "p", "2"),
        ("S", "p.x", "2"),
        ("[i32; 2]", "p[0]", "2"),
    ] {
        let source = format!("struct S {{ x: i32 }} fn f(p: &{ty}) {{ {target} = {value}; }}");
        let start = source.rfind(target).unwrap();
        let diagnostics = rejects(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + target.len()));
        assert!(diagnostics[0].message.contains("parameters are immutable"));
    }
}

#[test]
fn str_assignment_diagnostics_take_priority() {
    for access in ["&", "&mut "] {
        for (target, value, message) in [("s[0]", "0u8", "str"), ("s.len", "0i64", "str")] {
            let source = format!("fn f(s: {access}str) {{ {target} = {value}; }}");
            rejects_at(&source, target, message);
        }
    }
}

#[test]
fn overlapping_references_are_reported_on_the_later_argument_once() {
    for (params, arguments, later) in [
        ("a: &mut i32, b: &i32", "&mut x, &x", "&x"),
        ("a: &i32, b: &mut i32", "&x, &mut x", "&mut x"),
        ("a: &mut i32, b: &mut i32", "&mut x, &mut x", "&mut x"),
        ("a: &i32, b: &i32, c: &mut i32", "&x, &x, &mut x", "&mut x"),
    ] {
        let source = format!("fn f({params}) {{}} fn g() {{ let mut x = 1; f({arguments}); }}");
        let start = source.rfind(later).unwrap();
        let diagnostics = rejects(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + later.len()));
        assert!(diagnostics[0].message.contains("overlapping reference"));
    }
    rejects_at(
        "fn f(a: &mut [i32; 2], b: &i32) {} fn g(i: i32) { let mut a: [i32; 2] = [1, 2]; f(&mut a, &a[i]); }",
        "&a[i]",
        "overlapping reference",
    );
    rejects_at(
        "fn f(a: &mut i32, b: &i32) {} fn g(i: i32) { let mut a: [i32; 2] = [1, 2]; f(&mut a[i], &a[0]); }",
        "&a[0]",
        "overlapping reference",
    );
}

#[test]
fn disjoint_and_shared_paths_and_sibling_value_arguments_are_accepted() {
    accepts(
        "struct S { x: i32, y: i32 } fn f(a: &mut i32, b: &i32) {} fn g(i: i32) { let mut a: [S; 2] = [S { x: 1, y: 2 }, S { x: 3, y: 4 }]; f(&mut a[i].x, &a[0].y); }",
    );
    accepts(
        "fn f(a: &mut i32, b: &i32) {} fn g(i: i32) { let mut m: [[i32; 2]; 2] = [[1, 2], [3, 4]]; f(&mut m[i][0], &m[0][1]); f(&mut m[0][0], &m[1][0]); }",
    );
    accepts("fn f(a: &i32, b: &i32) {} fn g() { let x = 1; f(&x, &x); }");
    accepts("fn f(a: &mut i32, b: &i32) {} fn g() { let mut x = 1; let y = 2; f(&mut x, &y); }");
    accepts(
        "fn f(a: &mut [i32; 2], x: i32) {} fn g() { let mut a: [i32; 2] = [1, 2]; f(&mut a, a[0]); }",
    );
    accepts(
        "fn inner(a: &i32) -> i32 { return a; } fn outer(a: &i32, b: i32) {} fn g() { let a = 1; outer(&a, inner(&a)); }",
    );
    accepts(
        "fn inner(a: &i32) -> i32 { return a; } fn outer(a: &mut i32, b: i32) {} fn g() { let mut a = 1; outer(&mut a, inner(&a)); }",
    );
}

#[test]
fn full_expression_aliases_are_rejected_at_the_outside_use() {
    for (expression, outside) in [
        ("g(x, update(&mut x))", "x, update"),
        ("update(&mut x) + x", "x;"),
        ("x = update(&mut x)", "x ="),
    ] {
        let source = format!(
            "fn update(p: &mut i32) -> i32 {{ return 0; }} fn g(a: i32, b: i32) -> i32 {{ return 0; }} fn f() {{ let mut x = 1; {expression}; }}"
        );
        let start = source.rfind(outside).unwrap();
        let diagnostics = rejects(&source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
        assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
        assert!(diagnostics[0].message.contains("same full expression"));
    }
    let source = "fn update(p: &mut [i32; 2]) -> i32 { return 0; } fn f() { let mut a: [i32; 2] = [1, 2]; a[update(&mut a)]; }";
    rejects_at(source, "a[update(&mut a)]", "same full expression");
    let source = "struct S { first: i32, second: i32 } fn update(p: &mut i32) -> i32 { return 0; } fn f() { let mut x = 1; let s = S { first: x, second: update(&mut x) }; }";
    let diagnostics = rejects(source);
    let start = source.find("x, second").unwrap();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].span, Span::new(start, start + 1));
    assert!(diagnostics[0].message.contains("same full expression"));
    rejects_at(
        "fn g(p: &mut i32) -> i32 { return 0; } fn h(p: &i32, x: i32) {} fn f() { let mut a = 1; h(&a, g(&mut a)); }",
        "&a",
        "same full expression",
    );
}

#[test]
fn full_expression_boundaries_and_disjoint_fields_are_accepted() {
    accepts(
        "struct S { x: i32, y: i32 } fn update(p: &mut i32) -> i32 { return 0; } fn f() { let mut s = S { x: 1, y: 2 }; let n = s.x + update(&mut s.y); let x = s.x; update(&mut s.x); let y = s.x; }",
    );
    accepts(
        "fn update(p: &mut i32) -> i32 { return 0; } fn f() { let mut x = 1; defer update(&mut x); if (update(&mut x) == 0) { x = 2; } while (update(&mut x) == 1) { x = 3; } for (let y = update(&mut x); x == 0; update(&mut x)) { x = 4; } }",
    );
}

#[test]
fn bitwise_and_logical_and_keep_their_meaning() {
    accepts("fn f(x: i32, y: i32) -> i32 { if (true && false) { return x & y; } return 0; }");
}

#[test]
fn validated_reference_metadata_preserves_declarations_access_and_paths() {
    use cytlus::types::{ParameterPassing, PlaceProjection, ReferenceAccess};
    let source = "struct S { x: i32 } fn index() -> i32 { return 0; } fn read(p: &i32) {} fn f(p: &mut [S; 2]) { read(&p[index()].x); read(&p[1].x); if (true) { let p = 1; read(&p); } } extern \"C\" fn external(n: i32);";
    let mut parser = Parser::new(Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let validated = validate_program(&program).unwrap();
    let declaration = at(source, "p: &mut");
    let declaration = Span::new(declaration.start, declaration.start + 1);
    assert_eq!(
        validated.parameter_passing_at(declaration),
        Some(ParameterPassing::Reference(ReferenceAccess::Mutable))
    );
    let usage = at(source, "p[index()]");
    let usage = Span::new(usage.start, usage.start + 1);
    let resolved = validated.reference_parameter_use_at(usage).unwrap();
    assert_eq!(resolved.declaration, declaration);
    assert_eq!(resolved.access, ReferenceAccess::Mutable);
    for (argument, index) in [("&p[index()].x", None), ("&p[1].x", Some(1))] {
        let reference = validated
            .reference_argument_at(at(source, argument))
            .unwrap();
        assert_eq!(reference.access, ReferenceAccess::Shared);
        assert_eq!(reference.path.root_declaration, declaration);
        assert_eq!(
            reference.path.projections,
            vec![
                PlaceProjection::Index(index),
                PlaceProjection::Field("x".to_string())
            ]
        );
        assert_eq!(reference.anchors.len(), 1);
    }
    let local_argument = at(source, "&p);");
    let local_argument = Span::new(local_argument.start, local_argument.start + 2);
    assert!(
        validated
            .reference_parameter_use_at(Span::new(local_argument.start + 1, local_argument.end))
            .is_none()
    );
    assert_eq!(
        validated
            .reference_argument_at(local_argument)
            .unwrap()
            .path
            .root_declaration,
        {
            let local = at(source, "p = 1");
            Span::new(local.start, local.start + 1)
        }
    );
    let external = at(source, "n: i32");
    assert_eq!(
        validated.parameter_passing_at(Span::new(external.start, external.start + 1)),
        Some(ParameterPassing::Value)
    );
    let index_call = at(source, "index()].x");
    assert!(
        validated
            .call_function_at(Span::new(index_call.start, index_call.start + 7))
            .is_some()
    );
}

#[test]
fn invalid_parameter_mut_keeps_the_existing_recovery() {
    let source = "fn f(mut p: &i32) { p = 1; }";
    let diagnostics = rejects(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert_eq!(diagnostics[0].span, at(source, "mut"));
}

#[test]
fn missing_reference_syntax_does_not_add_a_unit_value_cascade() {
    let source = "fn make() {} fn f(p: &i32) {} fn g() { f(make()); }";
    let diagnostics = rejects(source);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    let start = source.rfind("make()").unwrap();
    assert_eq!(diagnostics[0].span, Span::new(start, start + 6));
    assert!(
        diagnostics[0]
            .message
            .contains("explicit reference argument")
    );
}

#[test]
fn a_mutating_index_call_conflicts_with_the_enclosing_reference_place() {
    rejects_at(
        "fn u(p: &mut i32) -> i32 { return 0; } fn take(p: &mut i32) {} fn f(p: &mut [i32; 2]) { take(&mut p[u(&mut p[0])]); }",
        "&mut p[u(&mut p[0])]",
        "same full expression",
    );
}

#[test]
fn shared_references_accept_value_parameters_and_overlapping_arguments() {
    accepts(concat!(
        "fn read(p: &i32) -> i32 { return p; } ",
        "fn both(p: &i32, q: &i32) -> i32 { return p + q; } ",
        "fn value(v: i32) -> i32 { let copy = read(&v); return both(&copy, &copy); }"
    ));
}

#[test]
fn mutable_and_shared_references_accept_disjoint_fields() {
    accepts(concat!(
        "struct Pair { first: i32, second: i32 } ",
        "fn set(p: &mut i32, q: &i32) { p = q + 1; } ",
        "fn f(v: i32) -> i32 { let mut p = Pair { first: 0, second: v }; ",
        "set(&mut p.first, &p.second); return p.first; }"
    ));
}
