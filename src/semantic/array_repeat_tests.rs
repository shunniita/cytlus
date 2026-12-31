use crate::modules::InMemoryModuleSource;
use crate::{TargetProfile, compile_program};

const HOSTED: TargetProfile = TargetProfile::Hosted;

/// 診断を「文言」と「`main.cyt` での位置のソース」の組で返します。受理なら空です。
fn diagnostics(source: &str, profile: TargetProfile) -> Vec<(String, String)> {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    sources.add_file(
        "lib.cyt",
        "pub const N: i32 = 2;\npub const fn twice(n: i32) -> i32 { return n * 2; }\n",
    );
    match compile_program("main.cyt", &sources, profile) {
        Ok(_) => Vec::new(),
        Err(failure) => failure
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let span = diagnostic.span;
                (
                    diagnostic.message.clone(),
                    source[span.start..span.end].to_owned(),
                )
            })
            .collect(),
    }
}

fn one(source: &str) -> (String, String) {
    let mut found = diagnostics(source, HOSTED);
    assert_eq!(found.len(), 1, "{source}: {found:?}");
    found.remove(0)
}

/// 期待型のある位置とない位置。`@` に配列リテラルを置きます。
pub(super) const POSITIONS: [(&str, bool); 28] = [
    ("fn main() { let a: [i32; 2] = @; }", true),
    ("fn main() { let a: [i32; 2] = (@); }", true),
    ("fn main() { let mut a: [i32; 2] = [1, 2]; a = @; }", true),
    (
        "fn main() { let mut a: [[i32; 2]; 1] = [[1, 2]]; a[0] = @; }",
        true,
    ),
    ("fn f() -> [i32; 2] { return @; } fn main() {}", true),
    ("fn t(a: [i32; 2]) {} fn main() { t(@); }", true),
    (
        "fn g<T: Copy>(a: [T; 2], b: T) {} fn main() { g(@, 1i32); }",
        true,
    ),
    (
        "struct S { a: [i32; 2] } fn main() { let s = S { a: @ }; }",
        true,
    ),
    (
        "enum E { P([i32; 2]) } fn main() { let e = E::P(@); }",
        true,
    ),
    (
        "fn main() { let o = std.Option::<[i32; 2]>::Some(@); }",
        true,
    ),
    ("fn main() { let a: [[i32; 2]; 1] = [@]; }", true),
    ("fn main() { let a: ([i32; 2], i32) = (@, 1); }", true),
    (
        "fn main() { let a: [i32; 2] = if true { @ } else { [1, 2] }; }",
        true,
    ),
    (
        "fn main() { let a: [i32; 2] = match (1) { 1 => @, _ => [1, 2] }; }",
        true,
    ),
    (
        "fn main() { let a: [i32; 2] = if true { let k = 1 in @ } else { [1, 2] }; }",
        true,
    ),
    ("fn main() { let [x, y]: [i32; 2] = @; }", true),
    (
        "fn main() { let [x, 1]: [i32; 2] = @ else { return; }; }",
        true,
    ),
    (
        "fn main() { let mut a: [i32; 2] = [1, 2]; let mut b = 1; (a, b) = (@, 2); }",
        true,
    ),
    (
        "fn h(f: fn() -> [i32; 2]) {} fn main() { h(fn() -> [i32; 2] { return @; }); }",
        true,
    ),
    (
        "struct Z { x: i32 } impl Z { fn m(self: Self, a: [i32; 2]) {} fn s(a: [i32; 2]) {} } fn main() { let z = Z { x: 1 }; z.m(@); Z::s(@); }",
        true,
    ),
    (
        "trait Q { fn q(self: Self, a: [i32; 2]); } struct Z { x: i32 } impl Q for Z { fn q(self: Self, a: [i32; 2]) {} } fn main() { let z = Z { x: 1 }; z.q(@); Q::<Z>::q(z, @); }",
        true,
    ),
    ("fn main() { let a = @; }", false),
    ("fn main() { let a: i32 = @; }", false),
    ("fn main() { for x in @ {} }", false),
    ("fn main() { match (@) { _ => {} } }", false),
    ("fn main() { @; }", false),
    ("fn r(a: &[i32; 2]) {} fn main() { r(&@); }", false),
    ("fn id<T>(x: T) {} fn main() { id(@); }", false),
];

