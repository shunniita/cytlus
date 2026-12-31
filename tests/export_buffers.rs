use harness::{Fixtures, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("export_buffers");

suites! {
    exported_values_reach_a_separate_c_caller: "values",
}
