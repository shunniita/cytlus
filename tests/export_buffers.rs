use harness::{Fixtures, PROFILES, compile_both, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("export_buffers");

suites! {
    exported_values_reach_a_separate_c_caller: "values",
    an_entry_stops_even_if_its_body_never_does: "minimal",
    references_from_c_update_the_callers_variables: "references",
    handle_tags_work_with_a_library_typedef: "handles",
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
