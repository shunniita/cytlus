use cytlus::diagnostic::{Diagnostic, render_in};
use cytlus::modules::InMemoryModuleSource;
use cytlus::{TargetProfile, compile_program};
use harness::{Fixtures, PROFILES, compile_both, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("repr_c_slices");

suites! {
    struct_arrays_cross_the_c_boundary_in_both_directions: "state",
    slices_from_c_behave_like_ordinary_slices: "borrow",
    c_functions_receive_the_original_elements: "lend",
    an_entry_stops_even_if_its_body_never_does: "minimal",
}

#[test]
fn a_returning_stop_handler_never_resumes_the_call() {
    let run = FIXTURES.run_directory("returning");
    let entry = std::fs::read_to_string(FIXTURES.fixtures().join("minimal/entry.cyt")).unwrap();
    let (profile, name) = PROFILES[1];
    let compilation = run.join("compilation");
    let c = compile_both(&compilation, &[("main.cyt", &entry)], profile).unwrap();
    std::fs::write(run.join(format!("{name}.c")), c).unwrap();
    std::fs::copy(compilation.join("out.h"), run.join(format!("{name}.h"))).unwrap();
    let output = run.join("execution");
    FIXTURES.python(
        "returning.py",
        &[&"--generated", &run, &"--output", &output],
    );
}

const LIBRARY: &str = "#[repr(C)] pub struct Shared { x: i32 } #[repr(C)] struct Hidden { x: i32 } pub struct Plain { x: i32 }";
const LIST: &str =
    "external C slice elements must be fixed-width integers, `c_char` or `#[repr(C)]` structs";
const MOVE_ELEMENT: &str = "array element types cannot contain move types";
const LENGTH: &str = "#[length_of(xs)] n: size_t";

/// 型検査は、型引数付きの構造体を使うか、型引数付きの関数だけを使うかで経路が分かれます。
const PLAIN: &str = "";
const GENERIC_STRUCT: &str = "struct Cell<T> { v: T } ";
const GENERIC_FUNCTION: &str = "fn same<T>(v: T) {} ";

fn compile(files: &[(&str, &str)], profile: TargetProfile) -> Result<String, Vec<Diagnostic>> {
    let mut sources = InMemoryModuleSource::new();
    for (name, text) in files {
        sources.add_file(name, *text);
    }
    compile_program("main.cyt", &sources, profile).map_err(|failure| failure.diagnostics)
}

/// 診断の文言と、`main.cyt` の中で指す文字列を返します。
fn rejections(source: &str) -> Vec<(String, String)> {
    let [hosted, freestanding] = PROFILES.map(|(profile, _)| {
        compile(&[("main.cyt", source), ("lib.cyt", LIBRARY)], profile)
            .err()
            .unwrap_or_default()
    });
    assert_eq!(hosted, freestanding, "{source}");
    hosted
        .into_iter()
        .map(|d| (d.message, source[d.span.start..d.span.end].to_owned()))
        .collect()
}

fn expect(source: &str, expected: &[(&str, &str)]) {
    let found = rejections(source);
    let found: Vec<_> = found
        .iter()
        .map(|(message, place)| (message.as_str(), place.as_str()))
        .collect();
    assert_eq!(found, expected, "{source}");
}

/// 1つの要素を、外部 C 関数と公開関数、`&` と `&mut` で宣言します。
fn for_each_declaration(element: &str, mut check: impl FnMut(&str, &str, String)) {
    for access in ["&", "&mut "] {
        let slice = format!("{access}[{element}]");
        let parameters = format!("xs: {slice}, {LENGTH}");
        check(
            "external",
            &slice,
            format!("extern \"C\" fn f({parameters});"),
        );
        check(
            "exported",
            &slice,
            format!("#[export] fn f({parameters}) {{}}"),
        );
    }
}

#[test]
fn repr_c_structs_are_accepted_on_every_route() {
    for (definitions, element) in [
        (
            "#[repr(C)] struct Inner { ok: bool, f: f32 } #[repr(C)] struct S { inner: Inner, d: f64, n: u8 }",
            "S",
        ),
        ("", "lib.Shared"),
    ] {
        for route in [PLAIN, GENERIC_STRUCT, GENERIC_FUNCTION] {
            for_each_declaration(element, |_, _, declaration| {
                expect(
                    &format!("import lib; {route}{definitions} {declaration}"),
                    &[],
                );
            });
        }
    }
}

#[test]
fn a_struct_without_the_attribute_is_named() {
    for (definitions, element, name) in [
        ("struct S { x: i32 }", "S", "S"),
        ("struct S { x: [i32; 2] }", "S", "S"),
        ("struct S {}", "S", "S"),
        ("", "lib.Plain", "Plain"),
    ] {
        for route in [PLAIN, GENERIC_STRUCT, GENERIC_FUNCTION] {
            for_each_declaration(element, |kind, slice, declaration| {
                let message = format!(
                    "struct `{name}` must be declared with `#[repr(C)]` to be used in {kind} function types"
                );
                expect(
                    &format!("import lib; {route}{definitions} {declaration}"),
                    &[(&message, slice)],
                );
            });
        }
    }
}

#[test]
fn other_elements_get_the_list_of_usable_types() {
    for (definitions, element) in [
        ("", "bool"),
        ("", "f32"),
        ("", "f64"),
        ("", "char"),
        ("", "str"),
        ("", "(i32, i32)"),
        ("", "[i32; 2]"),
        ("enum E { A }", "E"),
    ] {
        for route in [PLAIN, GENERIC_STRUCT, GENERIC_FUNCTION] {
            for_each_declaration(element, |_, slice, declaration| {
                expect(
                    &format!("{route}{definitions} {declaration}"),
                    &[(LIST, slice)],
                );
            });
        }
    }
    // 型引数を含む構造体には属性を付けられないので、名指ししない。
    for (definitions, element) in [
        ("struct Box<T> { v: T }", "Box<i32>"),
        ("struct Box<T> { v: T } struct S { b: Box<i32> }", "S"),
        ("struct S { o: std.Option<i32> }", "S"),
    ] {
        for route in [GENERIC_STRUCT, GENERIC_FUNCTION] {
            for_each_declaration(element, |_, slice, declaration| {
                expect(
                    &format!("import std; {route}{definitions} {declaration}"),
                    &[(LIST, slice)],
                );
            });
        }
    }
}

#[test]
fn earlier_diagnostics_are_not_repeated_for_the_element() {
    const FIELD: &str = "`#[repr(C)]` struct fields must be fixed-width integers, f32, f64, bool or `#[repr(C)]` structs";
    for (definitions, element, message, place) in [
        (
            "#[repr(C)] struct S { x: [i32; 2] }",
            "S",
            FIELD,
            "[i32; 2]",
        ),
        (
            "#[repr(C)] struct S {}",
            "S",
            "`#[repr(C)]` struct `S` must have at least one field",
            "S",
        ),
        (
            "#[repr(C)] struct S { s: S }",
            "S",
            "recursive value containment gives this structure an infinite size",
            "s",
        ),
        (
            "#[repr(C)] struct Box<T> { v: T }",
            "Box<i32>",
            "generic structs cannot have `#[repr(C)]`",
            "#[repr(C)]",
        ),
        ("", "Missing", "undefined type name `Missing`", "Missing"),
        (
            "",
            "lib.Hidden",
            "struct `Hidden` is not public in module `lib`",
            "lib.Hidden",
        ),
        (
            "",
            "c_int",
            "C integer type `c_int` can only be used at the C boundary and in local variables; convert with `as`",
            "c_int",
        ),
        (
            "",
            "Unit",
            "`Unit` is not allowed in this type position",
            "Unit",
        ),
    ] {
        for route in [PLAIN, GENERIC_STRUCT, GENERIC_FUNCTION] {
            for_each_declaration(element, |_, _, declaration| {
                expect(
                    &format!("import lib; {route}{definitions} {declaration}"),
                    &[(message, place)],
                );
            });
        }
    }
}

/// v0.5.0 でも、型引数付きの構造体を含むプログラムだけは同じ診断が2件出ます。
#[test]
fn move_elements_keep_their_diagnostics() {
    const REPR: &str = "`#[repr(C)]` structs cannot be or contain move types";
    for (definitions, element, definition) in [
        ("#[move] struct S { x: i32 }", "S", None),
        ("#[move] struct M { x: i32 } struct S { m: M }", "S", None),
        (
            "#[move] struct M { x: i32 } #[repr(C)] struct S { m: M }",
            "S",
            Some((REPR, "#[repr(C)]")),
        ),
        ("extern \"C\" type H;", "H", None),
    ] {
        for (route, count) in [(PLAIN, 1), (GENERIC_STRUCT, 2), (GENERIC_FUNCTION, 1)] {
            for_each_declaration(element, |_, _, declaration| {
                let array = format!("[{element}]");
                let mut expected = Vec::from_iter(definition);
                expected.extend(vec![(MOVE_ELEMENT, array.as_str()); count]);
                expect(&format!("{route}{definitions} {declaration}"), &expected);
            });
        }
    }
}

#[test]
fn lengths_follow_the_rules_of_integer_slices() {
    // `Row` と `i32` は同じ長さなので、位置もそのまま比べられる。
    const DEFINITION: &str = "#[repr(C)] struct Row { x: i32 } ";
    for parameters in [
        "xs: &[Row]",
        "xs: &mut [Row], n: size_t",
        "xs: &[Row], #[length_of(ys)] n: size_t",
        "xs: &[Row], #[length_of(xs)] n: size_t, #[length_of(xs)] m: size_t",
        "xs: &[Row], #[length_of(xs)] n: bool",
        "xs: &[Row], #[length_of(xs)] n: &size_t",
        "xs: &[Row], #[length_of(n)] n: size_t",
        "a: &[Row], #[length_of(a)] n: size_t, b: &mut [Row]",
    ] {
        for route in [PLAIN, GENERIC_STRUCT, GENERIC_FUNCTION] {
            for (start, end) in [("extern \"C\" fn f(", ");"), ("#[export] fn f(", ") {}")] {
                let source = format!("{route}{DEFINITION}{start}{parameters}{end}");
                let found = rejections(&source);
                let integers = rejections(&source.replace("[Row]", "[i32]"));
                let integers: Vec<_> = integers
                    .into_iter()
                    .map(|(message, place)| (message, place.replace("[i32]", "[Row]")))
                    .collect();
                assert!(!found.is_empty(), "{source}");
                assert!(
                    !found.iter().any(|(message, _)| message == LIST),
                    "{source}"
                );
                assert_eq!(found, integers, "{source}");
            }
        }
    }
}

#[test]
fn callbacks_and_results_still_reject_struct_slices() {
    const STATE: &str = "callback state must be a mutable object reference (`&mut T`), not a shared reference or slice";
    const RESULT: &str = "reference types are only allowed as function parameter types";
    for (declaration, message, place) in [
        ("#[callback] fn f(xs: &[S]) {}", STATE, "&[S]"),
        ("extern \"C\" fn f(call: fn(&[S]) -> i32);", STATE, "&[S]"),
        ("extern \"C\" fn f() -> &[S];", RESULT, "&"),
    ] {
        for route in [PLAIN, GENERIC_STRUCT, GENERIC_FUNCTION] {
            expect(
                &format!("{route}#[repr(C)] struct S {{ x: i32 }} {declaration}"),
                &[(message, place)],
            );
        }
    }
}

#[test]
fn external_declarations_merge_only_when_everything_matches() {
    const CONFLICT: &str =
        "extern \"C\" function `f` has a conflicting signature with an earlier declaration";
    let declaration = |parameters: &str| format!("extern \"C\" fn f({parameters});");
    let first =
        "xs: &[Row], #[length_of(xs)] n: size_t, ys: &[Row], #[length_of(ys)] m: size_t, k: i32";
    for (second, same) in [
        (
            "a: &[Row], #[length_of(a)] b: size_t, c: &[Row], #[length_of(c)] d: size_t, e: i32",
            true,
        ),
        (&first.replacen("&[Row]", "&[Other]", 1), false),
        (&first.replacen("&[Row]", "&mut [Row]", 1), false),
        (&first.replacen("n: size_t", "n: u32", 1), false),
        (
            "#[length_of(xs)] n: size_t, xs: &[Row], ys: &[Row], #[length_of(ys)] m: size_t, k: i32",
            false,
        ),
        (
            "xs: &[Row], #[length_of(ys)] n: size_t, ys: &[Row], #[length_of(xs)] m: size_t, k: i32",
            false,
        ),
        (&first.replacen("k: i32", "k: i64", 1), false),
    ] {
        check_merge(&declaration(first), &declaration(second), same, CONFLICT);
    }
    let result = declaration(first).replace(");", ") -> i32;");
    check_merge(&declaration(first), &result, false, CONFLICT);
}

/// 統合する場合は、両方のモジュールから呼んで、どちらの宣言も生成 C に残るようにします。
fn check_merge(first: &str, second: &str, same: bool, conflict: &str) {
    const ROWS: &str =
        "#[repr(C)] pub struct Row { x: i32 } #[repr(C)] pub struct Other { x: i32 }";
    let rows = |text: &str| {
        text.replace("[Row]", "[rows.Row]")
            .replace("[Other]", "[rows.Other]")
    };
    let (call, start) = if same {
        (
            "pub fn call(xs: &[rows.Row]) { f(&xs, &xs, 2); }",
            "#[export] fn start(xs: &[rows.Row], #[length_of(xs)] n: size_t) { f(&xs, &xs, 1); other.call(&xs); }",
        )
    } else {
        ("", "")
    };
    for route in [PLAIN, GENERIC_STRUCT, GENERIC_FUNCTION] {
        let other = format!("import rows; {} {call}", rows(second));
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            format!("import rows; import other; {route}{} {start}", rows(first)),
        );
        sources.add_file("other.cyt", other.as_str());
        sources.add_file("rows.cyt", ROWS);
        for (profile, _) in PROFILES {
            match compile_program("main.cyt", &sources, profile) {
                Ok(c) => {
                    assert!(same, "{second}");
                    let declared = c.lines().filter(|line| line.contains(" f("));
                    let declared = declared.filter(|line| !line.starts_with(' ')).count();
                    assert_eq!((declared, c.matches("    f(").count()), (1, 1), "{c}");
                    assert_eq!(c.matches("cytlus_extern_f(").count(), 3, "{c}");
                }
                Err(failure) => {
                    assert!(!same, "{second}: {:?}", failure.diagnostics);
                    let [diagnostic] = failure.diagnostics.as_slice() else {
                        panic!("{second}: {:?}", failure.diagnostics);
                    };
                    assert_eq!(diagnostic.message, conflict);
                    let column = other.find("fn f(").unwrap() + "fn ".len() + 1;
                    let rendered = render_in(&failure.sources, diagnostic);
                    assert!(
                        rendered.contains(&format!(" --> other.cyt:1:{column}\n")),
                        "{rendered}"
                    );
                }
            }
        }
    }
}

