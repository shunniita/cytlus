use harness::{Fixtures, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("enum_constructor_inference");

suites! {
    explicit_constructors_fix_the_results_that_omission_must_keep: "explicit",
}
