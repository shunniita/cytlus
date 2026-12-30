use cytlus::TargetProfile;
use harness::{Fixtures, PROFILES, compile_both, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("array_repeat");

fn c_of(label: &str, source: &str, profile: TargetProfile) -> String {
    compile_both(
        &FIXTURES.run_directory(label),
        &[("main.cyt", source)],
        profile,
    )
    .unwrap_or_else(|(_, rendered)| panic!("{source}\n{rendered}"))
}

#[test]
fn a_trailing_comma_does_not_change_the_generated_c() {
    let source = |comma: &str| {
        format!(
            "fn row() -> [[u8; 2]; 2] {{ return [[1, 2{comma}], [3, 4{comma}]{comma}]; }}\n\
             fn main() -> i32 {{ let mut a: [i32; 1] = [5{comma}]; a = [6{comma}]; let g = row(); return a[0] + g[1][1] as i32 - 10; }}\n"
        )
    };
    for (profile, name) in PROFILES {
        // 診断や行番号は出力に入らないので、カンマの分だけ列がずれても C は変わらない。
        assert_eq!(
            c_of(&format!("comma-{name}"), &source(","), profile),
            c_of(&format!("plain-{name}"), &source(""), profile),
        );
    }
}

#[test]
fn documented_examples_run_and_show_their_diagnostics() {
    let output = FIXTURES.run_directory("docs").join("execution");
    let compiler = env!("CARGO_BIN_EXE_cytlusc");
    FIXTURES.python("docs.py", &[&"--compiler", &compiler, &"--output", &output]);
}

suites! {
    listed_literals_fix_the_order_that_repeats_must_match: "listed",
    zero_repeats_clear_every_element_at_every_position: "zero",
    a_declared_array_is_filled_with_one_evaluated_value: "declared",
    every_other_position_uses_one_filled_temporary: "temporary",
}
