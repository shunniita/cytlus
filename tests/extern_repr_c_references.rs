use std::fs;
use std::path::Path;
use std::process::Command;

use cytlus::diagnostic::{Diagnostic, Span, render};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program};

const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn modules(root: &str, module: &str) -> InMemoryModuleSource {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("root.cyt", root);
    sources.add_file("m.cyt", module);
    sources
}

fn assert_prototypes(root_prefix: &str, additional_c: &[&str]) {
    let root = format!(
        r#"import api;
{root_prefix}
#[repr(C)] struct Point {{ x: i32 }}
extern "C" fn inspect(read: &Point, write: &mut Point, count: i32, value: Point, index: &u32);
#[export] fn run() {{ api.invoke(); }}
"#
    );
    let mut sources = modules(&root, "#[repr(C)] pub struct Segment { x: i32 }");
    sources.add_file(
        "api.cyt",
        r#"import m;
extern "C" fn inspect_import(read: &m.Segment, write: &mut m.Segment);
pub fn invoke() {
    let one = m.Segment { x: 1 };
    let mut two = m.Segment { x: 2 };
    inspect_import(&one, &mut two);
}
"#,
    );
    for profile in PROFILES {
        let c = compile_program("root.cyt", &sources, profile)
            .unwrap_or_else(|failure| panic!("{profile:?}: {failure:?}"));
        for prototype in [
            "extern void inspect(const Point *read, Point *write, i32 count, Point value, const u32 *index);",
            "extern void inspect_import(const Segment *read, Segment *write);",
        ] {
            assert!(c.contains(prototype), "{profile:?}: {c}");
        }
        for expected in additional_c {
            assert!(c.contains(expected), "{profile:?}: {c}");
        }
    }
}

#[test]
fn ordinary_declarations_accept_local_and_imported_struct_references() {
    assert_prototypes("", &[]);
}

const REFERENCE_BOUNDARY: &str = "references cannot be used at the external C boundary";
const REFERENCE_RETURN: &str = "reference types are only allowed as function parameter types";
const INVALID_FIELD: &str = "`#[repr(C)]` struct fields must be fixed-width integers, f32, f64, bool or `#[repr(C)]` structs";
const RECURSIVE: &str = "recursive value containment gives this structure an infinite size";
const REPR_MOVE: &str = "`#[repr(C)]` structs cannot be or contain move types";
const ABI_MOVE: &str =
    "move types cannot be used in external function types at the external C boundary";
const PRIVATE_SECRET: &str = "struct `Secret` is not public in module `m`";
const VALID_REPR_C: &str = "#[repr(C)] struct S { x: i32 }\n";

fn at(source: &str, context: &str, highlight: &str, message: &str) -> Diagnostic {
    let start = source.find(context).unwrap() + context.find(highlight).unwrap();
    Diagnostic::new(message, Span::new(start, start + highlight.len()))
}

fn error(source: &str, highlight: &str, message: &str) -> Diagnostic {
    at(source, highlight, highlight, message)
}

fn assert_rejected(prefix: &str, source: &str, module: &str, expected: &[Diagnostic]) {
    let import = if module.is_empty() { "" } else { "import m;\n" };
    let root = format!("{import}{prefix}{source}");
    let offset = import.len() + prefix.len();
    let expected: Vec<_> = expected
        .iter()
        .map(|d| {
            Diagnostic::new(
                &d.message,
                Span::new(d.span.start + offset, d.span.end + offset),
            )
        })
        .collect();
    let files = [("root.cyt", root.as_str()), ("m.cyt", module)];
    let expected: Vec<_> = expected
        .iter()
        .map(|d| ("root.cyt", root.as_str(), d))
        .collect();
    assert_program_rejected(&files, &expected);
}

