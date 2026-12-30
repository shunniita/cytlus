use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::ast::{
    BlockStatement, ConstSyntax, DeferBody, Expression, ForEachBinding, ModuleId, Pattern, Program,
    Statement, TraitRef,
};
use crate::checked_operations::CheckedOperation;
use crate::diagnostic::Span;
use crate::parser::IMPLICIT_STD_MODULE;
use crate::types::TypeSyntax;

pub(crate) fn program_needs_bundled_std(program: &Program) -> bool {
    program.const_syntax.as_ref().is_some_and(|syntax| {
        syntax
            .array_length_expressions
            .values()
            .any(|expr| Search::Std.expression(expr))
    }) || program_mentions(program, |_| Some(Search::Std))
}

pub(crate) fn program_needs_substr_error(program: &Program) -> bool {
    program_mentions(program, |_| {
        Some(Search::SubstrError {
            constants: program.const_syntax.as_ref(),
        })
    })
}

pub(crate) fn program_needs_io_input(
    program: &Program,
    aliases: &HashMap<ModuleId, HashSet<&str>>,
    targets: &[&str],
) -> bool {
    program_mentions(program, |module| {
        aliases.get(&module).map(|names| Search::IoInput {
            targets,
            names,
            constants: program.const_syntax.as_ref(),
        })
    })
}

pub(crate) fn program_needs_sprintf_error(
    program: &Program,
    aliases: &HashMap<ModuleId, HashSet<&str>>,
) -> bool {
    program_mentions(program, |module| {
        aliases.get(&module).map(|names| Search::SprintfError {
            names,
            constants: program.const_syntax.as_ref(),
        })
    })
}

/// `members` のどれかを `alias.member` の形で参照しているすべての位置を返します。
pub(crate) fn member_references(
    program: &Program,
    aliases: &HashMap<ModuleId, HashSet<&str>>,
    members: &[&str],
) -> Vec<(Span, String)> {
    let found = RefCell::new(Vec::new());
    program_mentions(program, |module| {
        aliases.get(&module).map(|names| Search::Members {
            members,
            names,
            found: &found,
            constants: program.const_syntax.as_ref(),
        })
    });
    let mut found = found.into_inner();
    // `impl ... for alloc.Heap` の `Self` は型構文では `alloc.Heap` に展開済みで、書かれた参照ではない。
    found.retain(|(span, _)| {
        !program
            .impls
            .iter()
            .any(|definition| definition.self_type_uses.contains(span))
    });
    found.sort_by_key(|(span, _)| (span.start, span.end));
    found.dedup();
    found
}

fn program_mentions<'a>(
    program: &Program,
    search: impl Fn(ModuleId) -> Option<Search<'a>>,
) -> bool {
    program.const_syntax.as_ref().is_some_and(|syntax| {
        syntax.constants.iter().any(|constant| {
            search(constant.module).is_some_and(|s| {
                s.ty(&constant.declared_type) || s.expression(&constant.initializer)
            })
        })
    }) || program
        .functions
        .iter()
        .any(|f| search(f.module).is_some_and(|s| s.function(f)))
        || program.extern_functions.iter().any(|decl| {
            search(decl.module)
                .is_some_and(|s| s.signature(&decl.params, decl.return_type.as_ref()))
        })
        || program.structs.iter().any(|def| {
            search(def.module)
                .is_some_and(|s| def.fields.iter().any(|field| s.ty(&field.field_type)))
        })
        || program.enums.iter().any(|def| {
            search(def.module).is_some_and(|s| {
                def.variants
                    .iter()
                    .any(|variant| variant.payload.iter().any(|ty| s.ty(ty)))
            })
        })
        || program.traits.iter().any(|def| {
            search(def.module).is_some_and(|s| {
                def.signatures
                    .iter()
                    .any(|sig| s.signature(&sig.params, sig.return_type.as_ref()))
            })
        })
        || program.impls.iter().any(|def| {
            search(def.module).is_some_and(|s| {
                def.trait_ref.as_ref().is_some_and(|t| s.trait_ref(t)) || s.ty(&def.self_type)
            })
        })
}