const BODY: &str = "#[repr(C)] struct Inner { a: i32, b: bool } #[repr(C)] struct Row { inner: Inner, x: i32 } \
    extern \"C\" fn one(row: &mut Row); extern \"C\" fn many(rows: &[Row], #[length_of(rows)] n: size_t); \
    fn number(x: &mut i32) {} fn read(rows: &[Row]) {} fn write(rows: &mut [Row]) {} fn two(a: &mut [Row], b: &[Row]) {} ";

/// 本体は、通常の関数のスライス引数と同じ結果になります。
#[test]
fn bodies_match_ordinary_functions() {
    for (body, accepted) in [
        ("xs[0] = xs[1];", true),
        (
            "xs[0].x = 1; xs[0].inner.a += 2; xs[0].inner = xs[1].inner;",
            true,
        ),
        ("for row in xs { let k = row.inner.b; }", true),
        (
            "read(&xs); read(&xs[1..2]); write(&mut xs); write(&mut xs[0..1]);",
            true,
        ),
        (
            "many(&xs); many(&xs[0..0]); one(&mut xs[0]); number(&mut xs[0].inner.a);",
            true,
        ),
        ("xs = xs;", false),
        ("let k = xs;", false),
        ("xs[0].missing = 1;", false),
        ("xs[0] == xs[1];", false),
        ("two(&mut xs, &xs);", false),
        ("two(&mut xs[0..1], &xs[1..2]);", false),
    ] {
        check_body("&mut [Row]", body, accepted);
    }
    for (body, accepted) in [
        (
            "let k = xs[0]; let j = xs[0].inner.a; many(&xs); read(&xs[0..1]);",
            true,
        ),
        ("xs[0] = xs[1];", false),
        ("xs[0].x = 1;", false),
        ("xs[0].inner.a = 1;", false),
        ("write(&mut xs);", false),
        ("one(&mut xs[0]);", false),
    ] {
        check_body("&[Row]", body, accepted);
    }
}