fn assert_program_rejected(files: &[(&str, &str)], expected: &[(&str, &str, &Diagnostic)]) {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("extern_repr_c_references")
        .join(std::process::id().to_string())
        .join(std::thread::current().name().unwrap());
    fs::create_dir_all(&directory).unwrap();
    let mut sources = InMemoryModuleSource::new();
    for &(path, source) in files {
        sources.add_file(path, source);
        fs::write(directory.join(path), source).unwrap();
    }
    let expected_stderr: String = expected
        .iter()
        .map(|(path, source, d)| format!("{}\n\n", render(d, source, path)))
        .collect();
    let expected: Vec<_> = expected
        .iter()
        .map(|(path, _, d)| (*path, d.span, d.message.as_str()))
        .collect();

    for profile in PROFILES {
        let failure = compile_program("root.cyt", &sources, profile).unwrap_err();
        let actual: Vec<_> = failure
            .diagnostics
            .iter()
            .map(|d| {
                let (file, span) = failure.sources.locate(d.span);
                (file.display_path.as_str(), span, d.message.as_str())
            })
            .collect();
        assert_eq!(actual, expected, "{profile:?}\n{files:?}");

        let mut cli = Command::new(env!("CARGO_BIN_EXE_cytlusc"));
        if profile == TargetProfile::Freestanding {
            cli.arg("--freestanding");
        }
        let output = cli
            .current_dir(&directory)
            .arg("root.cyt")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{profile:?}\n{files:?}");
        assert!(output.stdout.is_empty(), "{profile:?}\n{files:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            expected_stderr,
            "{profile:?}\n{files:?}"
        );
    }
    for (path, _) in files {
        fs::remove_file(directory.join(path)).unwrap();
    }
    fs::remove_dir(directory).unwrap();
}

fn external(definitions: &str, ty: &str) -> String {
    format!("{definitions}\nextern \"C\" fn inspect(p: {ty});")
}

fn rejected_repr_c_definitions(prefix: &str) {
    for (definition, ty, marker, highlight, message) in [
        (
            "#[repr(C)] struct Empty {}",
            "&Empty",
            "struct Empty",
            "Empty",
            "`#[repr(C)]` struct `Empty` must have at least one field",
        ),
        (
            "#[repr(C)] struct Bad { x: str }",
            "&mut Bad",
            "x: str",
            "str",
            INVALID_FIELD,
        ),
        (
            "#[repr(C)] struct Ring { next: Ring }",
            "&Ring",
            "next:",
            "next",
            RECURSIVE,
        ),
        (
            "#[repr(C)] struct Outer { inner: Inner }\n#[repr(C)] struct Inner { outer: Outer }",
            "&Outer",
            "inner:",
            "inner",
            RECURSIVE,
        ),
        (
            "#[repr(C)] struct aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa { x: i32 }",
            "&aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "struct aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "`#[repr(C)]` struct name `aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa` must be ASCII letters, digits and underscores, start with a letter and be at most 31 characters",
        ),
        (
            "#[repr(C)] struct main { x: i32 }",
            "&main",
            "struct main",
            "main",
            "`#[repr(C)]` struct name `main` conflicts with the C `main` function",
        ),
    ] {
        let source = external(definition, ty);
        assert_rejected(
            prefix,
            &source,
            "",
            &[at(&source, marker, highlight, message)],
        );
    }

    let source = external("#[repr(C)] struct INT_MAX { x: i32 }", "&INT_MAX");
    assert_rejected(
        prefix,
        &source,
        "",
        &[
            error(
                &source,
                "INT_MAX",
                "`INT_MAX` is a macro from a C header the generated code includes and cannot be used as a struct name",
            ),
            error(&source, "&", REFERENCE_BOUNDARY),
        ],
    );

    for definition in [
        "#[move] #[repr(C)] struct Bad { x: i32 }",
        "#[move] struct Handle { x: i32 }\n#[repr(C)] struct Bad { handle: Handle }",
        "#[move] struct Handle { x: i32 }\nstruct Inner { handle: Handle }\n#[repr(C)] struct Bad { inner: Inner }",
    ] {
        let source = external(definition, "&mut Bad");
        assert_rejected(
            prefix,
            &source,
            "",
            &[
                error(&source, "#[repr(C)]", REPR_MOVE),
                error(&source, "&mut Bad", ABI_MOVE),
            ],
        );
    }
}

fn rejected_boundaries(prefix: &str) {
    for (definitions, referent) in [
        ("struct Hidden { x: i32 }", "Hidden"),
        ("#[move] struct Handle { x: i32 }", "Handle"),
        ("", "bool"),
        ("", "f32"),
        ("", "f64"),
        ("", "str"),
        ("enum E { One }", "E"),
        ("", "[i32; 2]"),
    ] {
        for access in ["&", "&mut "] {
            let source = external(definitions, &format!("{access}{referent}"));
            assert_rejected(
                prefix,
                &source,
                "",
                &[error(&source, "&", REFERENCE_BOUNDARY)],
            );
        }
    }
    for ty in ["&[S]", "&mut [S]"] {
        let source = external(VALID_REPR_C, ty);
        assert_rejected(
            prefix,
            &source,
            "",
            &[
                error(
                    &source,
                    ty,
                    "slice parameter `p` of an external C function needs a length parameter marked `#[length_of(p)]`",
                ),
                error(
                    &source,
                    ty,
                    "external C slice elements must be fixed-width integers or `c_char`",
                ),
            ],
        );
    }
}

