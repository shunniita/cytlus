use super::super::tests::generation_failure;
use crate::TargetProfile::Hosted;

#[test]
fn an_unimplemented_operation_aborts_generation() {
    let message = generation_failure(
        "import std; import alloc;
        #[export] fn f() {
            let mut h = alloc.heap();
            match (h.alloc(1)) { std.Result::Ok(b) => { h.free(b); }, std.Result::Err(_) => {} }
        }",
        Hosted,
    );
    assert!(message.contains("internal error"), "{message}");
    assert!(message.contains("unsupported"), "{message}");
}
