use harness::{Fixtures, PROFILES, compile_both, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("generated_c_warnings");

suites! {
    conversions_stop_once_in_both_profiles: "stops",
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

#[test]
fn conversions_compile_without_warnings_and_keep_their_results() {
    let run = FIXTURES.run_directory("checks");
    for (name, source) in [("conversions", conversions()), ("lengths", lengths())] {
        for (profile, directory) in PROFILES {
            let compilation = run.join("compilation").join(name).join(directory);
            let c = compile_both(&compilation, &[("main.cyt", &source)], profile)
                .unwrap_or_else(|(_, rendered)| panic!("{rendered}"));
            std::fs::create_dir_all(run.join(directory)).unwrap();
            std::fs::write(run.join(directory).join(format!("{name}.c")), c).unwrap();
        }
    }
    let output = run.join("output");
    FIXTURES.python("checks.py", &[&"--generated", &run, &"--output", &output]);
}
