use cytlus::diagnostic::Span;
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::{CompileInput, compile};

fn emit(source: &str) -> String {
    compile(CompileInput {
        source_name: "for.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}: {:?}", failure.diagnostics))
}

fn rejects(source: &str, message: &str, marker: &str, fragment: &str) {
    let failure = compile(CompileInput {
        source_name: "for.cyt",
        source,
    })
    .expect_err("invalid for must not generate C");
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    let diagnostic = &failure.diagnostics[0];
    assert!(diagnostic.message.contains(message), "{diagnostic:?}");
    let start = source.find(marker).unwrap() + marker.rfind(fragment).unwrap();
    assert_eq!(diagnostic.span, Span::new(start, start + fragment.len()));
}

#[test]
fn all_eight_header_omission_combinations_are_accepted() {
    for init in ["", "let mut i = 0"] {
        for condition in ["", "false"] {
            for update in ["", "tick()"] {
                emit(&format!(
                    "fn tick() {{}} fn main() -> i32 {{ for ({init}; {condition}; {update}) {{}} return 0; }}"
                ));
            }
        }
    }
}

#[test]
fn expression_initializer_and_adjacent_loops_keep_following_statements() {
    let c = emit(
        "fn main() -> i32 { let mut i = 0; for (i = 1; i < 3; i = i + 1) {} for (;; ) { return 4; } while false {} return i; }",
    );
    assert!(c.contains("i = 1;"), "{c}");
    assert!(c.contains("return i;"), "{c}");
    assert_eq!(c.matches("while (").count(), 3);
}

#[test]
fn header_binding_is_local_and_body_binding_does_not_reach_update() {
    rejects(
        "fn main() -> i32 { for (let i = 0; false; ) {} return i; }",
        "undefined variable `i`",
        "return i",
        "i",
    );
    rejects(
        "fn main() -> i32 { for (; false; local) { let local = 1; } return 0; }",
        "undefined variable `local`",
        "false; local",
        "local",
    );
}

#[test]
fn initializer_uses_existing_self_reference_and_mutability_rules() {
    rejects(
        "fn main() -> i32 { let i = 9; for (let i = i; false; ) {} return 0; }",
        "before it is initialized",
        "let i = i",
        "i",
    );
    rejects(
        "fn main() -> i32 { for (let i = 0; i < 2; i = 1) {} return 0; }",
        "cannot assign to immutable variable `i`",
        "i = 1",
        "i",
    );
}

#[test]
fn condition_is_bool_and_loop_return_is_not_a_total_return() {
    rejects(
        "fn main() -> i32 { for (; 17; ) {} return 0; }",
        "expected `bool`, found `i32`",
        "17",
        "17",
    );
    rejects(
        "fn main() -> i32 { for (;;) { return 0; } }",
        "does not return a value on every path",
        "main",
        "main",
    );
}

#[test]
fn if_in_either_expression_header_is_supported() {
    for header in [
        "if true { 1 } else { 2 }; false;",
        "; false; if true { 1 } else { 2 }",
    ] {
        let source = format!("fn main() -> i32 {{ for ({header}) {{}} return 0; }}");
        compile(CompileInput {
            source_name: "for-value-if.cyt",
            source: &source,
        })
        .expect("value-if headers generate C");
    }
}

#[test]
fn malformed_headers_reject_and_recover_at_the_next_function() {
    for (invalid, marker, offset, length) in [
        ("for ; ; {}", ";", 0, 1),
        ("for (let mut i = 0 i < 2; i = i + 1) {}", "0 i", 2, 1),
        ("for (; true ) {}", "true )", 5, 1),
        ("for (;; 1 {}", "1 {", 2, 1),
        ("for (;;) return 1;", "return", 0, 6),
        ("for (;;) {", "fn bad() {", 9, 1),
        ("for (return 0; true; ) {}", "return", 0, 6),
        ("for (;; let i = 0) {}", "let", 0, 3),
        ("for (;; i++) {}", "++", 1, 1),
    ] {
        let source = format!("fn bad() {{ {invalid} }} fn kept() -> i32 {{ return 7; }}");
        let start = source.find(marker).unwrap() + offset;
        let failure = compile(CompileInput {
            source_name: "for.cyt",
            source: &source,
        })
        .expect_err("a malformed for must not generate C");
        assert_eq!(failure.diagnostics.len(), 1, "{invalid}: {failure:?}");
        assert_eq!(
            failure.diagnostics[0].span,
            Span::new(start, start + length),
            "{invalid}"
        );
        let mut parser = Parser::new(Lexer::new(source));
        let program = parser.parse_program();
        assert!(!parser.diagnostics.is_empty(), "{invalid}");
        assert!(program.functions.iter().any(|f| f.name.value == "kept"));
    }
}

#[test]
fn for_is_reserved_but_longer_identifiers_are_unchanged() {
    assert!(
        compile(CompileInput {
            source_name: "reserved.cyt",
            source: "fn for() {}",
        })
        .is_err()
    );
    emit("fn format() -> i32 { let forest = 1; return forest; }");
}

#[test]
fn nonliteral_conditions_have_the_existing_nontermination_protection() {
    let c = emit("#[export] fn run(flag: bool) -> i32 { for (; flag; ) {} return 1; }");
    assert!(c.contains("while (1) {"), "{c}");
    assert!(c.contains("if (!(flag)) {"), "{c}");
    assert!(c.contains("break;"), "{c}");
}

#[test]
fn all_sections_receive_evaluation_storage_and_safe_names() {
    let c = emit(
        "fn left() -> i32 { return 1; } fn right() -> i32 { return 2; }
         #[export] fn run() -> i32 { let mut cytlus_temp0 = 0;
           for (let mut __counter = wrapping_add(left(), right());
                left() < right(); __counter = wrapping_add(left(), right())) {
             let __counter = 9; cytlus_temp0 = __counter;
           } return cytlus_temp0; }",
    );
    assert_eq!(c.matches("wrapping_add_i32(").count(), 3, "{c}");
    assert!(!c.contains("i32 __counter ="), "{c}");
    let sections: Vec<_> = c.lines().filter(|line| line.contains("left()")).collect();
    assert_eq!(sections.len(), 3, "{c}");
    for section in sections {
        let prefix = section.split(" = left(),").next().unwrap();
        assert_ne!(prefix, section, "missing capture: {section}");
        let name = prefix
            .rsplit(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .next()
            .unwrap();
        assert_ne!(
            name, "cytlus_temp0",
            "capture collides with user: {section}"
        );
        assert!(c.contains(&format!("i32 {name};")), "{c}");
        assert!(
            section.matches(name).count() >= 2,
            "capture unused: {section}"
        );
    }
}
