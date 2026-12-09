use cytlus::diagnostic::{Diagnostic, Span};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];
const INTEGERS: [&str; 8] = ["i8", "u8", "i16", "u16", "i32", "u32", "i64", "u64"];

fn compile(source: &str, profile: TargetProfile) -> Result<String, Vec<Diagnostic>> {
    compile_with_profile(
        CompileInput {
            source_name: "extern_references.cyt",
            source,
        },
        profile,
    )
    .map_err(|failure| failure.diagnostics)
}

fn at(source: &str, needle: &str) -> Span {
    let start = source.find(needle).unwrap();
    Span::new(start, start + needle.len())
}

#[test]
fn all_integer_reference_declarations_preserve_access_and_value_parameters() {
    for profile in PROFILES {
        for ty in INTEGERS {
            let source = format!(
                "extern \"C\" fn inspect(value: {ty}, read: &{ty}, write: &mut {ty}) -> {ty};"
            );
            let c = compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            assert!(
                c.contains(&format!(
                    "extern {ty} inspect({ty} value, const {ty} *read, {ty} *write);"
                )),
                "{c}"
            );
        }
    }
}

#[test]
fn unsupported_external_referents_keep_the_boundary_diagnostic_at_the_ampersand() {
    for profile in PROFILES {
        for ty in [
            "bool",
            "f32",
            "f64",
            "str",
            "Unit",
            "S",
            "[i32; 2]",
            "(i32, i32)",
            "fn(i32) -> i32",
            " &i32",
            "missing.S",
            "Missing",
        ] {
            for access in ["&", "&mut "] {
                let source =
                    format!("struct S {{ n: i32 }} extern \"C\" fn inspect(p: {access}{ty});");
                let d = compile(&source, profile).expect_err("invalid declarations must block C");
                assert_eq!(
                    d,
                    [Diagnostic::new(
                        "references cannot be used at the external C boundary",
                        at(&source, "&"),
                    )],
                    "{source}"
                );
            }
        }
        let source = "extern \"C\" fn inspect(p: &missing.i32);";
        assert_eq!(
            compile(source, profile).unwrap_err(),
            [Diagnostic::new(
                "expected a type name after `.`, found `i32`",
                at(source, "i32"),
            )]
        );
        for access in ["&", "&mut "] {
            let source = format!("extern \"C\" fn inspect(p: {access}i32<bool>);");
            assert_eq!(
                compile(&source, profile).unwrap_err(),
                [
                    Diagnostic::new(
                        "references cannot be used at the external C boundary",
                        at(&source, "&")
                    ),
                    Diagnostic::new(
                        "expected 0 type arguments for `i32`, found 1",
                        at(&source, "i32<bool>")
                    ),
                ]
            );
        }
        let source = "extern \"C\" fn inspect(p: &&i32);";
        assert_eq!(
            compile(source, profile).unwrap_err(),
            [Diagnostic::new(
                "references cannot be used at the external C boundary",
                at(source, "&&"),
            )]
        );
        for ty in ["&[i32]", "&mut [i32]"] {
            let source = format!("extern \"C\" fn inspect(p: {ty});");
            assert_eq!(
                compile(&source, profile).unwrap_err(),
                [Diagnostic::new(
                    "slice parameter `p` of an external C function needs a length parameter marked `#[length_of(p)]`",
                    at(&source, ty),
                )],
                "{source}"
            );
        }
    }
}

#[test]
fn integer_references_remain_forbidden_in_exports_and_returns() {
    for profile in PROFILES {
        for ty in INTEGERS {
            for access in ["&", "&mut "] {
                let source = format!("#[export] fn inspect(p: {access}{ty}) {{}}");
                assert_eq!(
                    compile(&source, profile).unwrap_err(),
                    [Diagnostic::new(
                        "references cannot be used at the external C boundary",
                        at(&source, "&"),
                    )]
                );
                let source = format!("extern \"C\" fn inspect() -> {access}{ty};");
                assert_eq!(
                    compile(&source, profile).unwrap_err(),
                    [Diagnostic::new(
                        "reference types are only allowed as function parameter types",
                        at(&source, "&"),
                    )]
                );
            }
        }
    }
}

fn modules(root: &str, left: &str, right: &str) -> InMemoryModuleSource {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("left.cyt", left);
    sources.add_file("right.cyt", right);
    sources
}