fn rejected_visibility_and_declaration_forms(prefix: &str) {
    for ty in ["m.Secret", "&m.Secret", "&mut m.Secret"] {
        let source = external("", ty);
        assert_rejected(
            prefix,
            &source,
            "#[repr(C)] struct Secret { x: i32 }",
            &[error(&source, "m.Secret", PRIVATE_SECRET)],
        );
    }

    for (declaration, highlight, message) in [
        ("extern \"C\" fn inspect() -> &S;", "&", REFERENCE_RETURN),
        ("#[export] fn inspect(p: &S) {}", "&", REFERENCE_BOUNDARY),
        (
            "#[export] fn inspect() -> &S { return S { x: 0 }; }",
            "&",
            REFERENCE_RETURN,
        ),
        (
            "pub extern \"C\" fn inspect(p: &S);",
            "pub",
            "`pub` is not allowed before `extern`",
        ),
    ] {
        let source = format!("{VALID_REPR_C}{declaration}");
        assert_rejected(prefix, &source, "", &[error(&source, highlight, message)]);
    }
}

#[test]
fn ordinary_declarations_reject_invalid_repr_c_definitions() {
    rejected_repr_c_definitions("");
}

fn assert_ordinary_diagnostics(prefix: &str) {
    rejected_repr_c_definitions(prefix);
    rejected_boundaries(prefix);
    rejected_visibility_and_declaration_forms(prefix);
    for referent in ["(i32, i32)", "fn(i32) -> i32"] {
        for access in ["&", "&mut "] {
            let source = external("", &format!("{access}{referent}"));
            assert_rejected(
                prefix,
                &source,
                "",
                &[error(&source, "&", REFERENCE_BOUNDARY)],
            );
        }
    }
    for (definitions, ty, module, highlight) in [
        ("", "&Missing", "", "&"),
        ("", "&missing.S", "", "&"),
        ("", "&m.Hidden", "struct Hidden { x: i32 }", "&"),
        ("", "&Unit", "", "&"),
        (VALID_REPR_C, "&&S", "", "&&"),
    ] {
        let source = external(definitions, ty);
        assert_rejected(
            prefix,
            &source,
            module,
            &[error(&source, highlight, REFERENCE_BOUNDARY)],
        );
    }
}

#[test]
fn ordinary_declarations_preserve_boundary_and_visibility_diagnostics() {
    assert_ordinary_diagnostics("");
}

const STD: &str = "import std;\n";
const STD_USED: &str = "fn touch_std(x: std.Option<i32>) {}\n";

#[test]
fn std_import_accepts_local_and_imported_struct_references() {
    assert_prototypes(STD, &[]);
}

fn rejected_collected_referents(prefix: &str) {
    for (definitions, ty, module, highlight, message) in [
        (
            "",
            "&Missing",
            "",
            "Missing",
            "undefined type name `Missing`",
        ),
        ("", "&missing.S", "", "missing", "unknown module `missing`"),
        (
            "",
            "&m.Hidden",
            "struct Hidden { x: i32 }",
            "m.Hidden",
            "struct `Hidden` is not public in module `m`",
        ),
        (
            "",
            "&Unit",
            "",
            "Unit",
            "`Unit` is not allowed in this type position",
        ),
    ] {
        let source = external(definitions, ty);
        assert_rejected(
            prefix,
            &source,
            module,
            &[
                error(&source, "&", REFERENCE_BOUNDARY),
                error(&source, highlight, message),
            ],
        );
    }
    for (referent, message) in [
        (
            "(i32, i32)",
            "tuple types are only supported in ordinary value declarations",
        ),
        (
            "fn(i32) -> i32",
            "function types are only allowed as ordinary named function parameter types",
        ),
    ] {
        for access in ["&", "&mut "] {
            let source = external("", &format!("{access}{referent}"));
            assert_rejected(
                prefix,
                &source,
                "",
                &[
                    error(&source, "&", REFERENCE_BOUNDARY),
                    error(&source, referent, message),
                ],
            );
        }
    }
    let source = external(VALID_REPR_C, "&&S");
    assert_rejected(
        prefix,
        &source,
        "",
        &[
            error(&source, "&&", "references to references are not allowed"),
            error(&source, "&&", REFERENCE_BOUNDARY),
        ],
    );
}

