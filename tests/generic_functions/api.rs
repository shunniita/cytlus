use cytlus::diagnostic::render_in;
use cytlus::modules::FsModuleSource;
use cytlus::{CompileInput, TargetProfile, compile_program, compile_with_profile};
use std::{env, fs, process};

fn main() {
    let args: Vec<_> = env::args().collect();
    let profile = match args[2].as_str() {
        "hosted" => TargetProfile::Hosted,
        "freestanding" => TargetProfile::Freestanding,
        _ => panic!("unknown profile"),
    };
    let path = &args[3];
    let result = match args[1].as_str() {
        "single" => {
            let source = fs::read_to_string(path).unwrap();
            compile_with_profile(
                CompileInput {
                    source_name: path,
                    source: &source,
                },
                profile,
            )
            .map_err(|failure| {
                failure
                    .diagnostics
                    .iter()
                    .map(|diagnostic| format!("{diagnostic:?}"))
                    .collect::<Vec<_>>()
            })
        }
        "program" => compile_program(path, &FsModuleSource, profile).map_err(|failure| {
            failure
                .diagnostics
                .iter()
                .map(|diagnostic| {
                    format!(
                        "{diagnostic:?}\n{}",
                        render_in(&failure.sources, diagnostic)
                    )
                })
                .collect()
        }),
        _ => panic!("unknown API"),
    };
    match result {
        Ok(c) => print!("{c}"),
        Err(diagnostics) => {
            for diagnostic in diagnostics {
                eprintln!("{diagnostic}");
            }
            process::exit(1);
        }
    }
}