fn check_body(slice: &str, body: &str, accepted: bool) {
    for route in [PLAIN, GENERIC_STRUCT, GENERIC_FUNCTION] {
        let exported = rejections(&format!(
            "{route}{BODY}#[export] fn f(xs: {slice}, {LENGTH}) {{ {body} }}"
        ));
        let ordinary = rejections(&format!("{route}{BODY}fn f(xs: {slice}) {{ {body} }}"));
        assert_eq!(exported, ordinary, "{slice}: {body}");
        assert_eq!(exported.is_empty(), accepted, "{body}: {exported:?}");
    }
}

#[test]
fn calls_take_no_length_and_reject_overlaps() {
    const OVERLAP: &str = "overlapping reference arguments are not allowed when either is mutable";
    let exported = "#[export] fn g(a: &mut [Row], #[length_of(a)] n: size_t, b: &[Row], #[length_of(b)] m: size_t) {}";
    let external = "extern \"C\" fn g(a: &mut [Row], #[length_of(a)] n: size_t, b: &[Row], #[length_of(b)] m: size_t);";
    let rows = "[Row { inner: Inner { a: 1, b: true }, x: 2 }; 3]";
    for declaration in [exported, external] {
        for (call, expected) in [
            ("g(&mut u, &v);", None),
            ("g(&mut u[1..3], &v[0..0]);", None),
            ("g(&mut u, &u);", Some((OVERLAP, "&u"))),
            ("g(&mut u, &u[0..1]);", Some((OVERLAP, "&u[0..1]"))),
            (
                "g(&mut u, 3 as size_t, &v, 3 as size_t);",
                Some(("`g` takes 2 argument(s) but 4 were supplied", "g")),
            ),
        ] {
            expect(
                &format!(
                    "{BODY}{declaration} fn run() {{ let mut u: [Row; 3] = {rows}; let v: [Row; 3] = {rows}; {call} }}"
                ),
                &Vec::from_iter(expected),
            );
        }
    }
}