#[test]
fn std_import_preserves_declaration_diagnostics() {
    assert_ordinary_diagnostics(STD);
    rejected_repr_c_definitions(STD_USED);
    rejected_boundaries(STD_USED);
    rejected_visibility_and_declaration_forms(STD_USED);
    rejected_collected_referents(STD_USED);
}

const CUSTOM_GENERIC: &str = "\
struct Box<T> { value: T }
#[export] fn instantiate() -> i32 { let x = Box::<i32>{ value: 3 }; return x.value; }
";

#[test]
fn custom_generic_type_accepts_local_and_imported_struct_references() {
    assert_prototypes(
        CUSTOM_GENERIC,
        &[
            "typedef struct cytlus_generic_struct_",
            "i32 value;\n}",
            ".value = 3 };",
        ],
    );
}

#[test]
fn reference_type_arguments_keep_arity_and_repr_c_diagnostics() {
    for (ty, message) in [
        ("S<i32>", "expected 0 type arguments for `S`, found 1"),
        ("S<i32, i32>", "expected 0 type arguments for `S`, found 2"),
    ] {
        let source = external(VALID_REPR_C, &format!("&{ty}"));
        for prefix in ["", CUSTOM_GENERIC] {
            assert_rejected(
                prefix,
                &source,
                "",
                &[
                    error(&source, "&", REFERENCE_BOUNDARY),
                    error(&source, ty, message),
                ],
            );
        }
    }

    for repr in ["", "#[repr(C)] "] {
        let definition = format!("{repr}struct G<T> {{ x: T }}");
        for (ty, arity_error) in [
            ("G", Some("expected 1 type argument for `G`, found 0")),
            ("G<i32>", None),
            (
                "G<i32, i32>",
                Some("expected 1 type argument for `G`, found 2"),
            ),
        ] {
            let source = external(&definition, &format!("&{ty}"));
            let mut expected = Vec::new();
            if !repr.is_empty() {
                expected.push(error(
                    &source,
                    "#[repr(C)]",
                    "generic structs cannot have `#[repr(C)]`",
                ));
            }
            expected.push(error(&source, "&", REFERENCE_BOUNDARY));
            if let Some(message) = arity_error {
                expected.push(at(&source, &format!("&{ty}"), ty, message));
            }
            assert_rejected(CUSTOM_GENERIC, &source, "", &expected);
        }
    }
}

#[test]
fn custom_generic_type_preserves_declaration_diagnostics() {
    rejected_repr_c_definitions(CUSTOM_GENERIC);
    rejected_boundaries(CUSTOM_GENERIC);
    rejected_visibility_and_declaration_forms(CUSTOM_GENERIC);
    rejected_collected_referents(CUSTOM_GENERIC);
}

const SIGNATURE_TYPES: &str = "\
#[repr(C)] pub struct S { x: i32 }
#[repr(C)] pub struct T { x: i32 }
";
const INSPECT_PROTOTYPE: &str = "extern i32 inspect(const S *p);";

fn assert_inspect_prototype(c: &str) {
    let prototypes: Vec<_> = c
        .lines()
        .filter(|line| line.starts_with("extern ") && line.contains(" inspect("))
        .collect();
    assert_eq!(prototypes, [INSPECT_PROTOTYPE], "{c}");
}

fn assert_merged_signatures(prefix: &str) {
    let root = format!(
        "import api; import peer;\n{prefix}\n#[export] fn run() -> i32 {{ return api.call() + peer.call(); }}"
    );
    let mut sources = modules(&root, SIGNATURE_TYPES);
    sources.add_file(
        "api.cyt",
        r#"import m;
extern "C" fn inspect(p: &m.S) -> i32;
pub fn call() -> i32 { let p = m.S { x: 1 }; return inspect(&p); }
"#,
    );
    sources.add_file(
        "peer.cyt",
        r#"import m;
extern "C" fn inspect(q: &m.S) -> i32;
pub fn call() -> i32 { let q = m.S { x: 2 }; return inspect(&q); }
"#,
    );
    for profile in PROFILES {
        let c = compile_program("root.cyt", &sources, profile).unwrap();
        assert_inspect_prototype(&c);
        assert_eq!(c.matches("return inspect(").count(), 2, "{profile:?}\n{c}");
    }
}

