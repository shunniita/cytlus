use std::collections::HashMap;

use crate::ast::{
    BlockStatement, Expression, ForEachBinding, FunctionDef, Parameter, Pattern, Statement,
    TextSource,
};
use crate::diagnostic::Span;
use crate::types::{BodyAnalysis, BodyId, BodyOwner, FunctionId};

use super::evaluation::{BodyNode, walk_body};

pub(super) fn function_owner(
    id: crate::types::FunctionId,
    definition: &FunctionDef,
    active: Option<crate::types::FunctionId>,
) -> BodyOwner {
    if definition.type_parameters.is_empty() || active == Some(id) {
        BodyOwner::Concrete(id)
    } else {
        BodyOwner::Declaration(id)
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct BodyTable {
    entries: HashMap<BodyId, BodyAnalysis>,
    pub(super) typed_literals: HashMap<BodyId, super::closure_typing::LiteralTyping>,
    pub(super) iterator_calls: HashMap<BodyId, Vec<(Span, FunctionId)>>,
    pub(super) iterator_selections: HashMap<(BodyId, Span), super::iterator_for::HeaderSelection>,
}

impl BodyTable {
    #[cfg(test)]
    pub(super) fn testing() -> Self {
        let mut table = Self::default();
        table.entries.insert(
            BodyId::Function(crate::types::BodyOwner::Concrete(crate::types::FunctionId(
                0,
            ))),
            BodyAnalysis::default(),
        );
        table
    }

    #[cfg(test)]
    pub(super) fn entries(&self) -> impl Iterator<Item = (BodyId, &BodyAnalysis)> {
        self.entries.iter().map(|(&id, facts)| (id, facts))
    }

    pub(super) fn has_literals(&self) -> bool {
        self.entries
            .keys()
            .any(|id| matches!(id, BodyId::Literal { .. }))
    }

    pub(super) fn concrete_literal_used_types(
        &self,
    ) -> impl Iterator<Item = &crate::types::ResolvedType> {
        let mut bodies: Vec<_> = self
            .entries
            .iter()
            .filter_map(|(id, facts)| match id {
                BodyId::Literal {
                    owner: BodyOwner::Concrete(owner),
                    site,
                } => Some((*owner, *site, facts)),
                _ => None,
            })
            .collect();
        bodies.sort_by_key(|(owner, site, _)| (*owner, site.start, site.end));
        bodies
            .into_iter()
            .flat_map(|(_, _, facts)| &facts.used_types)
    }

    pub(super) fn direct_calls(&self) -> impl Iterator<Item = (BodyId, Span, FunctionId)> {
        self.entries.iter().flat_map(|(&body, facts)| {
            facts.calls.iter().filter_map(move |(site, target)| {
                let crate::types::CallTarget::Direct(id) = target else {
                    return None;
                };
                Some((body, *site, *id))
            })
        })
    }

    pub(super) fn callback_arguments(&self) -> Vec<(BodyId, Span, FunctionId)> {
        let mut arguments: Vec<_> = self
            .entries
            .iter()
            .flat_map(|(&body, facts)| {
                facts
                    .callback_arguments
                    .iter()
                    .map(move |&(site, target)| (body, site, target))
            })
            .collect();
        arguments.sort_by_key(|&(body, site, _)| {
            let literal = match body {
                BodyId::Function(_) => None,
                BodyId::Literal { site, .. } => Some((site.start, site.end)),
            };
            let owner = match body.owner() {
                BodyOwner::Concrete(id) => (0, id),
                BodyOwner::Declaration(id) => (1, id),
            };
            (owner, literal, site.start, site.end)
        });
        arguments
    }

    pub(super) fn get_mut(&mut self, id: BodyId) -> &mut BodyAnalysis {
        self.entries
            .get_mut(&id)
            .expect("typed body has structural identity")
    }

    pub(super) fn binding_body(&self, mut id: BodyId, declaration: Span) -> BodyId {
        loop {
            let facts = self.get(id).expect("binding body has structural identity");
            if facts.parameters.contains(&declaration) || facts.locals.contains(&declaration) {
                return id;
            }
            id = facts
                .parent
                .expect("resolved binding belongs to an ancestor");
        }
    }
    pub(super) fn get(&self, id: BodyId) -> Option<&BodyAnalysis> {
        self.entries.get(&id)
    }

    pub(super) fn inherit_bound_arithmetic(
        &mut self,
        concrete: BodyId,
        declaration: BodyId,
        declared_bodies: &Self,
    ) {
        let declared = declared_bodies
            .get(declaration)
            .expect("an instance has a declaration body");
        self.get_mut(concrete)
            .bound_arithmetic
            .clone_from(&declared.bound_arithmetic);
        for &(site, child) in &declared.children {
            let concrete_child = BodyId::Literal {
                owner: concrete.owner(),
                site,
            };
            debug_assert_eq!(self.get_mut(concrete_child).parent, Some(concrete));
            self.inherit_bound_arithmetic(concrete_child, child, declared_bodies);
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn append(&mut self, other: Self) {
        self.typed_literals.extend(other.typed_literals);
        self.iterator_calls.extend(other.iterator_calls);
        self.iterator_selections.extend(other.iterator_selections);
        for (id, facts) in other.entries {
            assert!(
                self.entries.insert(id, facts).is_none(),
                "duplicate body identity"
            );
        }
    }

    pub(super) fn declarations(mut self) -> Self {
        self.typed_literals
            .retain(|id, _| matches!(id.owner(), BodyOwner::Declaration(_)));
        self.entries
            .retain(|id, _| matches!(id.owner(), BodyOwner::Declaration(_)));
        self.iterator_calls
            .retain(|id, _| matches!(id.owner(), BodyOwner::Declaration(_)));
        self.iterator_selections
            .retain(|(id, _), _| matches!(id.owner(), BodyOwner::Declaration(_)));
        for facts in self.entries.values_mut() {
            // 宣言検査のenum IDは具体モデルのschemaを指さない
            facts.propagations.clear();
            facts.standard_propagation = None;
        }
        self
    }

    pub(super) fn analyze(&mut self, owner: BodyOwner, function: &FunctionDef) {
        self.analyze_body(
            BodyId::Function(owner),
            None,
            &function.params,
            &function.body,
        );
    }

    fn analyze_body(
        &mut self,
        id: BodyId,
        parent: Option<BodyId>,
        parameters: &[Parameter],
        body: &BlockStatement,
    ) {
        let mut facts = BodyAnalysis {
            parent,
            ..Default::default()
        };
        for parameter in parameters {
            pattern_locals(&parameter.pattern, &mut facts.parameters);
        }
        walk_body(body, &mut |node| match node {
            BodyNode::Statement(statement) => match statement {
                Statement::Let { name, .. }
                | Statement::ForEach {
                    binding: ForEachBinding::Identifier(name),
                    ..
                } => {
                    facts.locals.push(name.token.span);
                }
                Statement::PatternLet { pattern, .. } | Statement::LetElse { pattern, .. } => {
                    pattern_locals(pattern, &mut facts.locals);
                }
                Statement::ForEach {
                    binding: ForEachBinding::Pattern(pattern),
                    ..
                } => {
                    pattern_locals(pattern, &mut facts.locals);
                }
                Statement::TupleLet { names, .. } => {
                    facts
                        .locals
                        .extend(names.iter().map(|name| name.token.span));
                }
                Statement::BorrowText {
                    name,
                    source,
                    failure_name,
                    ..
                } => {
                    match source {
                        TextSource::Utf8 { .. } => facts.validates_utf8 = true,
                        TextSource::Substring { .. } => facts.takes_substring = true,
                    }
                    facts.locals.push(name.token.span);
                    facts
                        .locals
                        .extend(failure_name.iter().map(|name| name.token.span));
                }
                Statement::Match { arms, .. } => {
                    for arm in arms {
                        pattern_locals(&arm.pattern, &mut facts.locals);
                    }
                }
                _ => {}
            },
            BodyNode::Expression(expression) => {
                facts.expressions.push(expression.span());
                match expression {
                    Expression::LetIn { name, .. } => facts.locals.push(name.token.span),
                    Expression::FunctionLiteral { params, body, .. } => {
                        let child = BodyId::Literal {
                            owner: id.owner(),
                            site: expression.span(),
                        };
                        facts.children.push((expression.span(), child));
                        self.analyze_body(child, Some(id), params, body);
                    }
                    Expression::Match { arms, .. } => {
                        for arm in arms {
                            pattern_locals(&arm.pattern, &mut facts.locals);
                        }
                    }
                    _ => {}
                }
            }
        });
        facts.locals.sort_by_key(|span| (span.start, span.end));
        assert!(
            self.entries.insert(id, facts).is_none(),
            "duplicate body identity"
        );
    }
}

fn pattern_locals(pattern: &Pattern, locals: &mut Vec<Span>) {
    match pattern {
        Pattern::Binding(name) => locals.push(name.token.span),
        Pattern::Variant { payload, .. }
        | Pattern::Tuple {
            elements: payload, ..
        }
        | Pattern::Array {
            elements: payload, ..
        } => {
            for pattern in payload {
                pattern_locals(pattern, locals);
            }
        }
        Pattern::Struct { fields, .. } => {
            for (_, pattern) in fields {
                pattern_locals(pattern, locals);
            }
        }
        // ORの各候補は同じ束縛を導入し、既存の意味表は左端の宣言位置を使う
        Pattern::Or(alternatives) => {
            if let Some(first) = alternatives.first() {
                pattern_locals(first, locals);
            }
        }
        _ => {}
    }
}

// 依存収集では子本体へ入るが、親の評価計画には子の式を混ぜない
pub(crate) fn dependency_expressions(body: &BlockStatement) -> Vec<&Expression> {
    let mut expressions = Vec::new();
    for expression in super::body_expressions(body) {
        expressions.push(expression);
        if let Expression::FunctionLiteral { body, .. } = expression {
            expressions.extend(dependency_expressions(body));
        }
    }
    expressions
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::types::{BodyId, BodyOwner};
    use crate::{lexer::Lexer, parser::Parser};

    #[test]
    fn method_dependencies_visit_receiver_then_arguments_and_enter_literal_bodies() {
        let source = "fn f() { receiver::<i32>().m(argument::<bool>(), fn() -> i32 { return nested::<i32>(); }); }";
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let body = &program.functions[0].body;
        let explicit_calls = |expressions: Vec<&Expression>| {
            expressions
                .into_iter()
                .filter(|expr| {
                    matches!(
                        expr,
                        Expression::Call {
                            type_arguments: Some(_),
                            ..
                        }
                    )
                })
                .map(|expr| {
                    let span = expr.span();
                    &source[span.start..span.end]
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            explicit_calls(body_expressions(body)),
            ["receiver::<i32>()", "argument::<bool>()"]
        );
        assert_eq!(
            explicit_calls(dependency_expressions(body)),
            ["receiver::<i32>()", "argument::<bool>()", "nested::<i32>()"]
        );
    }

    #[test]
    fn associated_function_operands_visit_arguments_and_dependencies_in_order() {
        use crate::ast::{DeferBody, ModuleId, SourceDeclarationId};
        use crate::token::{Token, TokenType};

        let source = "import model; fn f() { defer { model.Point::read(first(), fn() -> i32 { return nested(); }, last()); } }";
        let mut program = parse(source);
        let body = &mut program.functions[0].body;
        let Statement::Defer {
            body: DeferBody::Block(cleanup),
            ..
        } = &mut body.statements[0]
        else {
            panic!("expected cleanup block");
        };
        let Statement::Expression { expression, .. } = &mut cleanup.statements[0] else {
            panic!("expected expression statement");
        };
        let Expression::Constructor {
            variant,
            open,
            arguments,
            close,
            ..
        } = expression
        else {
            panic!("expected legacy constructor");
        };
        let identifier = |value: &str, start: usize| Identifier {
            value: value.to_owned(),
            token: Token {
                token_type: TokenType::Ident(value.to_owned()),
                literal: value.to_owned(),
                span: Span::new(start, start + value.len()),
            },
        };
        let expected_span = Span::new(source.find("model.Point").unwrap(), close.end);
        *expression = Expression::Call {
            token: Token {
                token_type: TokenType::LParen,
                literal: "(".to_owned(),
                span: *open,
            },
            function: Box::new(Expression::AssociatedFunction {
                type_declaration: SourceDeclarationId {
                    module: ModuleId(1),
                    name_span: Span::new(200, 205),
                },
                function_declaration: SourceDeclarationId {
                    module: ModuleId(1),
                    name_span: Span::new(220, 224),
                },
                module: Some(identifier("model", expected_span.start)),
                type_name: identifier("Point", expected_span.start + "model.".len()),
                name: variant.clone(),
            }),
            type_arguments: None,
            arguments: std::mem::take(arguments),
            close: *close,
        };
        let spelling = |expr: &Expression| {
            let span = expr.span();
            &source[span.start..span.end]
        };
        assert_eq!(expression.span(), expected_span);
        let Expression::Call {
            function, token, ..
        } = expression
        else {
            unreachable!();
        };
        assert_eq!(spelling(function), "model.Point::read");
        assert_eq!(&source[token.span.start..token.span.end], "(");
        assert!(function.call_operands().is_none());
        assert_eq!(
            expression
                .call_operands()
                .unwrap()
                .map(spelling)
                .collect::<Vec<_>>(),
            ["first()", "fn() -> i32 { return nested(); }", "last()"]
        );

        let named_calls = |expressions: Vec<&Expression>| {
            expressions
                .into_iter()
                .filter(|expr| {
                    matches!(expr, Expression::Call { function, .. }
                    if matches!(function.as_ref(), Expression::Identifier(_)))
                })
                .map(spelling)
                .collect::<Vec<_>>()
        };
        assert_eq!(named_calls(body_expressions(body)), ["first()", "last()"]);
        assert_eq!(
            named_calls(dependency_expressions(body)),
            ["first()", "nested()", "last()"]
        );
    }

    #[test]
    fn declaration_checking_retains_opaque_propagation_proofs_before_transfer() {
        let mut modules = crate::modules::InMemoryModuleSource::new();
        modules.add_file("main.cyt", "import std; fn unused<T,E>(r:std.Result<T,E>, fallback:std.Result<bool,E>) -> std.Result<bool,E> { let n = r?; let f = fn(x:std.Result<i32,u8>) -> std.Result<bool,u8> { let n = x?; return std.Result::<bool,u8>::Ok(n > 0); }; return fallback; }");
        let (mut loaded, standard) =
            crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
        let (bodies, diagnostics, _) =
            crate::semantic::check_loaded_declarations(&mut loaded, standard);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let declaration = FunctionId(
            loaded
                .program
                .functions
                .iter()
                .position(|function| function.name.value == "unused")
                .unwrap(),
        );
        let body = BodyId::Function(BodyOwner::Declaration(declaration));
        let facts = bodies.body_analyses.get(body).unwrap();
        assert_eq!(facts.propagations.len(), 1);
        let proof = &facts.propagations[0].1;
        assert_eq!(
            proof.success_type,
            ResolvedType::OpaqueParameter {
                declaration,
                index: 0
            }
        );
        assert_eq!(
            *proof.failure.error_type().unwrap(),
            ResolvedType::OpaqueParameter {
                declaration,
                index: 1
            }
        );
        assert_eq!(Some(proof.output), facts.standard_result.map(Into::into));
        let child = bodies.body_analyses.get(facts.children[0].1).unwrap();
        assert_eq!(child.propagations.len(), 1);
        assert_eq!(
            child.propagations[0].1.success_type,
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: true
            }
        );
        assert_eq!(
            *child.propagations[0].1.failure.error_type().unwrap(),
            ResolvedType::Int {
                width: IntWidth::W8,
                signed: false
            }
        );
    }

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    fn texts<'a>(source: &'a str, spans: &[Span]) -> Vec<&'a str> {
        spans
            .iter()
            .map(|span| &source[span.start..span.end])
            .collect()
    }

    #[test]
    fn body_identity_keeps_children_and_following_parent_expressions_separate() {
        let source = "fn main() { let shared = 1; let first = fn(shared: i32) -> i32 { let child = 2; let inner = fn() -> i32 { let deepest = 3; return deepest; }; return child; }; let second = fn() -> i32 { let sibling = 4; return sibling; }; let after = 5; }";
        let program = parse(source);
        let (bodies, diagnostics, _) = generic_types::check_function_bodies(&program, None);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let owner = BodyOwner::Concrete(FunctionId(0));
        let root = BodyId::Function(owner);
        let parent = bodies.body_analyses.get(root).unwrap();
        assert_eq!(
            texts(source, &parent.locals),
            ["shared", "first", "second", "after"]
        );
        assert_eq!(parent.parent, None);
        let children: Vec<_> = parent
            .expressions
            .iter()
            .filter_map(|&site| {
                let id = BodyId::Literal { owner, site };
                bodies.body_analyses.get(id).map(|facts| (id, facts))
            })
            .collect();
        assert_eq!(children.len(), 2);
        assert_ne!(children[0].0, children[1].0);
        let (first_id, first) = children[0];
        assert_eq!(first.parent, Some(root));
        assert_eq!(texts(source, &first.parameters), ["shared"]);
        assert_eq!(texts(source, &first.locals), ["child", "inner"]);
        assert!(!texts(source, &parent.expressions).contains(&"child"));
        assert!(texts(source, &parent.expressions).contains(&"5"));
        let inner = first
            .expressions
            .iter()
            .find_map(|&site| bodies.body_analyses.get(BodyId::Literal { owner, site }))
            .unwrap();
        assert_eq!(inner.parent, Some(first_id));
        assert_eq!(texts(source, &inner.locals), ["deepest"]);
        assert_eq!(texts(source, &children[1].1.locals), ["sibling"]);
        assert_eq!(bodies.body_analyses.len(), 4);
    }

    #[test]
    fn body_identity_is_available_after_the_existing_validation_pipeline() {
        let source = "extern \"C\" fn foreign(x: i32) -> i32; fn pass<T>(x: T) -> T { let local = x; return local; } fn main() -> i32 { let local = pass::<i32>(3); pass::<bool>(true); return foreign(local); }";
        let program = parse(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        assert_eq!(validated.function_count(), 5);
        assert!(matches!(
            validated.function(FunctionId(2)),
            crate::validated::FunctionDeclaration::Extern(_)
        ));
        for id in [FunctionId(1), FunctionId(3), FunctionId(4)] {
            let facts = validated
                .body_analysis(BodyId::Function(BodyOwner::Concrete(id)))
                .unwrap();
            assert_eq!(texts(source, &facts.locals), ["local"]);
        }
        let declaration = BodyId::Function(BodyOwner::Declaration(FunctionId(0)));
        assert!(validated.body_analysis(declaration).is_some());
        assert!(
            validated
                .body_analysis(BodyId::Function(BodyOwner::Concrete(FunctionId(0))))
                .is_none()
        );
        assert!(
            validated
                .body_analysis(BodyId::Function(BodyOwner::Concrete(FunctionId(2))))
                .is_none()
        );
        let plain = parse("fn main() { let local = 1; }");
        let plain = crate::validated::validate_program(&plain).unwrap();
        assert!(
            plain
                .body_analysis(BodyId::Function(BodyOwner::Concrete(FunctionId(0))))
                .is_some()
        );
    }

    #[test]
    fn body_identity_distinguishes_generic_declaration_and_two_concrete_owners() {
        let source = "fn make<T>(x: T) { let f = fn() -> i32 { let child = 1; let inner = fn() -> i32 { return child; }; return child; }; let after = x; } fn main() { make::<i32>(1); make::<bool>(true); }";
        let program = parse(source);
        let (declarations, diagnostics, signatures) =
            generic_types::check_function_bodies(&program, None);
        let instances = generic_types::check_instances(
            &program,
            None,
            &declarations,
            &diagnostics,
            &signatures,
            None,
        );
        let Statement::Let { value, .. } = &program.functions[0].body.statements[0] else {
            panic!()
        };
        let site = value.span();
        let declared = BodyId::Literal {
            owner: BodyOwner::Declaration(FunctionId(0)),
            site,
        };
        let first = BodyId::Literal {
            owner: BodyOwner::Concrete(FunctionId(2)),
            site,
        };
        let second = BodyId::Literal {
            owner: BodyOwner::Concrete(FunctionId(3)),
            site,
        };
        let facts = declarations.body_analyses.get(declared).unwrap();
        assert_eq!(
            facts.parent,
            Some(BodyId::Function(BodyOwner::Declaration(FunctionId(0))))
        );
        assert!(declarations.body_analyses.get(first).is_none());
        for id in [first, second] {
            let concrete = instances.body_analyses.get(id).unwrap();
            assert_eq!(texts(source, &concrete.locals), ["child", "inner"]);
            assert_eq!(concrete.parent, Some(BodyId::Function(id.owner())));
            let inner = concrete
                .expressions
                .iter()
                .find_map(|&site| {
                    instances.body_analyses.get(BodyId::Literal {
                        owner: id.owner(),
                        site,
                    })
                })
                .unwrap();
            assert_eq!(inner.parent, Some(id));
        }
        assert_ne!(first, second);
        assert!(instances.body_analyses.get(declared).is_none());
        assert!(analyze_function_instances(&program, None, None).is_ok());
    }

    #[test]
    fn body_identity_owns_tuple_loop_and_both_match_pattern_bindings() {
        let source = "fn main() { let (a, b) = (1, 2); for element in 0..2 { let loop_local = element; } match ((0, 1)) { (0, chosen) | (chosen, 1) => { let f = fn() -> i32 { let (c, d) = (3, 4); match ((0, 1)) { (0, inside) | (inside, 1) => { let block_local = inside; }, _ => {} } return match ((0, 1)) { (0, answer) | (answer, 1) => answer, _ => 0 }; }; }, _ => {} } let result = match ((0, 1)) { (0, final_value) | (final_value, 1) => final_value, _ => 0 }; defer { let delayed = fn() -> Unit { let deferred_child = 5; }; } }";
        let program = parse(source);
        let (bodies, diagnostics, _) = generic_types::check_function_bodies(&program, None);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let owner = BodyOwner::Concrete(FunctionId(0));
        let parent = bodies.body_analyses.get(BodyId::Function(owner)).unwrap();
        assert_eq!(
            texts(source, &parent.locals),
            [
                "a",
                "b",
                "element",
                "loop_local",
                "chosen",
                "f",
                "result",
                "final_value",
                "delayed"
            ]
        );
        let children: Vec<_> = parent
            .expressions
            .iter()
            .filter_map(|&site| bodies.body_analyses.get(BodyId::Literal { owner, site }))
            .collect();
        assert_eq!(children.len(), 2);
        assert_eq!(
            texts(source, &children[0].locals),
            ["c", "d", "inside", "block_local", "answer"]
        );
        assert_eq!(texts(source, &children[1].locals), ["deferred_child"]);
        let chosen = source.find("chosen").unwrap();
        assert!(
            parent
                .locals
                .contains(&Span::new(chosen, chosen + "chosen".len()))
        );
        assert_eq!(
            parent
                .locals
                .iter()
                .filter(|span| &source[span.start..span.end] == "chosen")
                .count(),
            1
        );
    }
}
