use harness::{Fixtures, suites};

#[path = "owned_array/harness.rs"]
mod harness;

const FIXTURES: Fixtures = Fixtures("array_repeat");

suites! {
    listed_literals_fix_the_order_that_repeats_must_match: "listed",
}