const DECLARATIONS: &str = r#"
#[repr(C)] struct Holder { first: Point, tag: i8 }
#[repr(C)] struct Point { x: i32, g: f64 }
#[repr(C)] struct Cell { deep: Deep, n: u16 }
#[repr(C)] struct Deep { ok: bool, f: f32 }
#[repr(C)] struct Foreign { inner: Hidden }
#[repr(C)] struct Hidden { b: u64 }
extern "C" fn c_cells(#[length_of(cells)] count: c_int, cells: &mut [Cell], rest: &[Point], #[length_of(rest)] n: u8) -> i32;
extern "C" fn c_foreign(items: &[Foreign], #[length_of(items)] n: size_t);
#[export] fn read_cells(cells: &[Cell], #[length_of(cells)] n: size_t) -> bool { return cells.len > 1; }
#[export] fn every_use(#[length_of(s)] n: u32, v: Point, r: &Point, s: &mut [Point], h: Holder) -> Point { return v; }
"#;

const HEADER: &str = "#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>

typedef struct Point {
    int32_t x;
    double g;
} Point;

typedef struct Holder {
    Point first;
    int8_t tag;
} Holder;

typedef struct Deep {
    bool ok;
    float f;
} Deep;

typedef struct Cell {
    Deep deep;
    uint16_t n;
} Cell;

bool read_cells(const Cell *cells, size_t n);
Point every_use(uint32_t n, Point v, const Point *r, Point *s, Holder h);
";

const PROTOTYPES: [&str; 4] = [
    "bool read_cells(const Cell *cells, size_t n)",
    "Point every_use(u32 n, Point v, const Point *r, Point *s, Holder h)",
    "extern i32 c_cells(int count, Cell *cells, const Point *rest, u8 n)",
    "extern void c_foreign(const Foreign *items, size_t n)",
];

/// 構造体の名前、フィールド、先に定義が要る構造体です。
const STRUCTS: [(&str, &str, Option<&str>); 6] = [
    ("Point", "    i32 x;\n    f64 g;\n", None),
    ("Holder", "    Point first;\n    i8 tag;\n", Some("Point")),
    ("Deep", "    bool ok;\n    f32 f;\n", None),
    ("Cell", "    Deep deep;\n    u16 n;\n", Some("Deep")),
    ("Hidden", "    u64 b;\n", None),
    ("Foreign", "    Hidden inner;\n", Some("Hidden")),
];

/// 手で書いた宣言と構造体が、生成 C に過不足なくあり、使う側より前に定義されるかを調べます。
fn declaration_problems(c: &str) -> Vec<&str> {
    let count = |line: &str| c.lines().filter(|found| *found == line).count();
    let mut problems = Vec::new();
    let mut first_use = c.len();
    for prototype in PROTOTYPES {
        let declaration = format!("{prototype};");
        let defined = usize::from(!prototype.starts_with("extern "));
        let name = prototype.split('(').next().unwrap();
        let name = format!(" {}(", name.rsplit(' ').next().unwrap());
        // 字下げのある行は呼び出しで、ほかは宣言か定義である。
        let mentions = c
            .lines()
            .filter(|line| !line.starts_with(' ') && line.contains(&name))
            .count();
        if count(&declaration) != 1
            || count(&format!("{prototype} {{")) != defined
            || mentions != 1 + defined
        {
            problems.push(prototype);
        }
        first_use = first_use.min(c.find(&declaration).unwrap_or_default());
    }
    let start = |name: &str| c.find(&format!("typedef struct {name} {{"));
    for (name, fields, needed) in STRUCTS {
        let definition = format!("typedef struct {name} {{\n{fields}}} {name};\n");
        let ordered = needed.is_none_or(|needed| start(needed) < start(name))
            && start(name) < Some(first_use);
        if c.matches(&definition).count() != 1 || !ordered {
            problems.push(name);
        }
    }
    problems
}

#[test]
fn declarations_match_the_hand_written_interface() {
    let run = FIXTURES.run_directory("declarations");
    for (profile, name) in PROFILES {
        let directory = run.join(name);
        let c = compile_both(&directory, &[("main.cyt", DECLARATIONS)], profile).unwrap();
        assert_eq!(declaration_problems(&c), [""; 0], "{c}");
        let header = std::fs::read_to_string(directory.join("out.h")).unwrap();
        let body = header.splitn(3, '\n').nth(2).unwrap();
        assert_eq!(body.strip_suffix("#endif\n").unwrap(), HEADER);
        for (from, to) in [
            ("const Cell *cells, size_t n", "Cell *cells, size_t n"),
            ("const Foreign *items", "Foreign *items"),
            ("const Point *rest, u8 n", "const Point *rest, u32 n"),
            ("    bool ok;\n    f32 f;\n", "    f32 f;\n    bool ok;\n"),
        ] {
            assert!(!declaration_problems(&c.replace(from, to)).is_empty());
        }
        let foreign = "extern void c_foreign(const Foreign *items, size_t n);\n";
        let early = c.replace(foreign, "").replacen(
            "typedef struct Foreign {",
            &format!("{foreign}typedef struct Foreign {{"),
            1,
        );
        assert!(!declaration_problems(&early).is_empty());
        let conflicting = format!("{c}extern void c_foreign(Foreign *items, size_t n);\n");
        assert!(!declaration_problems(&conflicting).is_empty());
    }
}

/// 入口は検査と変換だけを行い、受け取った要素を読みません。
#[test]
fn an_entry_only_checks_and_forwards() {
    const ENTRY: &str = "bool read_cells(const Cell *cells, size_t n) {
    Cell cytlus_empty = { 0 };
    const i64 cytlus_length = cytlus_cast_size_t_to_i64(n);
    if (cytlus_length < 0 || (cytlus_length > 0 && cells == 0)) { cytlus_trap(); }
    return cytlus_export_body_0((cytlus_slice_3){ .cytlus_data = cytlus_length == 0 ? &cytlus_empty : cells, .cytlus_len = cytlus_length });";
    for (profile, _) in PROFILES {
        let c = compile(&[("main.cyt", DECLARATIONS)], profile).unwrap();
        assert_eq!(definition(&c, "read_cells"), ENTRY);
    }
}

#[test]
fn unreached_declarations_of_other_modules_are_checked_but_not_emitted() {
    const MODULE: &str = "#[repr(C)] struct Deep { x: i32 } #[repr(C)] struct Dead { d: Deep } #[repr(C)] pub struct Live { x: i32 } \
        extern \"C\" fn dead(items: &[Dead], #[length_of(items)] n: size_t); \
        extern \"C\" fn live(items: &[Live], #[length_of(items)] n: size_t); pub fn call(items: &[Live]) { live(&items); } ";
    let main = "import parts; fn main() -> i32 { let items: [parts.Live; 1] = [parts.Live { x: 1 }]; parts.call(&items); return 0; }";
    for (profile, _) in PROFILES {
        let c = compile(&[("main.cyt", main), ("parts.cyt", MODULE)], profile).unwrap();
        assert!(c.contains("extern void live(const Live *items, size_t n);"));
        assert!(!c.contains("Dead") && !c.contains("Deep") && !c.contains("dead("));
        let broken = MODULE.replace("#[repr(C)] struct Dead", "struct Dead");
        let found = compile(&[("main.cyt", main), ("parts.cyt", &broken)], profile).unwrap_err();
        let messages: Vec<_> = found.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "struct `Dead` must be declared with `#[repr(C)]` to be used in external function types"
            ]
        );
    }
}

