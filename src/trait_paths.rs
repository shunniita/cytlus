use std::collections::{HashMap, HashSet};

use crate::ast::{
    BlockStatement, DeferBody, Expression, ForEachSource, Identifier, Import, ModuleId, Program,
    Statement, TraitRef,
};
use crate::diagnostic::Span;
use crate::token::{Token, TokenType};
use crate::types::TypeSyntax;

pub(crate) fn rewrite(program: &mut Program) {
    if program.traits.is_empty() {
        return;
    }
    rewrite_paths(program, |_, _, _, _, _| {});
}

pub(crate) fn rewrite_paths(
    program: &mut Program,
    mut select_associated: impl FnMut(&mut Expression, ModuleId, &[Identifier], &[Import], bool),
) {
    let mut traits = HashMap::<_, HashSet<_>>::new();
    for definition in &program.traits {
        traits
            .entry(definition.module)
            .or_default()
            .insert(definition.name.value.as_str());
    }
    let imports = &program.imports;
    let mut select = |expression: &mut Expression, module, parameters: &[Identifier]| {
        let claimed = trait_claims(expression, module, imports, &traits);
        select_associated(expression, module, parameters, imports, claimed);
        if claimed {
            rewrite_trait_constructor(expression);
        }
    };
    for function in &mut program.functions {
        ConstructorWalker(|expression: &mut Expression| {
            select(expression, function.module, &function.type_parameters);
        })
        .block(&mut function.body);
    }
    if let Some(syntax) = &mut program.const_syntax {
        for constant in &mut syntax.constants {
            ConstructorWalker(|expression: &mut Expression| {
                select(expression, constant.module, &[])
            })
            .expression(&mut constant.initializer);
        }
    }
}

pub(crate) struct ConstructorWalker<F>(pub(crate) F);