enum Search<'a> {
    Std,
    SubstrError {
        constants: Option<&'a ConstSyntax>,
    },
    SprintfError {
        names: &'a HashSet<&'a str>,
        constants: Option<&'a ConstSyntax>,
    },
    IoInput {
        targets: &'a [&'a str],
        names: &'a HashSet<&'a str>,
        constants: Option<&'a ConstSyntax>,
    },
    /// 全位置を集めるため、一致しても false を返して走査を打ち切らない。
    Members {
        members: &'a [&'a str],
        names: &'a HashSet<&'a str>,
        found: &'a RefCell<Vec<(Span, String)>>,
        constants: Option<&'a ConstSyntax>,
    },
}

impl Search<'_> {
    fn qualified(&self, module: &str, name: &str, span: Span) -> bool {
        match self {
            Self::Members {
                members,
                names,
                found,
                ..
            } => {
                if members.contains(&name) && names.contains(module) {
                    found.borrow_mut().push((span, format!("{module}.{name}")));
                }
                false
            }
            Self::Std => module == IMPLICIT_STD_MODULE,
            Self::SubstrError { .. } => module == IMPLICIT_STD_MODULE && name == "SubstrError",
            Self::SprintfError { names, .. } => name == "SprintfError" && names.contains(module),
            Self::IoInput { names, targets, .. } => {
                targets.contains(&name) && names.contains(module)
            }
        }
    }

    fn matches_call(&self, function: &Expression) -> bool {
        match self {
            Self::Std => {
                matches!(function, Expression::Identifier(id) if CheckedOperation::named(&id.value).is_some())
            }
            Self::SprintfError { names, .. } => {
                matches!(function, Expression::QualifiedName { module, name } if name.value == "sprintf" && names.contains(module.value.as_str()))
            }
            // Calls name the function with a QualifiedName, which `qualified` already covers.
            Self::IoInput { .. } | Self::SubstrError { .. } | Self::Members { .. } => false,
        }
    }

    fn array_length(&self, span: Span) -> bool {
        // Merged array lengths have no module ID. Resolve them in the declaring type's scope.
        matches!(self, Self::SubstrError { constants: Some(syntax) } | Self::SprintfError { constants: Some(syntax), .. } | Self::IoInput { constants: Some(syntax), .. } | Self::Members { constants: Some(syntax), .. }
            if syntax.array_length_expression(span).is_some_and(|expr| self.expression(expr)))
    }

    fn signature(&self, params: &[crate::ast::Parameter], result: Option<&TypeSyntax>) -> bool {
        params.iter().any(|param| self.param(param)) || result.is_some_and(|ty| self.ty(ty))
    }

    fn ty(&self, ty: &TypeSyntax) -> bool {
        match ty {
            TypeSyntax::Named {
                module,
                name,
                arguments,
                span,
            } => {
                module
                    .as_deref()
                    .is_some_and(|module| self.qualified(module, name, *span))
                    || arguments.iter().any(|item| self.ty(item))
            }
            TypeSyntax::Array {
                element, length, ..
            } => self.ty(element) || self.array_length(length.span()),
            TypeSyntax::Slice { element, .. }
            | TypeSyntax::Reference {
                referent: element, ..
            } => self.ty(element),
            TypeSyntax::Tuple { elements, .. } => elements.iter().any(|item| self.ty(item)),
            TypeSyntax::Function {
                parameters,
                return_type,
                ..
            } => parameters.iter().any(|item| self.ty(item)) || self.ty(return_type),
        }
    }

    fn trait_ref(&self, trait_ref: &TraitRef) -> bool {
        trait_ref.module.as_ref().is_some_and(|module| {
            self.qualified(&module.value, &trait_ref.name.value, trait_ref.span)
        })
    }

    fn pattern(&self, pattern: &Pattern) -> bool {
        match pattern {
            Pattern::Wildcard(_)
            | Pattern::Binding(_)
            | Pattern::Integer { .. }
            | Pattern::IntegerRange { .. }
            | Pattern::Char { .. }
            | Pattern::CharRange { .. }
            | Pattern::Float { .. }
            | Pattern::Bool { .. }
            | Pattern::String { .. } => false,
            Pattern::Variant {
                type_name, payload, ..
            } => self.ty(type_name) || payload.iter().any(|item| self.pattern(item)),
            Pattern::Struct {
                type_name, fields, ..
            } => self.ty(type_name) || fields.iter().any(|(_, field)| self.pattern(field)),
            Pattern::Tuple { elements, .. } | Pattern::Array { elements, .. } => {
                elements.iter().any(|item| self.pattern(item))
            }
            Pattern::Or(alternatives) => alternatives.iter().any(|item| self.pattern(item)),
        }
    }

    fn param(&self, parameter: &crate::ast::Parameter) -> bool {
        self.pattern(&parameter.pattern) || self.ty(&parameter.param_type)
    }

    fn block(&self, block: &BlockStatement) -> bool {
        block.statements.iter().any(|item| self.statement(item))
    }

    fn statement(&self, statement: &Statement) -> bool {
        match statement {
            Statement::Break { .. } | Statement::Continue { .. } => false,
            Statement::Defer { body, .. } => match body {
                DeferBody::Statement(statement) => self.statement(statement),
                DeferBody::Block(block) => self.block(block),
            },
            Statement::Let {
                value, value_type, ..
            } => value_type.as_ref().is_some_and(|item| self.ty(item)) || self.expression(value),
            Statement::PatternLet {
                pattern,
                value_type,
                value,
                ..
            } => {
                self.pattern(pattern)
                    || value_type.as_ref().is_some_and(|item| self.ty(item))
                    || self.expression(value)
            }
            Statement::LetElse {
                pattern,
                value_type,
                value,
                alternative,
                ..
            } => {
                self.pattern(pattern)
                    || value_type.as_ref().is_some_and(|item| self.ty(item))
                    || self.expression(value)
                    || self.block(alternative)
            }
            Statement::TupleLet { value, .. } | Statement::TupleAssign { value, .. } => {
                self.expression(value)
            }
            Statement::Return { return_value, .. } => return_value
                .as_ref()
                .is_some_and(|item| self.expression(item)),
            Statement::While {
                condition, body, ..
            } => self.expression(condition) || self.block(body),
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                initializer
                    .as_deref()
                    .is_some_and(|item| self.statement(item))
                    || condition.as_ref().is_some_and(|item| self.expression(item))
                    || update.as_deref().is_some_and(|item| self.expression(item))
                    || self.block(body)
            }
            Statement::ForEach {
                binding,
                source,
                body,
                ..
            } => {
                matches!(binding, ForEachBinding::Pattern(pattern) if self.pattern(pattern))
                    || source.expressions().any(|item| self.expression(item))
                    || self.block(body)
            }
            Statement::Expression { expression, .. } => self.expression(expression),
            Statement::BorrowText {
                source,
                success,
                failure_name,
                failure,
                ..
            } => {
                (failure_name.is_some() && matches!(self, Self::Std | Self::SubstrError { .. }))
                    || source.expressions().any(|value| self.expression(value))
                    || self.block(success)
                    || self.block(failure)
            }
            Statement::Match {
                scrutinee, arms, ..
            } => {
                self.expression(scrutinee)
                    || arms.iter().any(|arm| {
                        self.pattern(&arm.pattern)
                            || arm
                                .guard
                                .as_deref()
                                .is_some_and(|item| self.expression(item))
                            || self.block(&arm.body)
                    })
            }
        }
    }

    fn expression(&self, expression: &Expression) -> bool {
        match expression {
            Expression::Identifier(_)
            | Expression::IntegerLiteral { .. }
            | Expression::FloatLiteral { .. }
            | Expression::UnitLiteral { .. }
            | Expression::Boolean { .. }
            | Expression::StringLiteral { .. }
            | Expression::CharLiteral { .. } => false,
            Expression::QualifiedName { module, name } => {
                self.qualified(&module.value, &name.value, name.token.span)
            }
            Expression::TraitFunction {
                trait_ref,
                type_arguments,
                ..
            } => self.trait_ref(trait_ref) || type_arguments.iter().any(|item| self.ty(item)),
            Expression::AssociatedFunction {
                module, type_name, ..
            } => module.as_ref().is_some_and(|module| {
                self.qualified(&module.value, &type_name.value, type_name.token.span)
            }),
            Expression::StructLiteral {
                module,
                name,
                type_arguments,
                fields,
                ..
            } => {
                module.as_ref().is_some_and(|module| {
                    self.qualified(&module.value, &name.value, name.token.span)
                }) || type_arguments.iter().any(|item| self.ty(item))
                    || fields.iter().any(|(_, value)| self.expression(value))
            }
            Expression::Constructor {
                type_name,
                arguments,
                ..
            } => self.ty(type_name) || arguments.iter().any(|item| self.expression(item)),
            Expression::Call {
                function,
                type_arguments,
                arguments,
                ..
            } => {
                self.matches_call(function)
                    || self.expression(function)
                    || type_arguments
                        .as_ref()
                        .is_some_and(|args| args.arguments.iter().any(|item| self.ty(item)))
                    || arguments.iter().any(|item| self.expression(item))
            }
            Expression::FunctionLiteral {
                params,
                return_type,
                body,
                ..
            } => {
                params.iter().any(|item| self.param(item))
                    || self.ty(return_type)
                    || self.block(body)
            }
            Expression::Cast {
                operand, target, ..
            } => self.ty(target) || self.expression(operand),
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.expression(condition)
                    || self.expression(consequence)
                    || self.expression(alternative)
            }
            Expression::Infix { left, right, .. } => {
                let mut pending = vec![right.as_ref(), left.as_ref()];
                while let Some(expression) = pending.pop() {
                    if let Expression::Infix { left, right, .. } = expression {
                        pending.push(right);
                        pending.push(left);
                    } else if self.expression(expression) {
                        return true;
                    }
                }
                false
            }
            Expression::LetIn { value, body, .. }
            | Expression::Assign {
                left: value,
                value: body,
                ..
            }
            | Expression::CompoundAssign {
                left: value,
                right: body,
                ..
            }
            | Expression::IndexAccess {
                array: value,
                index: body,
                ..
            } => self.expression(value) || self.expression(body),
            Expression::Propagate { operand, .. }
            | Expression::ReferenceArgument { place: operand, .. }
            | Expression::MemberAccess {
                object: operand, ..
            } => self.expression(operand),
            Expression::Prefix { right, .. } => self.expression(right.innermost_prefix_operand()),
            Expression::If {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.expression(condition)
                    || self.block(consequence)
                    || alternative.as_ref().is_some_and(|item| self.block(item))
            }
            Expression::MethodCall {
                receiver,
                arguments,
                ..
            } => self.expression(receiver) || arguments.iter().any(|item| self.expression(item)),
            Expression::TupleLiteral { elements, .. } => {
                elements.iter().any(|item| self.expression(item))
            }
            Expression::ArrayLiteral {
                elements, repeat, ..
            } => {
                elements.iter().any(|item| self.expression(item))
                    || repeat.is_some_and(|length| self.array_length(length.span()))
            }
            Expression::SliceAccess {
                array, start, end, ..
            } => self.expression(array) || self.expression(start) || self.expression(end),
            Expression::Match {
                scrutinee, arms, ..
            } => {
                self.expression(scrutinee)
                    || arms.iter().any(|arm| {
                        self.pattern(&arm.pattern)
                            || arm
                                .guard
                                .as_deref()
                                .is_some_and(|item| self.expression(item))
                            || self.expression(&arm.body)
                    })
            }
        }
    }

    fn function(&self, function: &crate::ast::FunctionDef) -> bool {
        function
            .bounds
            .iter()
            .flatten()
            .any(|item| self.trait_ref(item))
            || self.signature(&function.params, function.return_type.as_ref())
            || self.block(&function.body)
    }
}

#[cfg(test)]
mod borrow_text_walk_tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    #[test]
    fn borrow_text_module_mentions_in_header_and_either_block() {
        for body in [
            "if let t = s[std.min(0, 1)..2] {} else {}",
            "if let t = s[0..2] { std.min(0, 1); } else {}",
            "defer if let t = s[0..2] {} else e { std.min(0, 1); }",
            "if let t = strview::from_utf8(&std.foo) {} else {}",
        ] {
            let source = format!("import std; fn f() {{ {body} }}");
            let mut parser = Parser::new(Lexer::new(source));
            let program = parser.parse_program();
            assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
            assert!(program_needs_bundled_std(&program), "{body}");
        }
    }
}