/// 関数の定義を、次の関数の手前まで返します。
fn definition<'a>(c: &'a str, name: &str) -> &'a str {
    let name = format!(" {name}(");
    let mut lines = c.match_indices(&name).filter_map(|(at, _)| {
        let start = c[..at].rfind('\n').unwrap() + 1;
        let first = c[start..].lines().next().unwrap();
        (!first.starts_with(' ') && first.ends_with(") {")).then_some(start)
    });
    let start = lines.next().unwrap();
    assert!(lines.next().is_none(), "{name}");
    c[start..].split("\n}\n").next().unwrap()
}

/// 構造体を値として持つ変数か、要素全体を読む式があるかを調べます。
/// 場所を求める `&place`、フィールドへ進む `place.f`、書き込む `place = ...` は読み取りではありません。
fn copies_a_struct(body: &str) -> bool {
    let holds = |ty: &str| {
        let declared = format!("    {ty} ");
        body.split(&declared)
            .skip(1)
            .any(|rest| !rest.starts_with('*'))
    };
    let reads = |start: &str, open: char, close: char| {
        body.match_indices(start).any(|(at, _)| {
            let mut depth = 0;
            let end = body[at..]
                .find(|c| {
                    depth += i32::from(c == open) - i32::from(c == close);
                    c == close && depth == 0
                })
                .unwrap();
            let before = body[..at]
                .trim_end_matches(|c: char| c.is_ascii_alphanumeric() || "_.".contains(c));
            let after = &body[at + end + 1..];
            !before.ends_with('&') && !after.starts_with('.') && !after.starts_with(" = ")
        })
    };
    holds("Nested")
        || holds("Inner")
        || reads("cytlus_data[", '[', ']')
        || reads("(*cytlus_temp", '(', ')')
}

