use std::env;
use std::io::{self, Write};

use cytlus::{TargetProfile, compile_program, modules::FsModuleSource};

fn write_json_string(output: &mut impl Write, text: &str) -> io::Result<()> {
    write!(output, "\"")?;
    for character in text.chars() {
        match character {
            '"' => write!(output, "\\\"")?,
            '\\' => write!(output, "\\\\")?,
            '\0'..='\u{001f}' => write!(output, "\\u{:04x}", u32::from(character))?,
            _ => write!(output, "{character}")?,
        }
    }
    write!(output, "\"")
}

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (profile, entry) = match args.as_slice() {
        [entry] if entry != "--freestanding" => (TargetProfile::Hosted, entry),
        [flag, entry] if flag == "--freestanding" && entry != flag => {
            (TargetProfile::Freestanding, entry)
        }
        _ => {
            return Err(io::Error::other(
                "usage: std_core_diagnostics [--freestanding] <entry>",
            ));
        }
    };

    let mut output = io::stdout().lock();
    match compile_program(entry, &FsModuleSource, profile) {
        Ok(_) => writeln!(output, r#"["accepted",[]]"#)?,
        Err(failure) => {
            write!(output, r#"["rejected",["#)?;
            for (index, diagnostic) in failure.diagnostics.iter().enumerate() {
                let (file, span) = failure.sources.locate(diagnostic.span);
                if file.source.get(span.start..span.end).is_none() {
                    return Err(io::Error::other(format!(
                        "invalid diagnostic range {span:?} for {}",
                        file.display_path
                    )));
                }
                if index != 0 {
                    write!(output, ",")?;
                }
                write!(output, "[")?;
                write_json_string(&mut output, &diagnostic.message)?;
                write!(output, ",")?;
                write_json_string(&mut output, &file.display_path)?;
                write!(output, ",{},{}]", span.start, span.end)?;
            }
            writeln!(output, "]]")?;
        }
    }
    output.flush()
}
