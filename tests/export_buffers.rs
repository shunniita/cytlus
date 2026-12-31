use harness::{Fixtures, PROFILES, compile_both, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("export_buffers");

suites! {
    exported_values_reach_a_separate_c_caller: "values",
    an_entry_stops_even_if_its_body_never_does: "minimal",
    slices_from_c_behave_like_ordinary_slices: "slices",
    every_element_and_length_type_is_checked: "types",
}

#[test]
fn rejections_are_the_same_with_and_without_a_header() {
    let run = FIXTURES.run_directory("rejected");
    for (label, source, expected) in [
        (
            "length",
            "#[export] fn f(#[length_of(x)] n: i32, x: i32) {}",
            "`#[length_of(x)]` must name a slice parameter of the same declaration",
        ),
        (
            "body",
            "#[export] fn f(xs: &[i32], #[length_of(xs)] n: i64) { n = 1; }",
            "cannot assign to parameter `n`; parameters are immutable",
        ),
        (
            "entry",
            "#[export] fn f(x: &i32) {}",
            "`#[export]` functions cannot receive this parameter type yet",
        ),
    ] {
        for (profile, name) in PROFILES {
            let files = [("main.cyt", source)];
            let (diagnostics, _) =
                compile_both(&run.join(label).join(name), &files, profile).unwrap_err();
            let messages: Vec<_> = diagnostics.iter().map(|d| d.message.as_str()).collect();
            assert_eq!(messages, [expected], "{source}");
        }
    }
}
