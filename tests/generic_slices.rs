use harness::{Fixtures, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("generic_slices");

#[test]
fn documented_examples_run_and_show_their_diagnostics() {
    let output = FIXTURES.run_directory("docs").join("execution");
    let compiler = env!("CARGO_BIN_EXE_cytlusc");
    FIXTURES.python("docs.py", &[&"--compiler", &compiler, &"--output", &output]);
}

suites! {
    concrete_slices_are_read_and_written_by_index: "concrete",
    slice_loops_visit_every_element_and_leave_like_array_loops: "foreach",
    one_generic_body_matches_the_body_with_its_element_written_out: "generic",
}
