use std::collections::{HashMap, HashSet};

use crate::ast::{FunctionDef, FunctionOwner, Identifier, ModuleId, Program, Statement};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::{FunctionId, ParameterPassing, ParameterType, ResolvedType};

use super::super::{FunctionSignature, validate_declaration_name};
use super::ir::ConstRoot;
use super::scalar_type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ConstId(pub(crate) usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstTarget {
    Constant(ConstId),
    Function(FunctionId),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConstantDeclaration {
    pub(crate) source: usize,
    pub(crate) module: ModuleId,
    pub(crate) name: String,
    pub(crate) public: bool,
    pub(crate) span: Span,
    pub(crate) ty: Option<ResolvedType>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstLookup {
    Found(ConstTarget),
    Rejected,
    Private,
    Missing,
    MissingImport,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ConstIndex {
    pub(in crate::semantic) type_impl_headers: super::super::traits::TypeImplHeaders,
    pub(crate) constants: Vec<ConstantDeclaration>,
    pub(crate) signatures: Vec<FunctionSignature>,
    names: HashMap<(ModuleId, String), (ConstTarget, bool)>,
    rejected_names: HashSet<(ModuleId, String)>,
    rejected_declarations: HashSet<Span>,
    imports: HashMap<(ModuleId, String), ModuleId>,
    pub(super) failure_causes: HashMap<ConstRoot, Span>,
    rejection_causes: HashMap<(ModuleId, String), Span>,
}

impl ConstIndex {
    pub(in crate::semantic) fn for_program(program: &Program) -> Self {
        Self {
            type_impl_headers: super::super::traits::TypeImplHeaders::collect(program),
            ..Self::default()
        }
    }

    pub(crate) fn collect(program: &Program, diagnostics: &mut Vec<Diagnostic>) -> Self {
        let syntax = program
            .const_syntax
            .as_ref()
            .expect("new syntax is present");
        let mut result = Self::collect_name_conflicts(program, diagnostics);
        result.imports = program
            .imports
            .iter()
            .filter(|i| !result.rejects(i.name.token.span))
            .map(|i| ((i.module, i.name.value.clone()), i.target_module))
            .collect();
        let mut constants: Vec<_> = syntax.constants.iter().enumerate().collect();
        constants.sort_by_key(|(_, d)| (d.name.token.span.start, d.name.token.span.end));
        for (source, definition) in constants {
            let id = ConstId(result.constants.len());
            let before = diagnostics.len();
            let allowed =
                result.check_name(&definition.name, definition.module, "constant", diagnostics);
            let ty = scalar_type(&definition.declared_type, "constant type", diagnostics);
            let key = (definition.module, definition.name.value.clone());
            if allowed && ty.is_some() {
                result.names.insert(
                    key,
                    (ConstTarget::Constant(id), definition.public.is_some()),
                );
            } else {
                let cause = diagnostics
                    .get(before)
                    .map_or(definition.name.token.span, |d| d.span);
                result.failure_causes.insert(ConstRoot::Constant(id), cause);
                result.rejection_causes.entry(key.clone()).or_insert(cause);
                result.rejected_names.insert(key);
            }
            result.constants.push(ConstantDeclaration {
                source,
                module: definition.module,
                name: definition.name.value.clone(),
                public: definition.public.is_some(),
                span: definition.name.token.span,
                ty,
            });
        }
        result.signatures = program
            .functions
            .iter()
            .map(|f| unknown_signature(f.params.len()))
            .chain(
                program
                    .extern_functions
                    .iter()
                    .map(|f| unknown_signature(f.params.len())),
            )
            .collect();
        for (position, function) in program.functions.iter().enumerate() {
            if syntax.const_function(function.name.token.span).is_none() {
                continue;
            }
            let id = FunctionId(position);
            let before = diagnostics.len();
            let allowed =
                result.check_name(&function.name, function.module, "function", diagnostics);
            let signature = check_function(function, diagnostics);
            let key = (function.module, function.name.value.clone());
            if !allowed || before != diagnostics.len() {
                let cause = diagnostics
                    .get(before)
                    .map_or(function.name.token.span, |d| d.span);
                result.failure_causes.insert(ConstRoot::Function(id), cause);
                result.rejection_causes.entry(key.clone()).or_insert(cause);
                result.rejected_names.insert(key);
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(entry) = result.names.entry(key) {
                result.signatures[id.0] = signature;
                entry.insert((ConstTarget::Function(id), function.public.is_some()));
            }
        }
        result
    }

    pub(in crate::semantic) fn collect_name_conflicts(
        program: &Program,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Self {
        let mut index = Self::for_program(program);
        if program.const_syntax.is_some() {
            index.collect_conflicts(program, diagnostics);
        }
        index
    }

    fn check_name(
        &mut self,
        name: &Identifier,
        module: ModuleId,
        kind: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        if self.rejects(name.token.span) {
            return false;
        }
        let valid = validate_declaration_name(name, kind, &HashSet::new(), true, diagnostics);
        if !valid {
            self.rejected_declarations.insert(name.token.span);
            self.rejected_names.insert((module, name.value.clone()));
        }
        valid
    }

    fn collect_conflicts(&mut self, program: &Program, diagnostics: &mut Vec<Diagnostic>) {
        let mut declarations = Vec::new();
        declarations.extend(
            program
                .functions
                .iter()
                .filter(|f| f.owner == FunctionOwner::TopLevel)
                .map(|d| (d.module, &d.name, "function")),
        );
        declarations.extend(
            program
                .extern_functions
                .iter()
                .map(|d| (d.module, &d.name, "function")),
        );
        declarations.extend(
            program
                .structs
                .iter()
                .map(|d| (d.module, &d.name, "struct")),
        );
        declarations.extend(program.enums.iter().map(|d| (d.module, &d.name, "enum")));
        declarations.extend(
            program
                .imports
                .iter()
                .map(|d| (d.module, &d.name, "imported module")),
        );
        declarations.extend(
            program
                .const_syntax
                .as_ref()
                .unwrap()
                .constants
                .iter()
                .map(|d| (d.module, &d.name, "constant")),
        );
        declarations.sort_by_key(|(_, name, _)| (name.token.span.start, name.token.span.end));
        let mut seen = HashMap::new();
        for &(module, _, _) in &declarations {
            seen.insert(
                (module, crate::parser::IMPLICIT_STD_MODULE),
                "imported module",
            );
        }
        for (module, name, kind) in declarations {
            let Some(previous) = seen.get(&(module, name.value.as_str())).copied() else {
                seen.insert((module, name.value.as_str()), kind);
                continue;
            };
            if previous != "constant" && kind != "constant" {
                continue;
            }
            let message = if previous == kind {
                format!("duplicate {kind} declaration `{}`", name.value)
            } else {
                format!(
                    "{kind} name `{}` conflicts with {previous} name `{}`",
                    name.value, name.value
                )
            };
            diagnostics.push(Diagnostic::new(message, name.token.span));
            self.rejected_declarations.insert(name.token.span);
        }
    }

    pub(crate) fn rejects(&self, span: Span) -> bool {
        self.rejected_declarations.contains(&span)
    }

    pub(crate) fn retain_functions(
        &mut self,
        program: &Program,
        accepted: &[((ModuleId, String), FunctionId)],
        diagnostics: &[Diagnostic],
    ) {
        let mut rejected = Vec::new();
        self.names.retain(|key, (target, _)| {
            let ConstTarget::Function(id) = target else {
                return true;
            };
            let function = &program.functions[id.0];
            let cause = diagnostics
                .iter()
                .find(|d| {
                    function.name.token.span.start <= d.span.start
                        && d.span.start < function.body.token.span.start
                })
                .map(|d| d.span);
            let valid = accepted
                .iter()
                .any(|(name, accepted_id)| name == key && accepted_id == id)
                && cause.is_none();
            if !valid {
                let cause = cause.unwrap_or(function.name.token.span);
                self.failure_causes.insert(ConstRoot::Function(*id), cause);
                self.rejection_causes.entry(key.clone()).or_insert(cause);
                self.signatures[id.0] = unknown_signature(function.params.len());
                rejected.push(key.clone());
            }
            valid
        });
        self.rejected_names.extend(rejected);
    }

    pub(crate) fn is_const_function(&self, id: FunctionId) -> bool {
        self.failure_causes.contains_key(&ConstRoot::Function(id))
            || self
                .signatures
                .get(id.0)
                .is_some_and(|s| !s.return_type.contains_unknown())
    }

    pub(crate) fn lookup(
        &self,
        module: ModuleId,
        qualifier: Option<&str>,
        name: &str,
    ) -> ConstLookup {
        let target_module = match qualifier {
            Some(qualifier) => match self.imports.get(&(module, qualifier.to_owned())) {
                Some(target) => *target,
                None => return ConstLookup::MissingImport,
            },
            None => module,
        };
        let key = (target_module, name.to_owned());
        if let Some(&(target, public)) = self.names.get(&key) {
            if target_module != module && !public {
                ConstLookup::Private
            } else {
                ConstLookup::Found(target)
            }
        } else if self.rejected_names.contains(&key) {
            ConstLookup::Rejected
        } else {
            ConstLookup::Missing
        }
    }

    pub(super) fn rejection_cause(
        &self,
        module: ModuleId,
        qualifier: Option<&str>,
        name: &str,
    ) -> Option<Span> {
        let module = match qualifier {
            Some(qualifier) => *self.imports.get(&(module, qualifier.to_owned()))?,
            None => module,
        };
        self.rejection_causes
            .get(&(module, name.to_owned()))
            .copied()
    }
}

fn unknown_signature(arity: usize) -> FunctionSignature {
    FunctionSignature {
        params: vec![
            ParameterType {
                ty: ResolvedType::Unknown,
                passing: ParameterPassing::Value
            };
            arity
        ],
        return_type: ResolvedType::Unknown,
    }
}

fn check_function(function: &FunctionDef, diagnostics: &mut Vec<Diagnostic>) -> FunctionSignature {
    if let Some(parameter) = function.type_parameters.first() {
        diagnostics.push(Diagnostic::new(
            "const functions cannot have type parameters",
            parameter.token.span,
        ));
    }
    let params = function
        .params
        .iter()
        .map(|parameter| {
            if parameter
                .binding_name()
                .is_none_or(|name| name.value == "_")
            {
                diagnostics.push(Diagnostic::new(
                    "const function parameters must be named bindings",
                    parameter.span(),
                ));
            }
            ParameterType {
                ty: scalar_type(
                    &parameter.param_type,
                    "const function parameter type",
                    diagnostics,
                )
                .unwrap_or(ResolvedType::Unknown),
                passing: ParameterPassing::Value,
            }
        })
        .collect();
    let return_type = if let Some(syntax) = &function.return_type {
        scalar_type(syntax, "const function return type", diagnostics)
            .unwrap_or(ResolvedType::Unknown)
    } else {
        diagnostics.push(Diagnostic::new(
            "const functions require an explicit integer or bool return type",
            function.name.token.span,
        ));
        ResolvedType::Unknown
    };
    if !matches!(
        function.body.statements.as_slice(),
        [Statement::Return {
            return_value: Some(_),
            ..
        }]
    ) {
        let span = function
            .body
            .statements
            .iter()
            .find(|s| {
                !matches!(
                    s,
                    Statement::Return {
                        return_value: Some(_),
                        ..
                    }
                )
            })
            .or_else(|| function.body.statements.get(1))
            .map_or(function.body.token.span, statement_start);
        diagnostics.push(Diagnostic::new(
            "const function body must contain a single return expression",
            span,
        ));
    }
    FunctionSignature {
        params,
        return_type,
    }
}

fn statement_start(statement: &Statement) -> Span {
    match statement {
        Statement::Defer { token, .. }
        | Statement::Let { token, .. }
        | Statement::PatternLet { token, .. }
        | Statement::LetElse { token, .. }
        | Statement::TupleLet { token, .. }
        | Statement::TupleAssign { token, .. }
        | Statement::Return { token, .. }
        | Statement::While { token, .. }
        | Statement::For { token, .. }
        | Statement::ForEach { token, .. }
        | Statement::Expression { token, .. }
        | Statement::BorrowText { token, .. }
        | Statement::Match { token, .. }
        | Statement::Break { token }
        | Statement::Continue { token } => token.span,
    }
}
