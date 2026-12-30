use harness::{Fixtures, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("generic_slices");

suites! {
    concrete_slices_are_read_and_written_by_index: "concrete",
    slice_loops_visit_every_element_and_leave_like_array_loops: "foreach",
    one_generic_body_matches_the_body_with_its_element_written_out: "generic",
}
