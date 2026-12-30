use super::Parser;
use crate::lexer::Lexer;

fn diagnostics(expression: &str) -> Vec<(String, usize)> {
    let source = format!("fn f() {{ let a: [i32; 2] = {expression}; }}");
    let start = source.find(expression).unwrap();
    let mut parser = Parser::new(Lexer::new(source));
    parser.parse_program();
    parser
        .diagnostics
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.span.start - start))
        .collect()
}

#[test]
fn one_comma_may_follow_the_last_element() {
    for accepted in ["[1, 2]", "[1, 2,]", "[1,]", "[[1, 2,], [3, 4],]"] {
        assert_eq!(diagnostics(accepted), [], "{accepted}");
    }
    for (rejected, message, at) in [
        ("[,]", "expected an expression, found `,`", 1),
        ("[1,,]", "expected an expression, found `,`", 3),
        ("[1,,2]", "expected an expression, found `,`", 3),
    ] {
        assert_eq!(diagnostics(rejected), [(message.into(), at)], "{rejected}");
    }
}

#[test]
fn other_lists_keep_their_own_comma_rules() {
    for rejected in ["f(1,)", "(1, 2,)"] {
        assert_eq!(diagnostics(rejected).len(), 1, "{rejected}");
    }
    for accepted in ["S { a: 1, }", "E::A(1, 2,)"] {
        assert_eq!(diagnostics(accepted), [], "{accepted}");
    }
}
