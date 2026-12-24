use super::super::tests::generation_failure;
use crate::TargetProfile::{Freestanding, Hosted};

#[test]
fn an_unimplemented_operation_aborts_generation() {
    for profile in [Hosted, Freestanding] {
        let message = generation_failure(
            "import alloc; #[export] fn f() { alloc.finish(alloc.fixed(8)); }",
            profile,
        );
        assert!(message.contains("internal error"), "{message}");
        assert!(message.contains("unsupported"), "{message}");
    }
}
