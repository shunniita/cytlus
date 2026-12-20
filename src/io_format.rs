pub(crate) mod spec;

use std::collections::{HashMap, HashSet};

use crate::ast::{CallTypeArguments, Expression, ModuleId, Program};
use crate::checked_operations::CheckedOperations;
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::Lexer;
use crate::modules::{BundledStd, LoadedProgram, program_needs_sprintf_error};
use crate::parser::Parser;
use crate::semantic::dependency_expressions;
use spec::{Conversion, FormatKind, FormatPlan, Piece};

pub(crate) fn io_aliases(program: &Program, io: ModuleId) -> HashMap<ModuleId, HashSet<&str>> {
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

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FormatHelper {
    pub(crate) name: String,
    pub(crate) plan: FormatPlan,
}

pub(crate) type SharedFormats = std::sync::Arc<FormatCalls>;

#[derive(Debug, Default, PartialEq)]
pub(crate) struct FormatCalls {
    pub(crate) helper_module: Option<ModuleId>,
    pub(crate) helpers: Vec<FormatHelper>,
    entries: HashMap<Span, Result<usize, Diagnostic>>,
}

impl FormatCalls {
    pub(crate) fn collect(loaded: &LoadedProgram) -> Self {
        let mut calls = Self::default();
        let Some(io) = loaded.bundled_io_module else {
            return calls;
        };
        let mut indices = HashMap::new();
        let aliases = io_aliases(&loaded.program, io);
        for function in &loaded.program.functions {
            let Some(names) = aliases.get(&function.module) else {
                continue;
            };
            for expression in dependency_expressions(&function.body) {
                let Some(entry) = format_call(expression, names) else {
                    continue;
                };
                let index = entry.map(|(bytes, plan)| {
                    *indices
                        .entry((plan.kind, bytes))
                        .or_insert_with(|| calls.add_helper(plan))
                });
                calls.entries.insert(expression.span(), index);
            }
        }
        calls
    }

    fn add_helper(&mut self, plan: FormatPlan) -> usize {
        let index = self.helpers.len();
        let stem = match plan.kind {
            FormatKind::Print => "print",
            FormatKind::Buffer => "buffer",
        };
        self.helpers.push(FormatHelper {
            name: format!("{stem}_{index}"),
            plan,
        });
        index
    }

    pub(crate) fn valid_indices(&self) -> bool {
        let mut used = vec![false; self.helpers.len()];
        for index in self
            .entries
            .values()
            .filter_map(|entry| entry.as_ref().ok())
        {
            let Some(slot) = used.get_mut(*index) else {
                return false;
            };
            *slot = true;
        }
        used.into_iter().all(|used| used)
    }

    pub(crate) fn get(&self, call: Span) -> Option<Result<&FormatHelper, &Diagnostic>> {
        self.entries
            .get(&call)
            .map(|entry| entry.as_ref().map(|&index| &self.helpers[index]))
    }
}

impl FormatKind {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        match name {
            "printf" => Some(Self::Print),
            "sprintf" => Some(Self::Buffer),
            _ => None,
        }
    }
}

fn format_call<'a>(
    expression: &'a Expression,
    aliases: &HashSet<&str>,
) -> Option<Result<(&'a [u8], FormatPlan), Diagnostic>> {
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
    let kind = FormatKind::from_name(&name.value)?;
    Some(plan_call(
        kind,
        expression.span(),
        type_arguments.as_ref(),
        arguments,
    ))
}

fn plan_call<'a>(
    kind: FormatKind,
    call: Span,
    type_arguments: Option<&CallTypeArguments>,
    arguments: &'a [Expression],
) -> Result<(&'a [u8], FormatPlan), Diagnostic> {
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
    Ok((value.as_bytes(), plan))
}

pub(crate) fn attach(
    loaded: &mut LoadedProgram,
    std: BundledStd,
    checked: CheckedOperations,
) -> FormatCalls {
    let Some(io) = loaded.bundled_io_module else {
        return FormatCalls::default();
    };
    add_sprintf_error(loaded);
    let mut calls = FormatCalls::collect(loaded);
    if calls.helpers.is_empty() {
        return calls;
    }
    let module = checked
        .helper_module
        .map_or(std.next_module, |id| ModuleId(id.0 + 1));
    let mut source = String::from("import std;\nimport io;\n");
    for helper in &calls.helpers {
        helper.append_source(&mut source);
    }
    let base = loaded.sources.push("<cytlus:io-format>", &source);
    let mut parser = Parser::new(Lexer::with_base(source, base));
    let helpers = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "invalid compiler-supplied io format module"
    );
    for mut import in helpers.imports {
        import.module = module;
        import.target_module = match import.name.value.as_str() {
            "std" => std.module,
            "io" => io,
            _ => unreachable!("unexpected io format import"),
        };
        loaded.program.imports.push(import);
    }
    for mut function in helpers.functions {
        function.module = module;
        loaded.program.functions.push(function);
    }
    calls.helper_module = Some(module);
    calls
}

impl FormatHelper {
    fn append_source(&self, source: &mut String) {
        use std::fmt::Write;
        let (buffer, use_buffer, result, error) = match self.plan.kind {
            FormatKind::Print => ("", "", "Unit, io.Error", "io.Error::Write()"),
            FormatKind::Buffer => (
                "buffer: &mut [u8], ",
                "buffer.len; ",
                "i64, io.SprintfError",
                "io.SprintfError::BufferTooSmall()",
            ),
        };
        write!(source, "fn {}({buffer}format: str", self.name).unwrap();
        let mut uses = String::new();
        for piece in &self.plan.pieces {
            if let Piece::Convert { argument, spec } = piece {
                let ty = parameter_type(spec.conversion);
                write!(source, ", a{argument}: {ty}").unwrap();
                write!(uses, " a{argument};").unwrap();
            }
        }
        writeln!(source, ") -> std.Result<{result}> {{").unwrap();
        writeln!(source, "    {use_buffer}format;{uses}").unwrap();
        writeln!(
            source,
            "    return std.Result::<{result}>::Err({error});\n}}"
        )
        .unwrap();
    }
}

pub(crate) fn parameter_type(conversion: Conversion) -> &'static str {
    use Conversion::*;
    match conversion {
        Decimal | Integer => "i64",
        Unsigned | Hex | UpperHex | Octal => "u64",
        Str => "str",
        Char => "char",
        Fixed | UpperFixed | Exponent | UpperExponent | General | UpperGeneral => "f64",
    }
}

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