#[test]
fn identical_cross_module_declarations_emit_one_kept_prototype() {
    for profile in PROFILES {
        for ty in INTEGERS {
            let declaration = format!(
                "extern \"C\" fn inspect(p: &{ty}, q: &mut {ty}); pub fn invoke() {{ let mut n: {ty} = 1; let m: {ty} = 2; inspect(&m, &mut n); }}"
            );
            let sources = modules(
                "import left; import right; fn main() { left.invoke(); right.invoke(); }",
                &declaration,
                &declaration,
            );
            let c = compile_program("root.cyt", &sources, profile).unwrap();
            assert_eq!(
                c.matches(&format!("extern void inspect(const {ty} *p, {ty} *q);"))
                    .count(),
                1,
                "{c}"
            );
            assert_eq!(c.matches("inspect(").count(), 3, "{c}");
        }
    }
}

#[test]
fn external_signature_mismatches_are_rejected_even_when_unused() {
    for profile in PROFILES {
        for other in ["&i16", "&u32", "&mut i32", "i32"] {
            let right = format!("extern \"C\" fn inspect(p: {other});");
            let sources = modules(
                "import left; import right; fn main() {}",
                "extern \"C\" fn inspect(p: &i32);",
                &right,
            );
            let failure = compile_program("root.cyt", &sources, profile).unwrap_err();
            assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
            let d = &failure.diagnostics[0];
            assert_eq!(
                d.message,
                "extern \"C\" function `inspect` has a conflicting signature with an earlier declaration"
            );
            let (file, span) = failure.sources.locate(d.span);
            assert_eq!(file.display_path, "right.cyt");
            assert_eq!(span, at(&right, "inspect"));
        }
    }
}

#[test]
fn same_module_duplicate_external_references_are_rejected() {
    for profile in PROFILES {
        let declaration = "extern \"C\" fn inspect(p: &i32);";
        let source = format!("{declaration} {declaration}");
        let d = compile(&source, profile).unwrap_err();
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].message, "duplicate function declaration `inspect`");
        let start = source.rfind("inspect").unwrap();
        assert_eq!(d[0].span, Span::new(start, start + "inspect".len()));
    }
}

#[test]
fn private_external_reference_declarations_stay_private() {
    for profile in PROFILES {
        let root = "import left; fn main() { let n = 1; left.inspect(&n); }";
        let sources = modules(root, "extern \"C\" fn inspect(p: &i32);", "");
        let failure = compile_program("root.cyt", &sources, profile).unwrap_err();
        assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
        assert_eq!(
            failure.diagnostics[0].message,
            "function `inspect` is not public in module `left`"
        );
        let (file, span) = failure.sources.locate(failure.diagnostics[0].span);
        assert_eq!(file.display_path, "root.cyt");
        assert_eq!(span, at(root, "inspect"));
    }
}

#[test]
fn unused_merged_external_reference_prototypes_are_omitted() {
    for profile in PROFILES {
        let declaration = "extern \"C\" fn inspect(p: &i32);";
        let sources = modules(
            "import left; import right; fn main() {}",
            declaration,
            declaration,
        );
        let c = compile_program("root.cyt", &sources, profile).unwrap();
        assert!(!c.contains("inspect"), "{c}");
    }
}

fn call_declaration(parameters: &str, external: bool) -> String {
    if external {
        format!("extern \"C\" fn inspect({parameters}) -> i32;")
    } else {
        format!("fn inspect({parameters}) -> i32 {{ return 0; }}")
    }
}

#[test]
fn external_calls_accept_the_same_places_and_siblings_as_ordinary_calls() {
    for (parameters, function) in [
        (
            "p: &i32, q: &mut i32",
            "fn run() { let x = 1; let mut y = 2; inspect(&x, &mut y); }",
        ),
        (
            "p: &mut i32, q: &mut i32",
            "fn run() { let mut s = Pair { x: 1, y: 2 }; inspect(&mut s.x, &mut s.y); }",
        ),
        (
            "p: &mut i32, q: &mut i32",
            "fn run() { let mut a: [i32; 2] = [1, 2]; inspect(&mut a[0], &mut a[1]); }",
        ),
        (
            "p: &i32, q: &mut i32",
            "fn run(p: &i32, q: &mut i32) { inspect(&p, &mut q); }",
        ),
        (
            "p: &i32, q: &i32",
            "fn run() { let x = 1; inspect(&x, &x); }",
        ),
        (
            "p: &mut i32, q: i32",
            "fn run() { let mut x = 1; inspect(&mut x, x); }",
        ),
        (
            "p: &mut i32",
            "fn run() { let mut x = 1; inspect(&mut x); let y = x; inspect(&mut x); }",
        ),
        (
            "p: &mut i32",
            "fn run() { let mut s = Pair { x: 1, y: 2 }; let n = s.x + inspect(&mut s.y); }",
        ),
    ] {
        for profile in PROFILES {
            for external in [false, true] {
                let declaration = call_declaration(parameters, external);
                let source = format!("struct Pair {{ x: i32, y: i32 }} {declaration} {function}");
                compile(&source, profile).unwrap_or_else(|d| panic!("{source}\n{d:?}"));
            }
        }
    }
}

