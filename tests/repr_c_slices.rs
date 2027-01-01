use harness::{Fixtures, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("repr_c_slices");

suites! {
    struct_arrays_cross_the_c_boundary_in_both_directions: "state",
}
