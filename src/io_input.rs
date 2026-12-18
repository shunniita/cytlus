use crate::io_format::io_aliases;
use crate::lexer::Lexer;
use crate::modules::{LoadedProgram, program_needs_io_input};
use crate::parser::Parser;

/// Declarations added to the bundled `io` module when a program names any of them.
pub(crate) const INPUT_NAMES: [&str; 12] = [
    "ReadError",
    "ParseIntError",
    "read",
    "read_line",
    "parse_i8",
    "parse_i16",
    "parse_i32",
    "parse_i64",
    "parse_u8",
    "parse_u16",
    "parse_u32",
    "parse_u64",
];

const SOURCE: &str = include_str!("stdlib/io_input.cyt");

pub(crate) fn add_input_declarations(loaded: &mut LoadedProgram) {
    let Some(io) = loaded.bundled_io_module else {
        return;
    };
    let aliases = io_aliases(&loaded.program, io);
    if program_needs_io_input(&loaded.program, &aliases, &INPUT_NAMES) {
        append_declarations(loaded, io, "<cytlus:io-input>", SOURCE);
    }
}

#[cfg(test)]
const FLOAT_NAMES: [&str; 3] = ["ParseFloatError", "parse_f32", "parse_f64"];

#[cfg(test)]
pub(crate) fn add_input_declarations_with_float(loaded: &mut LoadedProgram) {
    let Some(io) = loaded.bundled_io_module else {
        return;
    };
    let aliases = io_aliases(&loaded.program, io);
    let floats = program_needs_io_input(&loaded.program, &aliases, &FLOAT_NAMES);
    let inputs = program_needs_io_input(&loaded.program, &aliases, &INPUT_NAMES);
    if inputs || floats {
        append_declarations(loaded, io, "<cytlus:io-input>", SOURCE);
    }
    if floats {
        append_declarations(
            loaded,
            io,
            "<cytlus:io-parse-float>",
            include_str!("stdlib/io_parse_float.cyt"),
        );
    }
}

fn append_declarations(
    loaded: &mut LoadedProgram,
    io: crate::ast::ModuleId,
    label: &str,
    source: &str,
) {
    let base = loaded.sources.push(label, source);
    let mut parser = Parser::new(Lexer::with_base(source.to_owned(), base));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "invalid compiler-supplied io input declarations"
    );
    for mut definition in program.enums {
        definition.module = io;
        loaded.program.enums.push(definition);
    }
    for mut function in program.functions {
        function.module = io;
        loaded.program.functions.push(function);
    }
}

#[cfg(test)]
mod tests;