/// 公開関数の入口と本体を返します。
fn entry_and_body<'a>(c: &'a str, function: &str) -> [&'a str; 2] {
    let entry = definition(c, function);
    let call = entry.split("cytlus_export_body_").nth(1).unwrap();
    let number = call.split('(').next().unwrap();
    [
        entry,
        definition(c, &format!("cytlus_export_body_{number}")),
    ]
}

/// 入口は、空の変数、長さ、検査、本体の呼び出しの4文だけで、受け取ったポインターを1回ずつ検査して渡します。
fn only_forwards(entry: &str) -> bool {
    let lines: Vec<_> = entry.lines().collect();
    lines.len() == 5
        && lines[1].ends_with(" = { 0 };")
        && lines[3].contains(" && items == 0)")
        && lines[4].contains(" : items, ")
        && entry.matches("items").count() == 3
}

/// 未初期化の値は、使われなければコピーしても検査に現れないので、生成 C を直接調べます。
#[test]
fn field_accesses_do_not_copy_whole_elements() {
    let source = std::fs::read_to_string(FIXTURES.fixtures().join("borrow/entry.cyt")).unwrap();
    for (profile, _) in PROFILES {
        let c = compile(&[("main.cyt", &source)], profile).unwrap();
        for function in ["scan", "edit"] {
            let [entry, body] = entry_and_body(&c, function);
            assert!(only_forwards(entry) && copies_a_struct(body), "{body}");
        }
        for function in ["fill_only", "one_field", "unread", "lend_again"] {
            let [entry, body] = entry_and_body(&c, function);
            assert!(only_forwards(entry), "{entry}");
            assert!(!copies_a_struct(body), "{body}");
            let entry = format!("{entry}\n    Nested copy = items[0];");
            assert!(!only_forwards(&entry));
            for copy in [
                "Nested copy = *cytlus_temp0;",
                "(*cytlus_temp0) = (*cytlus_temp1);",
                "(*cytlus_temp0) = items.cytlus_data[0];",
            ] {
                assert!(copies_a_struct(&format!("{body}\n    {copy}")), "{copy}");
            }
        }
    }
}