#[test]
fn repeats_and_listed_elements_are_typed_at_the_same_positions() {
    for (template, accepted) in POSITIONS {
        let listed = diagnostics(&template.replace('@', "[1, 2]"), HOSTED);
        assert_eq!(listed.is_empty(), accepted, "{template}: {listed:?}");
        let messages = |found: &[(String, String)]| -> Vec<String> {
            found.iter().map(|(message, _)| message.clone()).collect()
        };
        for repeat in ["[0; 2]", "[7; 2]"] {
            let repeated = diagnostics(&template.replace('@', repeat), HOSTED);
            assert_eq!(
                messages(&listed),
                messages(&repeated),
                "{template}: {repeat}"
            );
        }
    }
}

#[test]
fn a_length_follows_the_rules_of_an_array_type() {
    // 同じ長さを配列型に書いた場合と、文言・件数・指す字面を比べる。
    let freestanding = TargetProfile::Freestanding;
    for (prelude, length, profile) in [
        ("", "0", HOSTED),
        ("", "-1", HOSTED),
        ("", "(300u8)", HOSTED),
        ("", "missing", HOSTED),
        ("", "1.5", HOSTED),
        ("const N: i32 = 2;", "N", HOSTED),
        (
            "import lib; const fn sum(a: i32, b: i32) -> i32 { return a + b; }",
            "sum(1, lib.N) - 1",
            HOSTED,
        ),
        ("import lib;", "lib.twice(1)", HOSTED),
        ("import alloc;", "alloc.heap()", freestanding),
    ] {
        let in_type = diagnostics(
            &format!("{prelude} fn f(a: [u8; {length}]) {{}} fn main() {{}}"),
            profile,
        );
        let in_literal = diagnostics(
            &format!("{prelude} fn main() {{ let a: [u8; 2] = [0; {length}]; }}"),
            profile,
        );
        assert_eq!(in_type, in_literal, "{length}");
    }
    for runtime in [
        "fn f(n: i32) { let a: [u8; 2] = [0; n]; } fn main() {}",
        "const n: i32 = 2; fn main() { let n = 2; let a: [u8; 2] = [0; n]; }",
        "const n: i32 = 2; fn f(n: i32) { let a: [u8; 2] = [0; n]; } fn main() {}",
        "fn f<n: Copy>(x: n) { let a: [u8; 2] = [0; n]; } fn main() {}",
        "fn h(f: fn(i32) -> i32) {} fn main() { h(fn(n: i32) -> i32 { let a: [u8; 2] = [0; n]; return 0; }); }",
    ] {
        let expected = "constant expression cannot depend on runtime name `n`";
        assert_eq!(one(runtime), (expected.into(), "n".into()), "{runtime}");
    }
    // 整数リテラル1個だけの長さは、接尾辞によらず個数として読む。
    let suffixed = "fn main() { let a: [u8; 300] = [0; 300u8]; }";
    assert_eq!(diagnostics(suffixed, HOSTED), []);
}

#[test]
fn wrong_counts_values_and_uncopyable_elements_are_reported_separately() {
    let main = |ty: &str, literal: &str| format!("fn main() {{ let a: {ty} = {literal}; }}");
    let count = |found: u32| format!("expected 2 elements, found {found}");
    assert_eq!(one(&main("[u8; 2]", "[0; 3]")), (count(3), "[0; 3]".into()));
    assert_eq!(
        one(&main("[u8; 2]", "[true; 2]")),
        ("expected `u8`, found `bool`".into(), "true".into())
    );
    let mut both = diagnostics(&main("[u8; 2]", "[true; 1]"), HOSTED);
    both.sort();
    assert_eq!(
        both,
        [
            (count(1), "[true; 1]".into()),
            ("expected `u8`, found `bool`".into(), "true".into()),
        ]
    );
    // 接尾辞のないリテラルは、式の中でも期待される要素型になる。
    assert_eq!(diagnostics(&main("[u8; 2]", "[200 + 55; 2]"), HOSTED), []);
    assert_eq!(
        one(&main("[u8; 2]", "[256; 2]")),
        ("`256` does not fit in `u8`".into(), "256".into())
    );
    let copyable =
        |ty: &str| format!("a repeated array element must be copyable, but `{ty}` is not");
    for (parameter, element) in [("T", "T"), ("std.Option<T>", "std.Option<T>")] {
        for length in [1, 2] {
            let source = format!(
                "fn f<T>(x: {parameter}) {{ let a: [{element}; {length}] = [x; {length}]; }} fn main() {{}}"
            );
            assert_eq!(one(&source), (copyable(element), "x".into()), "{source}");
        }
    }
    let moved = "#[move] struct M { x: i32 } fn main() { let a: [M; 1] = [M { x: 1 }; 1]; }";
    assert_eq!(
        one(moved).0,
        "array element types cannot contain move types"
    );
}