fn assert_signature_conflicts(prefix: &str) {
    let root = format!("import api; import peer;\n{prefix}");
    let api = r#"import m; extern "C" fn inspect(p: &m.S) -> i32;"#;
    for (param, result) in [
        ("&m.T", "i32"),
        ("&mut m.S", "i32"),
        ("m.S", "i32"),
        ("&m.S", "u32"),
    ] {
        let peer = format!(r#"import m; extern "C" fn inspect(q: {param}) -> {result};"#);
        let diagnostic = error(
            &peer,
            "inspect",
            "extern \"C\" function `inspect` has a conflicting signature with an earlier declaration",
        );
        assert_program_rejected(
            &[
                ("root.cyt", &root),
                ("m.cyt", SIGNATURE_TYPES),
                ("api.cyt", api),
                ("peer.cyt", &peer),
            ],
            &[("peer.cyt", &peer, &diagnostic)],
        );
    }
}

#[test]
fn ordinary_fixed_names_merge_only_identical_signatures() {
    assert_merged_signatures("");
    assert_signature_conflicts("");

    let source = format!(
        r#"{VALID_REPR_C}
extern "C" fn inspect(p: &S);
extern "C" fn inspect(q: &S);
"#
    );
    assert_rejected(
        "",
        &source,
        "",
        &[at(
            &source,
            "inspect(q:",
            "inspect",
            "duplicate function declaration `inspect`",
        )],
    );
}

fn assert_c_order(c: &str, fragments: &[&str]) {
    let mut remaining = c;
    for fragment in fragments {
        let (_, rest) = remaining
            .split_once(fragment)
            .unwrap_or_else(|| panic!("missing or out of order: {fragment}\n{c}"));
        remaining = rest;
    }
}

#[test]
fn ordinary_reachability_keeps_root_and_only_reachable_imported_signatures() {
    let root = r#"import m;
#[repr(C)] struct RootOnly { x: i32 }
#[repr(C)] struct RootArg { x: i32 }
extern "C" fn root_kept(p: &RootArg);
#[export] fn run() { m.invoke(); }
"#;
    let module = r#"
#[repr(C)] struct Segment { start: Point, end: Point }
#[repr(C)] struct Point { x: i32 }
#[repr(C)] struct Unused { start: UnusedPoint }
#[repr(C)] struct UnusedPoint { x: i32 }
extern "C" fn c_touch(a: &Segment, b: &mut Segment);
extern "C" fn c_unused(p: &Unused);
pub fn invoke() {
    let p = Point { x: 1 };
    let a = Segment { start: p, end: p };
    let mut b = a;
    c_touch(&a, &mut b);
}
"#;
    let sources = modules(root, module);
    for profile in PROFILES {
        let c = compile_program("root.cyt", &sources, profile).unwrap();
        let declarations = [
            "typedef struct RootOnly {\n    i32 x;\n} RootOnly;",
            "typedef struct RootArg {\n    i32 x;\n} RootArg;",
            "typedef struct Point {\n    i32 x;\n} Point;",
            "typedef struct Segment {\n    Point start;\n    Point end;\n} Segment;",
            "extern void root_kept(const RootArg *p);",
            "extern void c_touch(const Segment *a, Segment *b);",
        ];
        assert_c_order(&c, &declarations);
        assert!(c.contains("c_touch(&a, &b);"), "{profile:?}\n{c}");
        assert_eq!(c.matches("root_kept(").count(), 1, "{profile:?}\n{c}");
        for emitted in declarations {
            assert_eq!(c.matches(emitted).count(), 1, "{profile:?}\n{c}");
        }
        for removed in [
            "c_unused(",
            "typedef struct Unused {",
            "typedef struct UnusedPoint {",
        ] {
            assert!(!c.contains(removed), "{profile:?}\n{c}");
        }
    }
}

#[test]
fn ordinary_unreachable_imported_declarations_still_check_type_and_visibility() {
    let root = "import api;";
    let module = "#[repr(C)] struct Secret { x: i32 }";
    for (ty, highlight, message) in [
        ("&bool", "&", REFERENCE_BOUNDARY),
        ("&m.Secret", "m.Secret", PRIVATE_SECRET),
    ] {
        let api = format!(r#"import m; extern "C" fn inspect(p: {ty});"#);
        let diagnostic = error(&api, highlight, message);
        assert_program_rejected(
            &[("root.cyt", root), ("m.cyt", module), ("api.cyt", &api)],
            &[("api.cyt", &api, &diagnostic)],
        );
    }
}

const BORROW_TYPES: &str = "\
#[repr(C)] struct S { x: i32 }
#[repr(C)] struct T { x: i32 }
#[repr(C)] struct Segment { start: S, end: S }
fn make() -> S { return S { x: 1 }; }
";
const OVERLAP: &str = "overlapping reference arguments are not allowed when either is mutable";

fn assert_borrowing_accepted(prefix: &str, additional_c: &[&str]) {
    for external in [false, true] {
        let mut source = format!("{BORROW_TYPES}\n");
        for signature in [
            "c_pair(a: &S, b: &mut S)",
            "c_share(a: &S, b: &S)",
            "c_edit(a: &mut S, b: &mut S)",
            "c_step(value: S, place: &mut S)",
        ] {
            if external {
                source.push_str(&format!("extern \"C\" fn {signature};\n"));
            } else {
                source.push_str(&format!("fn {signature} {{}}\n"));
            }
        }
        source.push_str(
            r#"fn run(read: &S, write: &mut S, index: i32) {
    let p = make();
    let mut a = p;
    let mut b = p;
    let mut seg = Segment { start: p, end: p };
    let mut points: [S; 2] = [p, p];
    c_pair(&read, &mut write);
    c_pair(&p, &mut seg.end);
    c_pair(&seg.start, &mut points[index]);
    c_pair(&write, &mut a);
    c_share(&p, &p);
    c_share(&seg.start, &seg.start);
    c_edit(&mut a, &mut b);
    c_edit(&mut seg.start, &mut seg.end);
    c_step(a, &mut a);
}
fn main() -> i32 {
    let mut a = make();
    let mut b = make();
    run(&a, &mut b, 0);
    return 0;
}
"#,
        );
        let root = format!("{prefix}{source}");
        for profile in PROFILES {
            let c = compile_program("root.cyt", &modules(&root, ""), profile).unwrap();
            assert_c_order(
                &c,
                &[
                    "c_pair(&(*read), &(*write));",
                    "c_pair(&p, &seg.end);",
                    "c_pair(&seg.start, ",
                    "&points.cytlus_items[cytlus_index_i64(index, 2u)]",
                    "c_pair(&(*write), &a);",
                    "c_share(&p, &p);",
                    "c_share(&seg.start, &seg.start);",
                    "c_edit(&a, &b);",
                    "c_edit(&seg.start, &seg.end);",
                    "c_step(a, &a);",
                ],
            );
            for fragment in additional_c {
                assert!(c.contains(fragment), "{profile:?}\n{c}");
            }
        }
    }
}

fn assert_borrowing_rejected(prefix: &str) {
    for (signature, caller, context, highlight, message) in [
        (
            "(p: &S)",
            "fn run() { let p = make(); c_call(p); }",
            "p);",
            "p",
            "reference parameter requires an explicit reference argument with matching access",
        ),
        (
            "(p: S)",
            "fn run() { let p = make(); c_call(&p); }",
            "&p);",
            "&p",
            "reference argument cannot be passed to a value parameter",
        ),
        (
            "(p: &mut S)",
            "fn run() { let mut p = make(); c_call(&p); }",
            "&p);",
            "&p",
            "reference argument access does not match the parameter",
        ),
        (
            "(p: &S)",
            "fn run() { let mut p = make(); c_call(&mut p); }",
            "&mut p);",
            "&mut p",
            "reference argument access does not match the parameter",
        ),
        (
            "(p: &S)",
            "fn run() { let p = T { x: 1 }; c_call(&p); }",
            "&p);",
            "&p",
            "expected `S`, found `T`",
        ),
        (
            "(p: &S)",
            "fn run() { c_call(&make()); }",
            "&make()",
            "&",
            "reference argument requires a place",
        ),
        (
            "(p: &mut S)",
            "fn run() { let p = make(); c_call(&mut p); }",
            "p);",
            "p",
            "cannot create mutable reference to immutable place `p`",
        ),
        (
            "(p: &mut S)",
            "fn run() { let seg = Segment { start: make(), end: make() }; c_call(&mut seg.end); }",
            "seg.end",
            "seg.end",
            "cannot create mutable reference to immutable place `seg`",
        ),
        (
            "(p: &mut S)",
            "fn run(p: &S) { c_call(&mut p); }",
            "p);",
            "p",
            "cannot create mutable reference to immutable place `p`",
        ),
        (
            "(a: &mut S, b: &mut S)",
            "fn run() { let mut p = make(); c_call(&mut p, &mut p); }",
            "&mut p);",
            "&mut p",
            OVERLAP,
        ),
        (
            "(a: &Segment, b: &mut S)",
            "fn run() { let mut seg = Segment { start: make(), end: make() }; c_call(&seg, &mut seg.start); }",
            "&mut seg.start",
            "&mut seg.start",
            OVERLAP,
        ),
        (
            "(p: &mut S) -> i32",
            "fn run() -> i32 { let mut p = make(); return c_call(&mut p) + p.x; }",
            "p.x;",
            "p.x",
            "place overlaps a mutable reference call in the same full expression",
        ),
        (
            "(p: &S, value: i32)",
            "#[move] struct Parcel { part: S }\nfn consume(p: Parcel) -> i32 { return p.part.x; }\nfn run(p: Parcel) { c_call(&p.part, consume(p)); }",
            "&p.part",
            "&p.part",
            "reference argument overlaps a move in another argument of the same call",
        ),
    ] {
        let external = format!("extern \"C\" fn c_call{signature};");
        let ordinary = if signature.ends_with("-> i32") {
            format!("fn c_call{signature} {{ return 0; }}")
        } else {
            format!("fn c_call{signature} {{}}")
        };
        for declaration in [external, ordinary] {
            let source = format!("{BORROW_TYPES}{declaration}\n{caller}");
            assert_rejected(
                prefix,
                &source,
                "",
                &[at(&source, context, highlight, message)],
            );
        }
    }
}

#[test]
fn ordinary_external_calls_accept_the_same_borrows_as_ordinary_functions() {
    assert_borrowing_accepted("", &[]);
}

#[test]
fn ordinary_external_calls_preserve_borrowing_and_move_errors() {
    assert_borrowing_rejected("");
}

#[test]
fn std_import_preserves_borrowing_and_fixed_signatures() {
    assert_borrowing_accepted(STD, &[]);
    assert_borrowing_rejected(STD);
    assert_merged_signatures(STD);
    assert_signature_conflicts(STD);
}

#[test]
fn custom_generic_type_preserves_borrowing_and_fixed_signatures() {
    assert_borrowing_accepted(
        CUSTOM_GENERIC,
        &["typedef struct cytlus_generic_struct_", ".value = 3 };"],
    );
    assert_borrowing_rejected(CUSTOM_GENERIC);
    assert_merged_signatures(CUSTOM_GENERIC);
    assert_signature_conflicts(CUSTOM_GENERIC);
}

const GENERIC_FUNCTION: &str = "\
fn identity<T>(value: T) -> T { return value; }
#[export] fn instance_control() -> i32 { return identity::<i32>(7); }
";

#[test]
fn generic_function_instantiation_checks_external_borrows_in_the_concrete_body() {
    for (type_param, ty, type_arg) in [("", "i32", ""), ("<T>", "T", "::<i32>")] {
        for (write, conflict) in [("&mut b", false), ("&mut a", true)] {
            let source = format!(
                r#"{VALID_REPR_C}
extern "C" fn c_edit(a: &S, b: &mut S);
fn relay{type_param}(value: {ty}, a: &mut S, b: &mut S) -> {ty} {{
    c_edit(&a, {write});
    return value;
}}
#[export] fn run() -> i32 {{
    let mut p = S {{ x: 1 }};
    let mut q = S {{ x: 2 }};
    return relay{type_arg}(7, &mut p, &mut q);
}}
"#
            );
            if conflict {
                assert_rejected("", &source, "", &[error(&source, write, OVERLAP)]);
                continue;
            }
            for profile in PROFILES {
                let c = compile_program("root.cyt", &modules(&source, ""), profile).unwrap();
                let relay = if type_param.is_empty() {
                    "relay"
                } else {
                    let start = c.find("cytlus_generic_fn_").unwrap();
                    c[start..].split_once('(').unwrap().0
                };
                assert!(c.contains("extern void c_edit(const S *a, S *b);"), "{c}");
                assert!(
                    c.contains(&format!("return {relay}(7, &p, &q);")),
                    "{profile:?}\n{c}",
                );
                assert_c_order(
                    &c,
                    &[
                        &format!("i32 {relay}(i32 value, S *a, S *b) {{"),
                        "c_edit(&(*a), &(*b));",
                        "return value;",
                    ],
                );
            }
        }
    }
}

