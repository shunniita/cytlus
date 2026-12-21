// Copy into the unpatched baseline's tests/ directory. The manifest contains
// one source path per line, relative to the baseline checkout or absolute.
use cytlus::{CompileInput, TargetProfile, compile_with_profile};
use std::{env, fs, path::PathBuf};

#[test]
fn record_library_entry() {
    let manifest = fs::read_to_string(env::var_os("CYTLUS_LIBRARY_INPUTS").unwrap()).unwrap();
    let output = PathBuf::from(env::var_os("CYTLUS_LIBRARY_OUTPUT").unwrap());
    assert!(!manifest.trim().is_empty());
    fs::create_dir(&output).unwrap();
    for (index, source_name) in manifest.lines().enumerate() {
        let source = fs::read_to_string(source_name).unwrap();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let input = CompileInput {
                source_name,
                source: &source,
            };
            let (extension, body) = match compile_with_profile(input, profile) {
                Ok(c) => ("c", c),
                Err(error) => ("err", format!("{:?}", error.diagnostics)),
            };
            let name = format!("{index}.{profile:?}.{extension}");
            fs::write(output.join(name), body).unwrap();
        }
    }
}