#[test]
fn external_call_rejections_match_ordinary_messages_and_argument_sites() {
    for (parameters, body, site, highlight, message) in [
        (
            "p: &i32",
            "let x = 1; inspect(x);",
            "x);",
            "x",
            "reference parameter requires an explicit reference argument with matching access",
        ),
        (
            "p: &i32",
            "let x = 1; inspect(&mut x);",
            "&mut x",
            "&mut x",
            "reference argument access does not match the parameter",
        ),
        (
            "p: &mut i32",
            "let mut x = 1; inspect(&x);",
            "&x",
            "&x",
            "reference argument access does not match the parameter",
        ),
        (
            "p: i32",
            "let x = 1; inspect(&x);",
            "&x",
            "&x",
            "reference argument cannot be passed to a value parameter",
        ),
        (
            "p: &mut i32",
            "let x = 1; inspect(&mut x);",
            "x);",
            "x",
            "cannot create mutable reference to immutable place `x`",
        ),
        (
            "p: &i32",
            "let x: u32 = 1; inspect(&x);",
            "&x",
            "&x",
            "expected `i32`, found `u32`",
        ),
        (
            "p: &i32",
            "inspect(&1);",
            "&1",
            "&",
            "reference argument requires a place",
        ),
        (
            "p: &i32",
            "let x = 1; inspect(&(x + 1));",
            "&(x + 1)",
            "&",
            "reference argument requires a place",
        ),
        (
            "p: &mut i32, q: &i32",
            "let mut x = 1; inspect(&mut x, &x);",
            "&x",
            "&x",
            "overlapping reference arguments are not allowed when either is mutable",
        ),
        (
            "p: &i32, q: &mut i32",
            "let mut x = 1; inspect(&x, &mut x);",
            "&mut x",
            "&mut x",
            "overlapping reference arguments are not allowed when either is mutable",
        ),
        (
            "p: &mut i32, q: &mut i32",
            "let mut x = 1; inspect(&mut x, &mut x);",
            "&mut x);",
            "&mut x",
            "overlapping reference arguments are not allowed when either is mutable",
        ),
        (
            "p: &mut i32, q: &i32",
            "let mut a: [i32; 2] = [1, 2]; let i = 0; inspect(&mut a[i], &a[0]);",
            "&a[0]",
            "&a[0]",
            "overlapping reference arguments are not allowed when either is mutable",
        ),
        (
            "p: &mut i32",
            "let mut x = 1; let y = inspect(&mut x) + x;",
            "x;",
            "x",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "p: &mut i32",
            "let mut x = 1; combine(x, inspect(&mut x));",
            "x, inspect",
            "x",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "p: &mut i32",
            "let mut x = 1; x = inspect(&mut x);",
            "x = inspect",
            "x",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "p: &mut i32",
            "let mut h = Handle { n: 1 }; combine(inspect(&mut h.n), count(h));",
            "h));",
            "h",
            "place overlaps a mutable reference call in the same full expression",
        ),
    ] {
        for profile in PROFILES {
            let mut relative_spans = Vec::new();
            for external in [false, true] {
                let declaration = call_declaration(parameters, external);
                let prefix = format!(
                    "#[move] struct Handle {{ n: i32 }} fn count(h: Handle) -> i32 {{ return 1; }} fn combine(a: i32, b: i32) {{}} {declaration} fn run() {{ "
                );
                let source = format!("{prefix}{body} }}");
                let diagnostics = compile(&source, profile).expect_err("invalid call must block C");
                assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:?}");
                let diagnostic = &diagnostics[0];
                assert_eq!(diagnostic.message, message, "{source}");
                let start = prefix.len() + body.rfind(site).unwrap();
                assert_eq!(
                    diagnostic.span,
                    Span::new(start, start + highlight.len()),
                    "{source}"
                );
                assert_eq!(
                    &source[diagnostic.span.start..diagnostic.span.end],
                    highlight
                );
                relative_spans.push((
                    diagnostic.span.start - prefix.len(),
                    diagnostic.span.end - prefix.len(),
                ));
            }
            assert_eq!(relative_spans[0], relative_spans[1], "{body}");
        }
    }
}