impl<F: FnMut(&mut Expression)> ConstructorWalker<F> {
    fn block(&mut self, block: &mut BlockStatement) {
        for statement in &mut block.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &mut Statement) {
        match statement {
            Statement::Defer { body, .. } => match body {
                DeferBody::Statement(statement) => self.statement(statement),
                DeferBody::Block(block) => self.block(block),
            },
            Statement::Let { value, .. }
            | Statement::PatternLet { value, .. }
            | Statement::TupleLet { value, .. }
            | Statement::TupleAssign { value, .. }
            | Statement::Expression {
                expression: value, ..
            } => self.expression(value),
            Statement::LetElse {
                value, alternative, ..
            } => {
                self.expression(value);
                self.block(alternative);
            }
            Statement::Return { return_value, .. } => {
                if let Some(value) = return_value {
                    self.expression(value);
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                self.expression(condition);
                self.block(body);
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                if let Some(initializer) = initializer {
                    self.statement(initializer);
                }
                if let Some(condition) = condition {
                    self.expression(condition);
                }
                if let Some(update) = update {
                    self.expression(update);
                }
                self.block(body);
            }
            Statement::ForEach { source, body, .. } => {
                match source.as_mut() {
                    ForEachSource::Range {
                        start, end, step, ..
                    } => {
                        self.expression(start);
                        self.expression(end);
                        if let Some(step) = step {
                            self.expression(step);
                        }
                    }
                    ForEachSource::Array { expression } => self.expression(expression),
                }
                self.block(body);
            }
            Statement::BorrowText {
                source,
                success,
                failure,
                ..
            } => {
                for value in source.expressions_mut() {
                    self.expression(value);
                }
                self.block(success);
                self.block(failure);
            }
            Statement::Match {
                scrutinee, arms, ..
            } => {
                self.expression(scrutinee);
                for arm in arms {
                    if let Some(guard) = &mut arm.guard {
                        self.expression(guard);
                    }
                    self.block(&mut arm.body);
                }
            }
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
    }

    pub(crate) fn expression(&mut self, expression: &mut Expression) {
        match expression {
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.expression(condition);
                self.expression(consequence);
                self.expression(alternative);
            }
            Expression::LetIn { value, body, .. } => {
                self.expression(value);
                self.expression(body);
            }
            Expression::Propagate { operand, .. }
            | Expression::Cast { operand, .. }
            | Expression::ReferenceArgument { place: operand, .. }
            | Expression::MemberAccess {
                object: operand, ..
            } => self.expression(operand),
            Expression::Prefix { right, .. } => {
                let mut operand = right.as_mut();
                while let Expression::Prefix { right, .. } = operand {
                    operand = right;
                }
                self.expression(operand);
            }
            Expression::FunctionLiteral { body, .. } => self.block(body),
            Expression::Constructor { arguments, .. } => {
                self.expressions(arguments);
                (self.0)(expression);
            }
            Expression::Call {
                function,
                arguments,
                ..
            }
            | Expression::MethodCall {
                receiver: function,
                arguments,
                ..
            } => {
                self.expression(function);
                self.expressions(arguments);
            }
            Expression::StructLiteral { fields, .. } => {
                for (_, value) in fields {
                    self.expression(value);
                }
            }
            Expression::TupleLiteral { elements, .. }
            | Expression::ArrayLiteral { elements, .. } => {
                self.expressions(elements);
            }
            Expression::Infix { left, right, .. }
            | Expression::CompoundAssign { left, right, .. }
            | Expression::Assign {
                left, value: right, ..
            }
            | Expression::IndexAccess {
                array: left,
                index: right,
                ..
            } => {
                self.expression(left);
                self.expression(right);
            }
            Expression::If {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.expression(condition);
                self.block(consequence);
                if let Some(alternative) = alternative {
                    self.block(alternative);
                }
            }
            Expression::SliceAccess {
                array, start, end, ..
            } => {
                self.expression(array);
                self.expression(start);
                self.expression(end);
            }
            Expression::Match {
                scrutinee, arms, ..
            } => {
                self.expression(scrutinee);
                for arm in arms {
                    if let Some(guard) = &mut arm.guard {
                        self.expression(guard);
                    }
                    self.expression(&mut arm.body);
                }
            }
            Expression::Identifier(_)
            | Expression::QualifiedName { .. }
            | Expression::TraitFunction { .. }
            | Expression::AssociatedFunction { .. }
            | Expression::IntegerLiteral { .. }
            | Expression::FloatLiteral { .. }
            | Expression::UnitLiteral { .. }
            | Expression::Boolean { .. }
            | Expression::StringLiteral { .. }
            | Expression::CharLiteral { .. } => {}
        }
    }

    fn expressions(&mut self, expressions: &mut [Expression]) {
        for expression in expressions {
            self.expression(expression);
        }
    }
}

fn trait_claims(
    expression: &Expression,
    module: ModuleId,
    imports: &[Import],
    traits: &HashMap<ModuleId, HashSet<&str>>,
) -> bool {
    let Expression::Constructor {
        type_name:
            TypeSyntax::Named {
                module: qualifier,
                name,
                ..
            },
        ..
    } = expression
    else {
        return false;
    };
    let target = match qualifier {
        Some(qualifier) => Import::resolve(imports, module, qualifier),
        None => Some(module),
    };
    target
        .and_then(|target| traits.get(&target))
        .is_some_and(|names| names.contains(name.as_str()))
}

fn rewrite_trait_constructor(expression: &mut Expression) {
    let Expression::Constructor {
        type_name:
            TypeSyntax::Named {
                module,
                name,
                arguments: type_arguments,
                span,
            },
        name_span,
        type_arguments_span,
        variant,
        open,
        arguments,
        close,
    } = expression
    else {
        return;
    };
    let start = span.start;
    let trait_ref = TraitRef {
        module: module.take().map(|value| {
            let span = Span::new(start, start + value.len());
            identifier(value, span)
        }),
        name: identifier(std::mem::take(name), *name_span),
        span: Span::new(start, name_span.end),
    };
    *expression = path_call(
        Expression::TraitFunction {
            trait_ref,
            type_arguments: std::mem::take(type_arguments),
            type_arguments_span: *type_arguments_span,
            name: variant.clone(),
            span: Span::new(start, variant.token.span.end),
        },
        std::mem::take(arguments),
        *open,
        *close,
    );
}

pub(crate) fn path_call(
    function: Expression,
    arguments: Vec<Expression>,
    open: Span,
    close: Span,
) -> Expression {
    Expression::Call {
        token: Token {
            token_type: TokenType::LParen,
            literal: "(".into(),
            span: open,
        },
        function: Box::new(function),
        type_arguments: None,
        arguments,
        close,
    }
}

pub(crate) fn identifier(value: String, span: Span) -> Identifier {
    Identifier {
        token: Token {
            token_type: TokenType::Ident(value.clone()),
            literal: value.clone(),
            span,
        },
        value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::modules::{InMemoryModuleSource, load_with_associated_paths};
    use crate::parser::Parser;

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    fn returned(function: &crate::ast::FunctionDef) -> &Expression {
        let Statement::Return {
            return_value: Some(expression),
            ..
        } = &function.body.statements[0]
        else {
            panic!("expected a return expression");
        };
        expression
    }

    fn check_call(before: &Expression, after: &Expression, path: &str, count: usize) {
        let Expression::Constructor {
            type_name:
                TypeSyntax::Named {
                    arguments: old_types,
                    ..
                },
            type_arguments_span: old_types_span,
            arguments: old_args,
            open,
            close: old_close,
            variant,
            ..
        } = before
        else {
            panic!("expected a constructor before rewrite: {before:?}");
        };
        let Expression::Call {
            token,
            function,
            type_arguments: None,
            arguments,
            close,
        } = after
        else {
            panic!("expected a call after rewrite: {after:?}");
        };
        let Expression::TraitFunction {
            trait_ref,
            type_arguments,
            type_arguments_span,
            name,
            ..
        } = function.as_ref()
        else {
            panic!("expected a trait function: {function:?}");
        };
        assert_eq!(trait_ref.name.value, "Score");
        assert_eq!(
            trait_ref
                .module
                .as_ref()
                .map(|module| module.value.as_str()),
            path.split_once('.').map(|(module, _)| module)
        );
        assert_eq!(name, variant);
        assert_eq!(after.span(), before.span());
        assert_eq!(
            function.span(),
            Span::new(before.span().start, variant.token.span.end)
        );
        assert_eq!(token.span, *open);
        assert_eq!(close, old_close);
        assert_eq!(arguments, old_args);
        assert_eq!(type_arguments, old_types);
        assert_eq!(type_arguments.len(), count);
        assert_eq!(type_arguments_span, old_types_span);
    }

    #[test]
    fn rewrites_local_trait_calls_regardless_of_type_argument_count() {
        for (arguments, count) in [("", 0), ("::<T>", 1), ("::<T, i32>", 2)] {
            let mut program = parse(&format!(
                "trait Score {{}} fn f<T>(a: T) -> i32 {{ return Score{arguments}::score(a); }}"
            ));
            let before = program.clone();
            rewrite(&mut program);
            check_call(
                returned(&before.functions[0]),
                returned(&program.functions[0]),
                "Score",
                count,
            );
        }
    }

    #[test]
    fn rewrites_qualified_trait_calls_with_exact_spans() {
        let root = "import support;\nfn f<T>(a: T) -> i32 { return support.Score::<T>::score(a); }\n\
                    fn g<T>(a: T) -> i32 { return support /*a*/ . /*b*/ Score :: /*c*/ < T >::score(a); }";
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", root);
        sources.add_file("support.cyt", "pub trait Score {}");
        let (loaded, _) = load_with_associated_paths("main.cyt", &sources).unwrap();
        let mut program = loaded.program;
        let before = program.clone();
        rewrite(&mut program);
        for (old, rewritten) in before.functions.iter().zip(&program.functions) {
            let after = returned(rewritten);
            check_call(returned(old), after, "support.Score", 1);
            let Expression::Call { function, .. } = after else {
                unreachable!()
            };
            let Expression::TraitFunction {
                trait_ref,
                type_arguments_span: Some(span),
                ..
            } = function.as_ref()
            else {
                unreachable!()
            };
            assert_eq!(
                &root[trait_ref.name.token.span.start..trait_ref.name.token.span.end],
                "Score"
            );
            let module_span = trait_ref.module.as_ref().unwrap().token.span;
            assert_eq!(&root[module_span.start..module_span.end], "support");
            let expected = if rewritten.name.value == "f" {
                "::<T>"
            } else {
                ":: /*c*/ < T >"
            };
            assert_eq!(&root[span.start..span.end], expected);
        }
    }

    #[test]
    fn rewrites_const_initializers() {
        let mut program = parse("trait Score {} const VALUE: i32 = Score::<i32>::score(1);");
        let before = program.clone();
        rewrite(&mut program);
        check_call(
            &before.const_syntax.unwrap().constants[0].initializer,
            &program.const_syntax.unwrap().constants[0].initializer,
            "Score",
            1,
        );
    }

    #[test]
    fn rewrites_trait_calls_in_method_receiver_and_arguments() {
        let source = "trait Score {} fn f() -> i32 { return Score::<i32>::score(1).run(Score::<bool>::score(true)); }";
        let mut program = parse(source);
        let original = returned(&program.functions[0]).clone();
        let Expression::MethodCall {
            receiver: original_receiver,
            name: original_name,
            arguments,
            ..
        } = &original
        else {
            panic!("expected a method call");
        };
        let span = original.span();
        assert_eq!(
            &source[span.start..span.end],
            "Score::<i32>::score(1).run(Score::<bool>::score(true))"
        );
        let member_span = Expression::member_access_span(original_receiver, original_name);
        assert_eq!(
            &source[member_span.start..member_span.end],
            "Score::<i32>::score(1).run"
        );
        rewrite(&mut program);
        let rewritten = returned(&program.functions[0]);
        let Expression::MethodCall {
            receiver,
            name,
            arguments: rewritten_arguments,
            ..
        } = rewritten
        else {
            panic!("expected a method call after rewrite");
        };
        assert_eq!(rewritten.span(), span);
        assert_eq!(name, original_name);
        check_call(original_receiver, receiver, "Score", 1);
        check_call(&arguments[0], &rewritten_arguments[0], "Score", 1);
    }

    #[test]
    fn preserves_patterns_and_rejects_a_path_without_call_parentheses_in_the_parser() {
        let mut program = parse(
            "trait Score {} fn f<T>(a: T) -> i32 { return match (a) { Score::score(x) => 1, _ => 0 }; }",
        );
        let Expression::Match { arms, .. } = returned(&program.functions[0]) else {
            unreachable!()
        };
        assert!(matches!(
            arms[0].pattern,
            crate::ast::Pattern::Variant { .. }
        ));
        let before = program.clone();
        rewrite(&mut program);
        assert_eq!(program, before);

        let mut parser = Parser::new(Lexer::new(
            "trait Score {} fn f<T>() { Score::<T>::score; }".to_owned(),
        ));
        let mut program = parser.parse_program();
        assert_eq!(parser.diagnostics.len(), 1, "{:?}", parser.diagnostics);
        assert!(
            parser.diagnostics[0]
                .message
                .contains("expected `(` after the variant name")
        );
        let before = program.clone();
        rewrite(&mut program);
        assert_eq!(program, before);
    }

    #[test]
    fn leaves_programs_without_traits_unchanged() {
        let mut program =
            parse("enum Score { score(i32) } fn f() -> Score { return Score::score(1); }");
        let before = program.clone();
        rewrite(&mut program);
        assert_eq!(program, before);
    }
}

#[cfg(test)]
mod borrow_text_walk_tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    #[test]
    fn borrow_text_rewrites_constructors_in_inputs_and_both_deferred_branches() {
        let mut parser = Parser::new(Lexer::new("fn f() { defer if let t = s[A::lo()..B::hi()] { C::yes(); } else e { D::no(); } if let u = strview::from_utf8(E::bytes()) {} else {} }".into()));
        let mut program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let mut names = Vec::new();
        rewrite_paths(&mut program, |expr, _, _, _, _| {
            if let Expression::Constructor { variant, .. } = expr {
                names.push(variant.value.clone());
            }
        });
        assert_eq!(names, ["lo", "hi", "yes", "no", "bytes"]);
    }
}