#[test]
fn a_repeat_does_not_decide_type_arguments() {
    let source = |call: &str| {
        format!(
            "fn id<T>(x: T) -> T {{ return x; }} fn pair<T>(a: T, b: [T; 4]) {{}} \
             fn check(a: [i32; 4]) -> bool {{ return true; }} fn main() {{ {call}; }}"
        )
    };
    for accepted in [
        "pair(1u8, [0; 4])",
        "id::<[u8; 4]>([0; 4])",
        "id(if check([0; 4]) { 1 } else { 2 })",
        "id(match (check([0; 4])) { true => 1, false => 2 })",
    ] {
        assert_eq!(diagnostics(&source(accepted), HOSTED), [], "{accepted}");
    }
    for rejected in [
        "id([0; 4])",
        "id(if true { [0; 4] } else { [1, 2, 3, 4] })",
        "id(match (1) { 1 => [0; 4], _ => [0; 4] })",
        "id(if true { let k = 1 in [k; 4] } else { [0; 4] })",
    ] {
        let expected =
            "cannot infer type argument `T` of `id`; write them explicitly as `id::<...>`";
        assert_eq!(one(&source(rejected)).0, expected, "{rejected}");
    }
}

#[test]
fn storage_that_never_holds_the_type_parameter_can_be_repeated() {
    for source in [
        "struct P<T> { n: i32 } fn f<T>(p: P<T>) -> [P<T>; 2] { return [p; 2]; }",
        "struct P<T> { n: i32 } fn f<T>(p: P<T>) { let a: [P<T>; 2] = [p; 2]; }",
        "fn f<T: Copy>(x: T) -> [std.Option<T>; 1] { return [std.Option::<T>::Some(x); 1]; }",
    ] {
        assert_eq!(diagnostics(&format!("{source} fn main() {{}}"), HOSTED), []);
    }
}

fn generated(source: &str) -> String {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", source);
    compile_program("main.cyt", &sources, HOSTED).unwrap()
}

#[test]
fn the_size_of_the_generated_c_does_not_follow_the_length() {
    let source = |length: u32| {
        format!(
            "fn f() -> i32 {{ return 7; }} fn r() -> [i32; {length}] {{ return [f(); {length}]; }} \
             fn main() -> i32 {{ let z: [i32; {length}] = [0; {length}]; let a: [i32; {length}] = [f(); {length}]; \
             let b: [i32; {length}] = r(); return a[0] - b[0] + z[0]; }}"
        )
    };
    let shape = |length: u32| {
        generated(&source(length))
            .replace(&format!("_i32_{length}"), "_i32_N")
            .replace(&format!("[{length}]"), "[N]")
            .replace(&format!("items, {length}, "), "items, N, ")
    };
    assert_eq!(shape(16), shape(4096));
    assert_eq!(shape(1), shape(4096));
}

#[test]
fn each_element_type_gets_one_helper_only_when_reachable_code_fills() {
    let helpers = |source: &str| {
        generated(source)
            .matches("static void cytlus_fill_")
            .count()
    };
    let zero = "fn main() { let a: [i32; 4] = [0; 4]; let b: [bool; 4] = [false; 4]; }";
    assert_eq!(helpers(zero), 0);
    let shared = "fn r() -> [i32; 3] { return [2; 3]; } fn main() { let a: [i32; 4] = [1; 4]; let b = r(); let c: [u8; 2] = [1; 2]; }";
    assert_eq!(helpers(shared), 2);
    let unreachable =
        "fn unused() { let a: [i64; 4] = [1; 4]; } fn main() { let c: [u8; 2] = [1; 2]; }";
    assert_eq!(helpers(unreachable), 1);
    // 宣言した変数を直接埋めるときは、配列の一時変数を作らない。
    let declared = generated("fn main() -> i32 { let a: [i32; 9] = [1; 9]; return a[0]; }");
    assert_eq!(declared.matches("cytlus_array_i32_9 ").count(), 2);
}
