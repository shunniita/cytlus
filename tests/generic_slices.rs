use harness::{Fixtures, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("generic_slices");

suites! {
    concrete_slices_are_read_and_written_by_index: "concrete",
}
