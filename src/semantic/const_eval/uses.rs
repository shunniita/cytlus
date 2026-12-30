use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

use crate::ast::{
    BlockStatement, CallTypeArguments, ConstSyntax, DeferBody, Expression, ForEachBinding,
    Identifier, Import, ModuleId, Parameter, Pattern, Program, Statement,
};
use crate::types::{ArrayLengthSyntax, TypeSyntax};

pub(in crate::semantic) struct TypeSite {
    pub(in crate::semantic) module: ModuleId,
    pub(super) shadows: HashSet<String>,
    pub(in crate::semantic) type_parameters: Rc<[Identifier]>,
}

#[derive(Default)]
pub(super) struct Sites<'a> {
    pub(super) lengths: BTreeMap<(usize, usize), TypeSite>,
    pub(super) capacities: BTreeMap<(usize, usize), (TypeSite, &'a Expression)>,
}

#[derive(Clone, Default)]
struct Environment {
    bindings: Rc<RefCell<Vec<Binding>>>,
    head: Option<usize>,
    type_parameters: Rc<[Identifier]>,
    /// 定数式の内側。ここでの呼び出しは定数式の検査が拒否するため、容量としては診断しない。
    constant: bool,
}

struct Binding {
    name: String,
    previous: Option<usize>,
}

impl Environment {
    fn insert(&mut self, name: String) {
        let mut bindings = self.bindings.borrow_mut();
        let next = bindings.len();
        bindings.push(Binding {
            name,
            previous: self.head,
        });
        self.head = Some(next);
    }

    fn extend(&mut self, names: impl IntoIterator<Item = String>) {
        for name in names {
            self.insert(name);
        }
    }

    fn names(&self) -> HashSet<String> {
        let mut names = HashSet::new();
        let bindings = self.bindings.borrow();
        let mut current = self.head;
        while let Some(index) = current {
            let binding = &bindings[index];
            names.insert(binding.name.clone());
            current = binding.previous;
        }
        names
    }

    fn site(&self, module: ModuleId) -> TypeSite {
        TypeSite {
            module,
            shadows: self.names(),
            type_parameters: self.type_parameters.clone(),
        }
    }

    fn inside_constant(&self) -> Self {
        Self {
            constant: true,
            ..self.clone()
        }
    }
}