#[test]
fn generic_function_instantiation_preserves_declaration_diagnostics_and_fixed_signatures() {
    assert_prototypes(GENERIC_FUNCTION, &["static i32 cytlus_generic_fn_"]);
    rejected_repr_c_definitions(GENERIC_FUNCTION);
    rejected_boundaries(GENERIC_FUNCTION);
    rejected_visibility_and_declaration_forms(GENERIC_FUNCTION);
    rejected_collected_referents(GENERIC_FUNCTION);
    assert_merged_signatures(GENERIC_FUNCTION);
    assert_signature_conflicts(GENERIC_FUNCTION);
}

const POSTFIX_CALL: &str = r#"import std;
#[repr(C)] struct Packet { x: i32 }
extern "C" fn c_head() -> i32;
extern "C" fn c_index() -> i32;
extern "C" fn c_tail() -> i32;
extern "C" fn c_apply(head: i32, read: &Packet, value: i32, write: &mut Packet, tail: i32) -> i32;
#[export] fn try_root(n: i32) -> i32 {
    try_apply(std.Result::<i32, i32>::Ok(n));
    return 0;
}
fn try_apply(input: std.Result<i32, i32>) -> std.Result<i32, i32> {
    let mut p = Packet { x: 1 };
    let mut points: [Packet; 2] = [p, p];
    let value = c_apply(c_head(), &p, input?, &mut points[c_index()], c_tail());
    return std.Result::<i32, i32>::Ok(value);
}
"#;

