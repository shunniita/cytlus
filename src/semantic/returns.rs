//! すべての実行経路が値を返すかを判定します。
//!
//! 型付けとは独立した構文だけの走査なので、専用のモジュールに置いています。

use crate::ast::{BlockStatement, Expression, Statement};

#[derive(Copy, Clone, PartialEq, Eq)]
enum Exits {
    Return,
    ReturnBreakContinue,
}

/// ブロックのすべての実行経路が値を返すかを返します。
///
/// 判定は保守的な構文規則だけで行います。ブロックが値を返すのは `return` 文を含むか、
/// 両分岐が値を返す `if` 文、またはすべての腕が値を返す空でない `match` 文を含むときです。
///
/// `while` と `for` は経路に数えません。条件が定数 `true` でも数えないのは、条件の値を評価して
/// 経路の有無を決めると、判定が定数畳み込みの範囲に依存するからです。同じソースが
/// コンパイラの版によって受理されたり拒否されたりします。
pub(crate) fn block_always_returns(block: &BlockStatement) -> bool {
    block_leaves(block, Exits::Return)
}

/// ブロックのすべての実行経路が抜ける（`return`、`break`、または `continue`）かを返します。
pub(crate) fn block_always_leaves(block: &BlockStatement) -> bool {
    block_leaves(block, Exits::ReturnBreakContinue)
}

fn block_leaves(block: &BlockStatement, mode: Exits) -> bool {
    block
        .statements
        .iter()
        .any(|stmt| statement_leaves(stmt, mode))
}