enum Node<'a> {
    Type(&'a TypeSyntax),
    Pattern(&'a Pattern),
    Expression(&'a Expression),
    Statement(&'a Statement),
    Block(&'a BlockStatement),
}

struct Collector<'a> {
    type_impl_headers: &'a super::super::traits::TypeImplHeaders,
    length_expressions: &'a BTreeMap<(usize, usize), Expression>,
    imports: &'a [Import],
    modules: super::FixedModules,
    pending: Vec<(Node<'a>, ModuleId, Environment)>,
    sites: Sites<'a>,
}

pub(in crate::semantic) fn collect(
    program: &Program,
    type_impl_headers: &super::super::traits::TypeImplHeaders,
) -> BTreeMap<(usize, usize), TypeSite> {
    program
        .const_syntax
        .as_ref()
        .map(|syntax| collect_sites(program, syntax, type_impl_headers, Default::default()).lengths)
        .unwrap_or_default()
}

/// 配列長の式と、同梱の `alloc.fixed(n)` と `array.fixed::<T>(n)` へ直接渡した引数を集めます。
pub(super) fn collect_sites<'a>(
    program: &'a Program,
    syntax: &'a ConstSyntax,
    type_impl_headers: &'a super::super::traits::TypeImplHeaders,
    modules: super::FixedModules,
) -> Sites<'a> {
    if syntax.array_length_expressions.is_empty() && modules.alloc.is_none() {
        return Sites::default();
    }
    let mut collector = Collector {
        type_impl_headers,
        length_expressions: &syntax.array_length_expressions,
        imports: &program.imports,
        modules,
        pending: Vec::new(),
        sites: Sites::default(),
    };
    for definition in &program.structs {
        let shadows = names(&definition.type_parameters);
        for field in &definition.fields {
            collector.push(Node::Type(&field.field_type), definition.module, &shadows);
        }
    }
    for definition in &program.enums {
        let shadows = names(&definition.type_parameters);
        for syntax in definition.variants.iter().flat_map(|v| &v.payload) {
            collector.push(Node::Type(syntax), definition.module, &shadows);
        }
    }
    for function in &program.functions {
        let shadows = names(&function.type_parameters);
        let shadows = collector.signature(
            &function.params,
            function.return_type.as_ref(),
            function.module,
            shadows,
        );
        let shadows = match syntax.const_function(function.name.token.span) {
            Some(_) => shadows.inside_constant(),
            None => shadows,
        };
        collector.push(Node::Block(&function.body), function.module, &shadows);
    }
    for function in &program.extern_functions {
        collector.signature(
            &function.params,
            function.return_type.as_ref(),
            function.module,
            Environment::default(),
        );
    }
    for constant in &syntax.constants {
        collector.push(
            Node::Type(&constant.declared_type),
            constant.module,
            &Environment::default(),
        );
        collector.push(
            Node::Expression(&constant.initializer),
            constant.module,
            &Environment::default().inside_constant(),
        );
    }
    for definition in &program.traits {
        for signature in &definition.signatures {
            collector.signature(
                &signature.params,
                signature.return_type.as_ref(),
                definition.module,
                Environment::default(),
            );
        }
    }
    // Self の展開で共有する配列長は、impl の見出しの名前環境で評価する
    for definition in &program.impls {
        collector.push(
            Node::Type(&definition.self_type),
            definition.module,
            &Environment::default(),
        );
    }
    while let Some((node, module, shadows)) = collector.pending.pop() {
        match node {
            Node::Type(syntax) => collector.ty(syntax, module, &shadows),
            Node::Pattern(pattern) => collector.pattern(pattern, module, &shadows),
            Node::Expression(expression) => collector.expression(expression, module, shadows),
            Node::Statement(statement) => collector.statement(statement, module, shadows),
            Node::Block(block) => {
                let mut shadows = shadows;
                for statement in &block.statements {
                    bind_statement(statement, &mut shadows);
                    collector.push(Node::Statement(statement), module, &shadows);
                }
            }
        }
    }
    collector.sites
}

fn names(identifiers: &[Identifier]) -> Environment {
    let mut environment = Environment {
        bindings: Rc::default(),
        head: None,
        type_parameters: Rc::from(identifiers),
        constant: false,
    };
    environment.extend(identifiers.iter().map(|name| name.value.clone()));
    environment
}

fn bind_pattern(pattern: &Pattern, shadows: &mut Environment) {
    let mut bindings = Vec::new();
    pattern.collect_binding_identifiers(&mut bindings);
    shadows.extend(bindings.into_iter().map(|name| name.value.clone()));
}

fn bind_statement(statement: &Statement, shadows: &mut Environment) {
    match statement {
        Statement::Let { name, .. } => {
            shadows.insert(name.value.clone());
        }
        Statement::PatternLet { pattern, .. } | Statement::LetElse { pattern, .. } => {
            bind_pattern(pattern, shadows)
        }
        Statement::TupleLet { names, .. } => {
            shadows.extend(names.iter().map(|name| name.value.clone()))
        }
        _ => {}
    }
}

impl<'a> Collector<'a> {
    fn push(&mut self, node: Node<'a>, module: ModuleId, shadows: &Environment) {
        self.pending.push((node, module, shadows.clone()));
    }

    /// 引数の型検査より先に要るので、宣言の ID ではなく同梱モジュール内の宣言名で照合する。
    fn is_fixed(
        &self,
        function: &Expression,
        type_arguments: Option<&CallTypeArguments>,
        module: ModuleId,
    ) -> bool {
        let bundled = match type_arguments.map(|types| types.arguments.len()) {
            None => self.modules.alloc,
            Some(1) => self.modules.array,
            Some(_) => None,
        };
        bundled.is_some()
            && matches!(function, Expression::QualifiedName { module: qualifier, name }
                if name.value == "fixed"
                    && Import::resolve(self.imports, module, &qualifier.value) == bundled)
    }

    fn signature(
        &mut self,
        params: &'a [Parameter],
        result: Option<&'a TypeSyntax>,
        module: ModuleId,
        mut shadows: Environment,
    ) -> Environment {
        for parameter in params {
            bind_pattern(&parameter.pattern, &mut shadows);
        }
        for parameter in params {
            self.push(Node::Type(&parameter.param_type), module, &shadows);
            self.push(Node::Pattern(&parameter.pattern), module, &shadows);
        }
        if let Some(result) = result {
            self.push(Node::Type(result), module, &shadows);
        }
        shadows
    }

    fn length(&mut self, length: ArrayLengthSyntax, module: ModuleId, shadows: &Environment) {
        if let ArrayLengthSyntax::Expression { span } = length {
            self.sites
                .lengths
                .entry((span.start, span.end))
                .or_insert_with(|| shadows.site(module));
            self.push(
                Node::Expression(&self.length_expressions[&(span.start, span.end)]),
                module,
                &shadows.inside_constant(),
            );
        }
    }

    fn ty(&mut self, syntax: &'a TypeSyntax, module: ModuleId, shadows: &Environment) {
        if self.type_impl_headers.ignores(syntax.span()) {
            return;
        }
        match syntax {
            TypeSyntax::Array {
                element, length, ..
            } => {
                self.length(*length, module, shadows);
                self.push(Node::Type(element), module, shadows);
            }
            TypeSyntax::Named { arguments, .. } => {
                for ty in arguments {
                    self.push(Node::Type(ty), module, shadows);
                }
            }
            TypeSyntax::Tuple { elements, .. } => {
                for ty in elements {
                    self.push(Node::Type(ty), module, shadows);
                }
            }
            TypeSyntax::Function {
                parameters,
                return_type,
                ..
            } => {
                for ty in parameters {
                    self.push(Node::Type(ty), module, shadows);
                }
                self.push(Node::Type(return_type), module, shadows);
            }
            TypeSyntax::Reference { referent, .. } => {
                self.push(Node::Type(referent), module, shadows)
            }
            TypeSyntax::Slice { element, .. } => self.push(Node::Type(element), module, shadows),
        }
    }

    fn pattern(&mut self, pattern: &'a Pattern, module: ModuleId, shadows: &Environment) {
        match pattern {
            Pattern::Variant {
                type_name, payload, ..
            } => {
                self.push(Node::Type(type_name), module, shadows);
                for pattern in payload {
                    self.push(Node::Pattern(pattern), module, shadows);
                }
            }
            Pattern::Struct {
                type_name, fields, ..
            } => {
                self.push(Node::Type(type_name), module, shadows);
                for (_, pattern) in fields {
                    self.push(Node::Pattern(pattern), module, shadows);
                }
            }
            Pattern::Tuple { elements, .. }
            | Pattern::Array { elements, .. }
            | Pattern::Or(elements) => {
                for pattern in elements {
                    self.push(Node::Pattern(pattern), module, shadows);
                }
            }
            _ => {}
        }
    }

    fn statement(&mut self, statement: &'a Statement, module: ModuleId, mut shadows: Environment) {
        match statement {
            Statement::Let {
                value, value_type, ..
            }
            | Statement::PatternLet {
                value, value_type, ..
            }
            | Statement::LetElse {
                value, value_type, ..
            } => {
                if let Some(ty) = value_type {
                    self.push(Node::Type(ty), module, &shadows);
                }
                self.push(Node::Expression(value), module, &shadows);
                match statement {
                    Statement::PatternLet { pattern, .. } => {
                        self.push(Node::Pattern(pattern), module, &shadows)
                    }
                    Statement::LetElse {
                        pattern,
                        alternative,
                        ..
                    } => {
                        self.push(Node::Pattern(pattern), module, &shadows);
                        self.push(Node::Block(alternative), module, &shadows);
                    }
                    _ => {}
                }
            }
            Statement::TupleLet { value, .. } => {
                self.push(Node::Expression(value), module, &shadows)
            }
            Statement::Expression { expression, .. } => {
                self.push(Node::Expression(expression), module, &shadows)
            }
            Statement::TupleAssign { value, .. } => {
                self.push(Node::Expression(value), module, &shadows)
            }
            Statement::Return { return_value, .. } => {
                if let Some(value) = return_value {
                    self.push(Node::Expression(value), module, &shadows);
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                self.push(Node::Expression(condition), module, &shadows);
                self.push(Node::Block(body), module, &shadows);
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => {
                if let Some(initializer) = initializer {
                    bind_statement(initializer, &mut shadows);
                    self.push(Node::Statement(initializer), module, &shadows);
                }
                if let Some(condition) = condition {
                    self.push(Node::Expression(condition), module, &shadows);
                }
                if let Some(update) = update {
                    self.push(Node::Expression(update), module, &shadows);
                }
                self.push(Node::Block(body), module, &shadows);
            }
            Statement::ForEach {
                binding,
                source,
                body,
                ..
            } => {
                for expression in source.expressions() {
                    self.push(Node::Expression(expression), module, &shadows);
                }
                match binding {
                    ForEachBinding::Identifier(identifier) => {
                        shadows.insert(identifier.value.clone())
                    }
                    ForEachBinding::Pattern(pattern) => {
                        self.push(Node::Pattern(pattern), module, &shadows);
                        bind_pattern(pattern, &mut shadows);
                    }
                }
                self.push(Node::Block(body), module, &shadows);
            }
            Statement::BorrowText {
                name,
                failure_name,
                source,
                success,
                failure,
                ..
            } => {
                for value in source.expressions() {
                    self.push(Node::Expression(value), module, &shadows);
                }
                let mut success_shadows = shadows.clone();
                success_shadows.insert(name.value.clone());
                self.push(Node::Block(success), module, &success_shadows);
                if let Some(name) = failure_name {
                    shadows.insert(name.value.clone());
                }
                self.push(Node::Block(failure), module, &shadows);
            }
            Statement::Match {
                scrutinee, arms, ..
            } => {
                self.push(Node::Expression(scrutinee), module, &shadows);
                for arm in arms {
                    self.push(Node::Pattern(&arm.pattern), module, &shadows);
                    let mut arm_shadows = shadows.clone();
                    bind_pattern(&arm.pattern, &mut arm_shadows);
                    if let Some(guard) = &arm.guard {
                        self.push(Node::Expression(guard), module, &arm_shadows);
                    }
                    self.push(Node::Block(&arm.body), module, &arm_shadows);
                }
            }
            Statement::Defer { body, .. } => match body {
                DeferBody::Statement(statement) => {
                    self.push(Node::Statement(statement), module, &shadows)
                }
                DeferBody::Block(block) => self.push(Node::Block(block), module, &shadows),
            },
            Statement::Break { .. } | Statement::Continue { .. } => {}
        }
    }

    fn expression(
        &mut self,
        expression: &'a Expression,
        module: ModuleId,
        mut shadows: Environment,
    ) {
        match expression {
            Expression::LetIn {
                name, value, body, ..
            } => {
                self.push(Node::Expression(value), module, &shadows);
                shadows.insert(name.value.clone());
                self.push(Node::Expression(body), module, &shadows);
            }
            Expression::FunctionLiteral {
                params,
                return_type,
                body,
                ..
            } => {
                let shadows = self.signature(params, Some(return_type), module, shadows);
                self.push(Node::Block(body), module, &shadows);
            }
            Expression::Constructor {
                type_name,
                arguments,
                ..
            } => {
                self.push(Node::Type(type_name), module, &shadows);
                for argument in arguments {
                    self.push(Node::Expression(argument), module, &shadows);
                }
            }
            Expression::StructLiteral {
                type_arguments,
                fields,
                ..
            } => {
                for ty in type_arguments {
                    self.push(Node::Type(ty), module, &shadows);
                }
                for (_, value) in fields {
                    self.push(Node::Expression(value), module, &shadows);
                }
            }
            Expression::MethodCall {
                receiver,
                arguments,
                ..
            } => {
                self.push(Node::Expression(receiver), module, &shadows);
                for argument in arguments {
                    self.push(Node::Expression(argument), module, &shadows);
                }
            }
            Expression::Call {
                function,
                type_arguments,
                arguments,
                ..
            } => {
                self.push(Node::Expression(function), module, &shadows);
                if let Some(types) = type_arguments {
                    for ty in &types.arguments {
                        self.push(Node::Type(ty), module, &shadows);
                    }
                }
                if let [capacity] = arguments.as_slice()
                    && !shadows.constant
                    && self.is_fixed(function, type_arguments.as_ref(), module)
                {
                    let span = capacity.span();
                    self.sites
                        .capacities
                        .insert((span.start, span.end), (shadows.site(module), capacity));
                    shadows.constant = true;
                }
                for argument in arguments {
                    self.push(Node::Expression(argument), module, &shadows);
                }
            }
            Expression::Cast {
                operand, target, ..
            } => {
                self.push(Node::Expression(operand), module, &shadows);
                self.push(Node::Type(target), module, &shadows);
            }
            Expression::TraitFunction { type_arguments, .. } => {
                for ty in type_arguments {
                    self.push(Node::Type(ty), module, &shadows);
                }
            }
            Expression::ValueIf {
                condition,
                consequence,
                alternative,
                ..
            } => {
                for expression in [condition, consequence, alternative] {
                    self.push(Node::Expression(expression), module, &shadows);
                }
            }
            Expression::If {
                condition,
                consequence,
                alternative,
                ..
            } => {
                self.push(Node::Expression(condition), module, &shadows);
                self.push(Node::Block(consequence), module, &shadows);
                if let Some(alternative) = alternative {
                    self.push(Node::Block(alternative), module, &shadows);
                }
            }
            Expression::Match {
                scrutinee, arms, ..
            } => {
                self.push(Node::Expression(scrutinee), module, &shadows);
                for arm in arms {
                    self.push(Node::Pattern(&arm.pattern), module, &shadows);
                    let mut arm_shadows = shadows.clone();
                    bind_pattern(&arm.pattern, &mut arm_shadows);
                    if let Some(guard) = &arm.guard {
                        self.push(Node::Expression(guard), module, &arm_shadows);
                    }
                    self.push(Node::Expression(&arm.body), module, &arm_shadows);
                }
            }
            Expression::Infix { left, right, .. }
            | Expression::CompoundAssign { left, right, .. } => {
                self.push(Node::Expression(left), module, &shadows);
                self.push(Node::Expression(right), module, &shadows);
            }
            Expression::Assign { left, value, .. } => {
                self.push(Node::Expression(left), module, &shadows);
                self.push(Node::Expression(value), module, &shadows);
            }
            Expression::IndexAccess { array, index, .. } => {
                self.push(Node::Expression(array), module, &shadows);
                self.push(Node::Expression(index), module, &shadows);
            }
            Expression::SliceAccess {
                array, start, end, ..
            } => {
                self.push(Node::Expression(array), module, &shadows);
                self.push(Node::Expression(start), module, &shadows);
                self.push(Node::Expression(end), module, &shadows);
            }
            Expression::Prefix { right, .. } => {
                self.push(Node::Expression(right), module, &shadows)
            }
            Expression::Propagate { operand, .. } => {
                self.push(Node::Expression(operand), module, &shadows)
            }
            Expression::ReferenceArgument { place, .. } => {
                self.push(Node::Expression(place), module, &shadows)
            }
            Expression::MemberAccess { object, .. } => {
                self.push(Node::Expression(object), module, &shadows)
            }
            Expression::TupleLiteral { elements, .. } => {
                for element in elements {
                    self.push(Node::Expression(element), module, &shadows);
                }
            }
            Expression::ArrayLiteral {
                elements, repeat, ..
            } => {
                for element in elements {
                    self.push(Node::Expression(element), module, &shadows);
                }
                if let Some(length) = repeat {
                    self.length(*length, module, &shadows);
                }
            }
            Expression::Identifier(_)
            | Expression::QualifiedName { .. }
            | Expression::IntegerLiteral { .. }
            | Expression::FloatLiteral { .. }
            | Expression::UnitLiteral { .. }
            | Expression::Boolean { .. }
            | Expression::StringLiteral { .. }
            | Expression::CharLiteral { .. }
            | Expression::AssociatedFunction { .. } => {}
        }
    }
}
