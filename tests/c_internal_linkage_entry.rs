// The library entry (`compile_with_profile`) keeps functions the CLI drops. Its output must equal the
// frozen pre-change C once `static ` is put on every function that is not public.
use cytlus::{CompileInput, TargetProfile, compile_with_profile};
use std::fs;
use std::path::{Path, PathBuf};

struct Function {
    prototype: String,
    definition: String,
    is_static: bool,
    public: bool,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/c_internal_linkage/compat")
}

fn quoted(line: &str, key: &str) -> Option<String> {
    let rest = line.trim().strip_prefix(&format!("\"{key}\": \""))?;
    let value = rest.trim_end_matches(',').strip_suffix('"')?;
    assert!(!value.contains('\\'), "escapes are not supported: {line}");
    Some(value.to_owned())
}

// The reference JSON is pretty-printed with one key per line, so a line scan stands in for a JSON crate.
fn functions(json: &str) -> Vec<Function> {
    let mut found = Vec::new();
    let (mut prototype, mut definition, mut c_name, mut is_static) = (None, None, None, None);
    for line in json.lines() {
        prototype = quoted(line, "prototype").or(prototype);
        definition = quoted(line, "definition").or(definition);
        c_name = quoted(line, "c_name").or(c_name);
        if let Some(value) = line.trim().strip_prefix("\"static\": ") {
            is_static = Some(value.trim_end_matches(',') == "true");
        }
        if matches!(line.trim(), "}" | "},") && prototype.is_some() {
            found.push(Function {
                prototype: prototype.take().unwrap(),
                definition: definition.take().unwrap(),
                public: c_name.take().unwrap() == "main",
                is_static: is_static.take().unwrap(),
            });
        }
    }
    found
}

fn with_statics(reference: &str, functions: &[Function]) -> String {
    let mut lines: Vec<String> = reference.lines().map(str::to_owned).collect();
    let mut inserted = 0;
    let private = functions.iter().filter(|f| !f.is_static && !f.public);
    for function in private.clone() {
        for text in [&function.prototype, &function.definition] {
            let hits: Vec<usize> = (0..lines.len()).filter(|&i| &lines[i] == text).collect();
            assert_eq!(hits.len(), 1, "{text:?} must match exactly one line");
            lines[hits[0]].insert_str(0, "static ");
            inserted += 1;
        }
    }
    assert_eq!(inserted, 2 * private.count());
    lines.join("\n") + "\n"
}

fn check(input: &str, profile: TargetProfile, suffix: &str) -> String {
    let source = fs::read_to_string(root().join(format!("inputs/{input}.cyt"))).unwrap();
    let generated = compile_with_profile(
        CompileInput {
            source_name: &format!("{input}.cyt"),
            source: &source,
        },
        profile,
    )
    .unwrap_or_else(|error| panic!("{input} {suffix}: {:?}", error.diagnostics));
    let base = format!("{}/library_entry/{input}.{suffix}", root().display());
    let reference = fs::read_to_string(format!("{base}.c"))
        .unwrap()
        .replace("\r\n", "\n");
    let json = fs::read_to_string(format!("{base}.json")).unwrap();
    let expected = with_statics(&reference, &functions(&json));
    assert_eq!(
        generated.replace("\r\n", "\n"),
        expected,
        "{input} {suffix}"
    );
    generated
}

#[test]
fn library_entry_matches_the_frozen_reference_with_static_added() {
    for input in ["generic", "legacy", "opaque"] {
        for (profile, suffix) in [
            (TargetProfile::Hosted, "hosted"),
            (TargetProfile::Freestanding, "freestanding"),
        ] {
            let generated = check(input, profile, suffix);
            // The declaration survives even with an unused callback-taking `take` or a generic `Box<T>` in the input.
            assert_eq!(
                generated.matches("\nstruct spare;\n").count(),
                1,
                "{input} {suffix}"
            );
        }
    }
}

#[test]
fn private_functions_get_static_and_public_ones_do_not() {
    let json = r#"{
 "functions": [
  {
   "c_name": "main",
   "definition": "i32 main(void) {",
   "id": 1,
   "prototype": "i32 main(void);",
   "static": false
  },
  {
   "c_name": "helper",
   "definition": "i32 helper(void) {",
   "id": 2,
   "prototype": "i32 helper(void);",
   "static": false
  }
 ]
}"#;
    let reference = "i32 main(void);\ni32 helper(void);\ni32 main(void) {\ni32 helper(void) {\n";
    assert_eq!(
        with_statics(reference, &functions(json)),
        "i32 main(void);\nstatic i32 helper(void);\ni32 main(void) {\nstatic i32 helper(void) {\n"
    );
}
