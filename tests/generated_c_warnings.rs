use cytlus::compile_program;
use cytlus::modules::InMemoryModuleSource;
use harness::{Fixtures, PROFILES, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("generated_c_warnings");

suites! {
    conversions_stop_once_in_both_profiles: "stops",
    array_elements_are_evaluated_in_order_and_once: "order",
}

const INTEGERS: [&str; 20] = [
    "i8",
    "i16",
    "i32",
    "i64",
    "u8",
    "u16",
    "u32",
    "u64",
    "c_char",
    "c_schar",
    "c_uchar",
    "c_short",
    "c_ushort",
    "c_int",
    "c_uint",
    "c_long",
    "c_ulong",
    "c_longlong",
    "c_ulonglong",
    "size_t",
];

fn conversions() -> String {
    let pairs = INTEGERS
        .iter()
        .flat_map(|source| INTEGERS.iter().map(move |target| (source, target)));
    pairs
        .filter(|(source, target)| source != target)
        .map(|(source, target)| {
            format!("#[export] fn x_{source}_to_{target}(v: {source}) -> {target} {{ return v as {target}; }}\n")
        })
        .collect()
}

/// 長さを、C から受け取り、本体で読み、外部 C 関数へ渡します。
fn lengths() -> String {
    INTEGERS
        .iter()
        .map(|ty| {
            format!(
                "extern \"C\" fn lend_{ty}(x: &[u8], #[length_of(x)] n: {ty});\n\
                 #[export] fn receive_{ty}(x: &[u8], #[length_of(x)] n: {ty}) -> {ty} {{ lend_{ty}(&x); return n; }}\n"
            )
        })
        .collect()
}

const PRELUDE: &str = r#"import std;
extern "C" fn observe(value: i32) -> i32;
struct Held { xs: [i32; 2], n: i32 }
struct Scale { k: i32 }
impl Scale { fn apply(self: &Scale, a: [i32; 2]) -> i32 { return a[0] * self.k; } }
fn f(n: i32) -> std.Option<i32> { if n < 0 { return std.Option::None(); } return std.Option::Some(n); }
fn g(n: i32) -> i32 { return observe(n); }
fn opt(v: std.Option<i32>) -> i32 { return match (v) { std.Option::Some(x) => x, std.Option::None() => -1 }; }
fn take(a: [i32; 2]) -> i32 { return a[0] + a[1]; }
fn three(a: [i32; 3]) -> i32 { return a[0] + a[2]; }
fn takes(k: i32, a: [i32; 2], m: i32) -> i32 { return a[0] + k + m; }
fn nested(a: [[i32; 2]; 2]) -> i32 { return a[0][1] + a[1][0]; }
fn same<T: Copy>(v: T) -> T { return v; }
fn wrap<T: Copy>(v: T) -> std.Option<T> { return std.Option::Some(v); }
fn first<T: Copy>(a: [T; 2]) -> T { return a[0]; }
fn generic<T: Copy>(x: T, y: T) -> std.Option<T> { return std.Option::Some(first::<T>([wrap(x)?, y])); }
fn call(h: fn(i32) -> std.Option<i32>) -> std.Option<i32> { return h(1); }
fn given(n: i32) -> std.Option<[i32; 2]> { return std.Option::Some([f(n)?, 2]); }
fn plain(n: i32) -> [i32; 2] { return [n, if n > 0 { 1 } else { 3 }]; }
"#;

/// 配列リテラルを書く位置です。`@` にリテラルが入り、`r` が結果になります。
const POSITIONS: [&str; 24] = [
    "let r = take(@);",
    "let r = takes(g(1), @, f(3)?);",
    "let r = takes(f(1)?, @, 3);",
    "let m = Scale { k: 2 }; let r = m.apply(@);",
    "let r = same::<[i32; 2]>(@)[0];",
    "let r = nested([@, [1, 2]]);",
    "let r = nested([[g(1), 2], @]);",
    "let mut r = 0; if take(@) > f(0)? { r = 1; }",
    "let mut r = 0; while take(@) > 100 { r = 1; }",
    "let r = take(@) + take([1, 2]) * take(@);",
    "let r = take(match (f(1)?) { 1 => @, _ => [1, 2] });",
    "let r = take(if f(1)? > 0 { @ } else { [3, 4] });",
    "let r = match (take(@)) { 1 => take(@), _ => 2 };",
    "take(@); let r = 1;",
    "let a: [i32; 2] = @; let r = a[0];",
    "let mut a: [i32; 2] = [0, 0]; a = @; let r = a[0];",
    "let mut m: [[i32; 2]; 2] = [[0, 0], [1, 1]]; m[f(1)?] = @; let r = m[1][0];",
    "let h = Held { xs: @, n: f(1)? }; let r = h.xs[0] + h.n;",
    "let t = (take(@), f(1)?); let r = t.0;",
    "let mut r = 1; r += take(@);",
    "defer g(5); let r = take(@);",
    "let a = take(@); let b = three([a, 2, 3]); let r = take([b, 2]);",
    "let r = call(fn(x: i32) -> std.Option<i32> { return std.Option::Some(take(@) + x); })?;",
    "let r = take([take(@), f(2)?]);",
];

const LITERALS: [&str; 14] = [
    "[1, 2]",
    "[g(1), 2]",
    "[g(1), g(2)]",
    "[f(1)?, 2]",
    "[1, f(2)?]",
    "[f(1)?, g(2)]",
    "[g(1), f(2)?]",
    "[f(1)?, f(2)?]",
    "[f(f(1)?)?, 2]",
    "[if g(1) > 0 { 1 } else { 3 }, 2]",
    "[if f(1)? > 0 { 1 } else { 3 }, 2]",
    "[g(1); 2]",
    "[f(1)?; 2]",
    "[f(f(1)?)?; 2]",
];

/// 位置と要素のすべての組み合わせを、1つずつ関数にします。
fn array_literals() -> String {
    let mut source = PRELUDE.to_owned();
    let mut export = |body: &str| {
        let index = source.matches("#[export]").count();
        source += &format!(
            "fn literal_{index}() -> std.Option<i32> {{ {body} return std.Option::Some(r); }}\n\
             #[export] fn run_{index}() -> i32 {{ return opt(literal_{index}()); }}\n"
        );
    };
    for position in POSITIONS {
        for literal in LITERALS {
            export(&position.replace('@', literal));
        }
    }
    export("let r = generic(1u8, 2u8)? as i32 + generic(3i64, 4i64)? as i32;");
    export("let r = given(1)?[0] + plain(2)[1];");
    source
}

/// 利用者が書いた使わない変数の警告は残り、コンパイラの一時変数の警告だけがなくなります。
const USER_VARIABLE: &str = r#"import std;
fn f(n: i32) -> std.Option<i32> { return std.Option::Some(n); }
fn take(a: [i32; 2]) -> i32 { return a[0] + a[1]; }
fn both() -> std.Option<i32> { let cytlus_temp5 = 1; return std.Option::Some(take([f(1)?, 2])); }
#[export] fn run() -> i32 { return match (both()) { std.Option::Some(x) => x, std.Option::None() => -1 }; }
"#;

#[test]
fn generated_c_has_no_warnings_and_conversions_keep_their_results() {
    let run = FIXTURES.run_directory("checks");
    let programs = [
        ("conversions", conversions()),
        ("lengths", lengths()),
        ("arrays", array_literals()),
        ("user", USER_VARIABLE.to_owned()),
    ];
    for (_, directory) in PROFILES {
        std::fs::create_dir(run.join(directory)).unwrap();
    }
    std::thread::scope(|scope| {
        for (name, source) in &programs {
            for (profile, directory) in PROFILES {
                let path = run.join(directory).join(format!("{name}.c"));
                scope.spawn(move || {
                    let mut sources = InMemoryModuleSource::new();
                    sources.add_file("main.cyt", source.as_str());
                    let c = compile_program("main.cyt", &sources, profile)
                        .unwrap_or_else(|failure| panic!("{name}: {:?}", failure.diagnostics));
                    std::fs::write(path, c).unwrap();
                });
            }
        }
    });
    let output = run.join("output");
    FIXTURES.python("checks.py", &[&"--generated", &run, &"--output", &output]);
}