fn statement_leaves(statement: &Statement, mode: Exits) -> bool {
    match statement {
        Statement::Return { .. } => true,
        Statement::Break { .. } | Statement::Continue { .. } => mode == Exits::ReturnBreakContinue,
        Statement::Expression {
            expression:
                Expression::If {
                    consequence,
                    alternative: Some(alternative),
                    ..
                },
            ..
        } => block_leaves(consequence, mode) && block_leaves(alternative, mode),
        Statement::BorrowText {
            success, failure, ..
        } => block_leaves(success, mode) && block_leaves(failure, mode),
        Statement::Match { arms, .. } => {
            !arms.is_empty() && arms.iter().all(|arm| block_leaves(&arm.body, mode))
        }
        Statement::Let { .. }
        | Statement::PatternLet { .. }
        | Statement::LetElse { .. }
        | Statement::TupleLet { .. }
        | Statement::TupleAssign { .. }
        | Statement::Defer { .. }
        | Statement::While { .. }
        | Statement::For { .. }
        | Statement::ForEach { .. }
        | Statement::Expression { .. } => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Program;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn body_of(source: &str) -> BlockStatement {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program: Program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program.functions[0].body.clone()
    }

    fn returns(source: &str) -> bool {
        block_always_returns(&body_of(source))
    }

    fn leaves(source: &str) -> bool {
        block_always_leaves(&body_of(source))
    }

    #[test]
    fn borrow_text_requires_both_branches_to_leave() {
        assert!(returns(
            "fn f() { if let t = s[0..1] { return 1; } else e { return 2; } }"
        ));
        assert!(!returns(
            "fn f() { if let t = s[0..1] { return 1; } else {} }"
        ));
        assert!(!returns(
            "fn f() { if let t = s[0..1] {} else e { return 2; } }"
        ));
        assert!(leaves(
            "fn f() { if let t = strview::from_utf8(&buf) { break; } else { continue; } }"
        ));
        assert!(!returns(
            "fn f() { defer if let t = s[0..1] { return 1; } else { return 2; } }"
        ));
    }

    #[test]
    fn a_body_with_break_or_continue_leaves() {
        assert!(leaves("fn f() { break; }"));
        assert!(leaves("fn f() { continue; }"));
        assert!(leaves("fn f() { return 0; }"));
    }

    #[test]
    fn a_body_without_leaving_statement_does_not_leave() {
        assert!(!leaves("fn f() { }"));
        assert!(!leaves("fn f() { let x: i32 = 1; }"));
    }

    #[test]
    fn an_if_leaves_when_both_branches_leave() {
        assert!(leaves("fn f() { if true { break; } else { return 0; } }"));
        assert!(leaves("fn f() { if true { continue; } else { break; } }"));
        assert!(!leaves("fn f() { if true { break; } }"));
        assert!(!leaves(
            "fn f() { if true { break; } else { let x: i32 = 1; } }"
        ));
    }

    #[test]
    fn nested_loops_do_not_count_as_leaving_outer_block() {
        assert!(!leaves("fn f() { while true { break; } }"));
        assert!(!leaves("fn f() { while true { continue; } }"));
        assert!(!leaves(
            "fn f() { for (let mut i: i32 = 0; i < 10; i += 1) { break; } }"
        ));
    }

    #[test]
    fn let_else_statement_does_not_make_block_leave() {
        assert!(!leaves(
            "enum Option<T> { Some(T), None } fn f(o: Option<i32>) { let Option::Some(x) = o else { return 0; }; }"
        ));
    }

    #[test]
    fn a_body_with_a_return_returns() {
        assert!(returns("fn f() -> i32 { return 1; }"));
        assert!(returns("fn f() -> i32 { let x: i32 = 1; return x; }"));
    }

    #[test]
    fn a_body_without_a_return_does_not() {
        assert!(!returns("fn f() -> i32 { }"));
        assert!(!returns("fn f() -> i32 { let x: i32 = 1; }"));
    }

    #[test]
    fn an_if_returns_only_when_both_branches_do() {
        assert!(returns(
            "fn f() -> i32 { if true { return 1; } else { return 2; } }"
        ));
        assert!(!returns("fn f() -> i32 { if true { return 1; } }"));
        assert!(!returns(
            "fn f() -> i32 { if true { return 1; } else { let x: i32 = 2; } }"
        ));
    }

    #[test]
    fn an_else_if_chain_returns_when_every_branch_does() {
        // `else if` は入れ子の if 式として持つので、末尾の else まで揃って初めて返す
        assert!(returns(concat!(
            "fn f() -> i32 { if true { return 1; }",
            " else if false { return 2; } else { return 3; } }"
        )));
        assert!(!returns(concat!(
            "fn f() -> i32 { if true { return 1; }",
            " else if false { return 2; } }"
        )));
    }

    #[test]
    fn a_while_is_never_counted_as_a_returning_path() {
        // 条件が定数でも数えない。数えると判定が定数畳み込みの範囲に依存する
        assert!(!returns("fn f() -> i32 { while true { return 1; } }"));
    }

    #[test]
    fn a_return_after_a_branch_that_does_not_return_still_counts() {
        assert!(returns("fn f() -> i32 { if true { return 1; } return 2; }"));
    }
}

#[cfg(test)]
mod match_tests {
    use super::block_always_returns;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn returns(source: &str) -> bool {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}: {:?}",
            parser.diagnostics
        );
        block_always_returns(&program.functions[0].body)
    }

    #[test]
    fn match_statement_returns_only_when_every_arm_returns() {
        assert!(returns(
            "enum E { A, B } fn f(e: E) -> i32 { match (e) { E::A() => { return 1; }, E::B() => { return 2; }, } }"
        ));
        assert!(!returns(
            "enum E { A, B } fn f(e: E) -> i32 { match (e) { E::A() => { return 1; }, E::B() => { let x: i32 = 2; }, } }"
        ));
        assert!(!returns(
            "enum E { A, B } fn f(e: E) -> i32 { match (e) { E::A() => { return 1; }, _ => { while (true) { return 2; } }, } }"
        ));
        assert!(returns(
            "enum E { A, B } fn f(e: E, other: E) -> i32 { match (e) { E::A() => { match (other) { E::A() => { return 1; }, E::B() => { return 2; }, } }, _ => { return 3; }, } }"
        ));
    }
}
