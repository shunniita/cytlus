pub(crate) mod spec;

use std::collections::{HashMap, HashSet};

use crate::ast::{CallTypeArguments, Expression, ModuleId, Program};
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::Lexer;
use crate::modules::{LoadedProgram, program_needs_sprintf_error};
use crate::parser::Parser;
use crate::semantic::dependency_expressions;
use spec::{FormatKind, FormatPlan, Piece};

fn io_aliases(program: &Program, io: ModuleId) -> HashMap<ModuleId, HashSet<&str>> {
    let mut aliases = HashMap::<_, HashSet<_>>::new();
    for import in &program.imports {
        if import.target_module == io {
            aliases
                .entry(import.module)
                .or_default()
                .insert(import.name.value.as_str());
        }
    }
    aliases
}

#[derive(Default)]
pub(crate) struct FormatCalls {
    entries: HashMap<Span, Result<FormatPlan, Diagnostic>>,
}

impl FormatCalls {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn collect(loaded: &LoadedProgram) -> Self {
        let mut calls = Self::default();
        let Some(io) = loaded.bundled_io_module else {
            return calls;
        };
        let aliases = io_aliases(&loaded.program, io);
        for function in &loaded.program.functions {
            let Some(names) = aliases.get(&function.module) else {
                continue;
            };
            for expression in dependency_expressions(&function.body) {
                if let Some(entry) = format_call(expression, names) {
                    calls.entries.insert(expression.span(), entry);
                }
            }
        }
        calls
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn get(&self, call: Span) -> Option<&Result<FormatPlan, Diagnostic>> {
        self.entries.get(&call)
    }
}

fn format_call(
    expression: &Expression,
    aliases: &HashSet<&str>,
) -> Option<Result<FormatPlan, Diagnostic>> {
    let Expression::Call {
        function,
        type_arguments,
        arguments,
        ..
    } = expression
    else {
        return None;
    };
    let Expression::QualifiedName { module, name } = function.as_ref() else {
        return None;
    };
    if !aliases.contains(module.value.as_str()) {
        return None;
    }
    let kind = match name.value.as_str() {
        "printf" => FormatKind::Print,
        "sprintf" => FormatKind::Buffer,
        _ => return None,
    };
    Some(plan_call(
        kind,
        expression.span(),
        type_arguments.as_ref(),
        arguments,
    ))
}

fn plan_call(
    kind: FormatKind,
    call: Span,
    type_arguments: Option<&CallTypeArguments>,
    arguments: &[Expression],
) -> Result<FormatPlan, Diagnostic> {
    let (name, position) = match kind {
        FormatKind::Print => ("printf", 0),
        FormatKind::Buffer => ("sprintf", 1),
    };
    if let Some(types) = type_arguments {
        return Err(Diagnostic::new(
            format!("`{name}` does not accept type arguments"),
            types.span,
        ));
    }
    let Some(format) = arguments.get(position) else {
        return Err(Diagnostic::new(
            format!("`{name}` requires a format string"),
            call,
        ));
    };
    let Expression::StringLiteral { value, token } = format else {
        return Err(Diagnostic::new(
            "format must be a string literal",
            format.span(),
        ));
    };
    let plan = spec::parse(kind, value.as_bytes(), token)?;
    let expected = plan
        .pieces
        .iter()
        .filter(|piece| matches!(piece, Piece::Convert { .. }))
        .count();
    let actual = arguments.len() - position - 1;
    if actual != expected {
        let noun = if expected == 1 {
            "argument"
        } else {
            "arguments"
        };
        return Err(Diagnostic::new(
            format!("expected {expected} format {noun}, found {actual}"),
            call,
        ));
    }
    Ok(plan)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn add_sprintf_error(loaded: &mut LoadedProgram) {
    let Some(io) = loaded.bundled_io_module else {
        return;
    };
    if !program_needs_sprintf_error(&loaded.program, &io_aliases(&loaded.program, io)) {
        return;
    }
    let source = "pub enum SprintfError { BufferTooSmall }";
    let base = loaded.sources.push("<cytlus:io-sprintf-error>", source);
    let mut parser = Parser::new(Lexer::with_base(source.to_owned(), base));
    let mut program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "invalid compiler-supplied SprintfError"
    );
    let mut error = program.enums.pop().expect("SprintfError declaration");
    error.module = io;
    loaded.program.enums.push(error);
}

#[cfg(test)]
mod tests;