#[test]
fn postfix_argument_propagates_before_later_borrows_and_the_external_call() {
    for profile in PROFILES {
        let c = compile_program("root.cyt", &modules(POSTFIX_CALL, ""), profile).unwrap();
        let prototype =
            "extern i32 c_apply(i32 head, const Packet *read, i32 value, Packet *write, i32 tail);";
        assert_eq!(c.matches(prototype).count(), 1, "{profile:?}\n{c}");
        let (_, body) = c.rsplit_once(" try_apply(").unwrap();
        assert_c_order(
            body,
            &[
                " = c_head();",
                " = &p;",
                " = input;",
                "if (",
                ".cytlus_tag == UINT64_C(1)) {\n        return (",
                ".cytlus_tag = UINT64_C(1)",
                ".cytlus_payload.cytlus_variant_1.cytlus_field_0",
                ";\n    }\n",
                ".cytlus_payload.cytlus_variant_0.cytlus_field_0;",
                "&points.cytlus_items[cytlus_index_i64(c_index(), 2u)]",
                "value = c_apply(",
                "c_tail());",
                "return (",
                ".cytlus_tag = UINT64_C(0)",
                ".cytlus_field_0 = value",
            ],
        );
        for call in ["c_head()", "c_index()", "c_tail()", "c_apply("] {
            assert_eq!(body.matches(call).count(), 1, "{profile:?}\n{body}");
        }
    }
}

#[test]
fn postfix_argument_preserves_borrow_conflicts_declaration_errors_and_fixed_signatures() {
    let ordinary = POSTFIX_CALL
        .replace("import std;\n", "")
        .replace("std.Result<i32, i32>", "i32")
        .replace("std.Result::<i32, i32>::Ok(n)", "n")
        .replace("input?", "input")
        .replace("std.Result::<i32, i32>::Ok(value)", "value");
    for source in [ordinary.as_str(), POSTFIX_CALL] {
        let conflict = source.replace("&mut points[c_index()]", "&mut p");
        assert_rejected("", &conflict, "", &[error(&conflict, "&mut p", OVERLAP)]);
    }

    rejected_repr_c_definitions(POSTFIX_CALL);
    rejected_boundaries(POSTFIX_CALL);
    rejected_visibility_and_declaration_forms(POSTFIX_CALL);
    rejected_collected_referents(POSTFIX_CALL);
    assert_merged_signatures(POSTFIX_CALL);
    assert_signature_conflicts(POSTFIX_CALL);
}
