use super::*;
use crate::TargetProfile;
use crate::modules::{InMemoryModuleSource, load_program};

fn load(source: &str) -> LoadedProgram {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    load_program("main.cyt", &files).unwrap()
}

fn assert_adds_declarations(mut loaded: LoadedProgram) {
    let enums = loaded.program.enums.clone();
    let functions = loaded.program.functions.clone();
    add_input_declarations(&mut loaded);
    let io = loaded.bundled_io_module;
    let (original, added_enums) = loaded.program.enums.split_at(enums.len());
    assert_eq!(original, enums);
    let names: Vec<_> = added_enums.iter().map(|e| e.name.value.as_str()).collect();
    assert_eq!(names, ["ReadError", "ParseIntError"]);
    assert!(
        added_enums
            .iter()
            .all(|e| Some(e.module) == io && e.public.is_some())
    );
    let (original, added) = loaded.program.functions.split_at(functions.len());
    assert_eq!(original, functions);
    let names: Vec<_> = added.iter().map(|f| f.name.value.as_str()).collect();
    assert_eq!(names, &INPUT_NAMES[2..]);
    assert!(
        added
            .iter()
            .all(|f| Some(f.module) == io && f.public.is_some())
    );
}

#[test]
fn adds_declarations_for_each_declaration_and_body_reference() {
    for item in [
        "fn f() { let mut b: [u8; 2] = [0, 0]; io.read(&mut b); }",
        "fn f() { io.read_line(&mut b); }",
        "fn f() { io.parse_u64(&b); }",
        "fn f() { let p = io.parse_i8; }",
        "fn f(e: io.ReadError) {}",
        "fn f() -> io.ParseIntError { return g(); }",
        "fn f(x: i32) { match (x) { io.ReadError::LineTooLong() => {} } }",
        "fn f() { g::<Box<Pair<i32, io.ParseIntError>>>(); }",
        "enum E { A(io.ReadError) }",
        "struct S { e: io.ParseIntError }",
        "struct S { a: [i32; g::<io.ReadError>()] }",
        "const N: i32 = io.parse_i32(&B);",
        "extern \"C\" fn f() -> io.ReadError;",
        "trait T { fn f(p: Self) -> io.ReadError; }",
        "impl T for io.ParseIntError { fn f(p: Self) {} }",
        "fn f() { let g = fn(e: io.ReadError) -> i32 { return 0; }; }",
        "fn f() { defer { io.read(&mut b); } }",
    ] {
        assert_adds_declarations(load(&format!("import io; {item}")));
    }
}

#[test]
fn leaves_non_users_other_modules_and_local_io_unchanged() {
    let mut local = InMemoryModuleSource::new();
    local.add_file("main.cyt", "import io; fn f() { io.read(); }");
    local.add_file("io.cyt", "pub fn read() {}");
    let mut other = InMemoryModuleSource::new();
    other.add_file(
        "main.cyt",
        "import io; import other; fn f(e: other.ReadError) { other.read(); io.print(1); }",
    );
    other.add_file("other.cyt", "pub enum ReadError { Other } pub fn read() {}");
    for mut loaded in [
        load_program("main.cyt", &local).unwrap(),
        load_program("main.cyt", &other).unwrap(),
        load("import io; fn read() {} enum ReadError { Mine } fn f() { read(); io.print(1); }"),
        load("import io; fn f(x: io.Error) { io.printf(\"hi\"); io.sprintf(&mut b, \"x\"); }"),
        load("fn read() {} fn f() { read(); }"),
    ] {
        let before = loaded.program.clone();
        let sources = loaded.sources.clone();
        add_input_declarations(&mut loaded);
        assert_eq!(loaded.program, before);
        assert_eq!(loaded.sources, sources);
    }
}

#[test]
fn freestanding_programs_have_no_bundled_io() {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", "import io; fn f() { io.read(); }");
    files.add_file("io.cyt", "pub fn read() {}");
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let (mut loaded, _) =
            crate::iterator_syntax::resolve_modules("main.cyt", &files, profile).unwrap();
        assert_eq!(loaded.bundled_io_module, None);
        let before = loaded.program.clone();
        add_input_declarations(&mut loaded);
        assert_eq!(loaded.program, before);
    }
}

fn analyzed(source: &str) -> Result<(), Vec<crate::diagnostic::Diagnostic>> {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    let (mut loaded, std) = crate::modules::resolve_with_test_io(
        "main.cyt",
        &files,
        TargetProfile::Hosted,
        include_str!("../stdlib/io.cyt"),
    )
    .unwrap();
    let (checked, calls) = crate::attach_helpers(&mut loaded, std.unwrap());
    crate::validated::analyze_program_with_sources(
        &loaded.program,
        Some(checked),
        None,
        Some(&loaded.sources),
        Some(&calls),
    )
    .map(|_| ())
}

#[test]
fn input_signatures_accept_mutable_buffers_and_shared_parse_slices() {
    analyzed("import io; fn f() { let mut buf: [u8; 4] = [0,0,0,0]; io.read(&mut buf); io.read_line(&mut buf[1..3]); io.parse_u8(&buf[0..2]); }").unwrap();
    for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
        analyzed(&format!("import io; fn f(b: &[u8]) -> std.Result<{ty}, io.ParseIntError> {{ return io.parse_{ty}(&b); }}")).unwrap();
    }
    assert!(analyzed("import io; fn f(b: &[u8]) { io.read(&b); }").is_err());
}

#[test]
fn damaged_input_declarations_are_internal_errors() {
    for name in INPUT_NAMES {
        let mut files = InMemoryModuleSource::new();
        files.add_file("main.cyt", "import io; fn f(e: io.ReadError) {}");
        let (mut loaded, std) = crate::modules::resolve_with_test_io(
            "main.cyt",
            &files,
            TargetProfile::Hosted,
            include_str!("../stdlib/io.cyt"),
        )
        .unwrap();
        let (checked, calls) = crate::attach_helpers(&mut loaded, std.unwrap());
        if let Some(e) = loaded
            .program
            .enums
            .iter_mut()
            .find(|e| e.name.value == name)
        {
            e.public = None;
        } else {
            loaded
                .program
                .functions
                .iter_mut()
                .find(|f| f.name.value == name)
                .unwrap()
                .public = None;
        }
        let errors = crate::validated::analyze_program_with_sources(
            &loaded.program,
            Some(checked),
            None,
            Some(&loaded.sources),
            Some(&calls),
        )
        .unwrap_err();
        assert!(
            errors
                .iter()
                .any(|d| d.message == "internal error: inconsistent bundled io declarations"),
            "{name}: {errors:?}"
        );
    }
}

#[test]
fn input_runtime_sections_follow_reached_leaf() {
    for (call, expected) in [
        (
            "io.read(&mut b);",
            [true, false, true, false, false, false, false],
        ),
        (
            "io.read_line(&mut b);",
            [true, true, false, true, false, false, false],
        ),
        (
            "io.parse_i8(&b);",
            [false, false, false, false, true, true, false],
        ),
        (
            "io.parse_u64(&b);",
            [false, false, false, false, true, false, true],
        ),
    ] {
        let mut files = InMemoryModuleSource::new();
        files.add_file(
            "main.cyt",
            format!("import io; #[export] fn f() {{ let mut b: [u8; 1] = [0]; {call} }}"),
        );
        let (mut loaded, std) = crate::modules::resolve_with_test_io(
            "main.cyt",
            &files,
            TargetProfile::Hosted,
            include_str!("../stdlib/io.cyt"),
        )
        .unwrap();
        let (checked, calls) = crate::attach_helpers(&mut loaded, std.unwrap());
        let validated = crate::validated::analyze_program_with_sources(
            &loaded.program,
            Some(checked),
            None,
            Some(&loaded.sources),
            Some(&calls),
        )
        .unwrap();
        let needs = crate::reachability::KeepSet::compute(&validated).io_needs();
        assert_eq!(
            [
                needs.read_byte,
                needs.peek_byte,
                needs.read,
                needs.read_line,
                needs.parse_digits,
                needs.parse_signed,
                needs.parse_unsigned
            ],
            expected,
            "{call}"
        );
        assert!(!needs.write_bytes && !needs.flush);
    }
}

#[test]
fn float_declarations_are_injected_only_for_matching_references() {
    for reference in [
        "fn f(b: &[u8]) { io.parse_f32(&b); }",
        "fn f(b: &[u8]) { io.parse_f64(&b); }",
        "fn f(e: io.ParseFloatError) {}",
        "struct S { e: io.ParseFloatError }",
        "fn f() { let p = io.parse_f32; }",
    ] {
        let mut loaded = load(&format!("import io; {reference}"));
        let original = loaded.program.clone();
        add_input_declarations(&mut loaded);
        assert_eq!(
            &loaded.program.enums[..original.enums.len()],
            &original.enums
        );
        assert_eq!(
            &loaded.program.functions[..original.functions.len()],
            &original.functions
        );
        let enums: Vec<_> = loaded.program.enums[original.enums.len()..]
            .iter()
            .map(|e| e.name.value.as_str())
            .collect();
        assert_eq!(enums, ["ReadError", "ParseIntError", "ParseFloatError"]);
        let functions: Vec<_> = loaded.program.functions[original.functions.len()..]
            .iter()
            .map(|f| f.name.value.as_str())
            .collect();
        assert_eq!(&functions[..10], &INPUT_NAMES[2..]);
        assert_eq!(&functions[10..], ["parse_f32", "parse_f64"]);
        let io = loaded.bundled_io_module.unwrap();
        assert!(
            loaded.program.enums[original.enums.len()..]
                .iter()
                .all(|e| e.module == io && e.public.is_some())
        );
        assert!(
            loaded.program.functions[original.functions.len()..]
                .iter()
                .all(|f| f.module == io && f.public.is_some())
        );
    }
}

#[test]
fn float_injection_preserves_non_users_and_ordinary_loading() {
    for source in [
        "import io; fn f() { io.print(1); }",
        "import io; fn parse_f32() {} enum ParseFloatError { Mine } fn f() { parse_f32(); }",
        "fn parse_f64() {} fn f() { parse_f64(); }",
    ] {
        let mut loaded = load(source);
        let before = loaded.program.clone();
        let sources = loaded.sources.clone();
        add_input_declarations(&mut loaded);
        assert_eq!(loaded.program, before);
        assert_eq!(loaded.sources, sources);
    }
}
#[test]
fn float_injection_uses_bundled_identity_and_import_aliases() {
    let mut files = InMemoryModuleSource::new();
    files.add_file(
        "main.cyt",
        "import alias; fn f(e: alias.ParseFloatError) {}",
    );
    files.add_file("alias.cyt", "pub fn print() {}");
    let mut loaded = load_program("main.cyt", &files).unwrap();
    // The loader records module identity separately from each importing name.
    let alias = loaded
        .program
        .imports
        .iter()
        .find(|i| i.name.value == "alias")
        .unwrap()
        .target_module;
    loaded.bundled_io_module = Some(alias);
    add_input_declarations(&mut loaded);
    assert_eq!(
        loaded.program.enums.last().unwrap().name.value,
        "ParseFloatError"
    );
    assert_eq!(loaded.program.enums.last().unwrap().module, alias);

    files.add_file("main.cyt", "import io; fn f() { io.parse_f32(); }");
    files.add_file("io.cyt", "pub fn parse_f32() {}");
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let (mut loaded, _) =
            crate::iterator_syntax::resolve_modules("main.cyt", &files, profile).unwrap();
        assert!(loaded.bundled_io_module.is_none());
        let before = loaded.program.clone();
        let sources = loaded.sources.clone();
        add_input_declarations(&mut loaded);
        assert_eq!(loaded.program, before);
        assert_eq!(loaded.sources, sources);
    }
    let mut absent = InMemoryModuleSource::new();
    absent.add_file("main.cyt", "import io; fn f() { io.parse_f64(&b); }");
    assert!(
        crate::iterator_syntax::resolve_modules("main.cyt", &absent, TargetProfile::Freestanding)
            .is_err()
    );
}

type FloatPipelineResult = Result<
    (
        crate::ProgramWithHeader,
        crate::reachability::IoRuntimeNeeds,
        Vec<String>,
    ),
    Vec<crate::diagnostic::Diagnostic>,
>;

fn float_pipeline(
    source: &str,
    damage: impl FnOnce(&mut crate::ast::Program),
) -> FloatPipelineResult {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    files.add_file(
        "hidden.cyt",
        "import io; fn unused(b: &[u8]) { io.parse_f32(&b); io.parse_f64(&b); }",
    );
    let (mut loaded, std) = crate::modules::resolve_with_test_io(
        "main.cyt",
        &files,
        TargetProfile::Hosted,
        include_str!("../stdlib/io.cyt"),
    )
    .unwrap();
    let std = std.unwrap();
    std.omit_unused_functions(&mut loaded.program);
    add_input_declarations(&mut loaded);
    let checked = crate::checked_operations::attach(&mut loaded, std);
    let calls: crate::io_format::SharedFormats =
        crate::io_format::attach(&mut loaded, std, checked).into();
    damage(&mut loaded.program);
    let validated = crate::validated::analyze_program_with_sources(
        &loaded.program,
        Some(checked),
        None,
        Some(&loaded.sources),
        Some(&calls),
    )?;
    let leaves = (0..validated.function_count())
        .filter_map(|index| {
            validated
                .io_leaf(crate::types::FunctionId(index))
                .map(|leaf| format!("{leaf:?}"))
        })
        .collect();
    let keep = crate::reachability::KeepSet::compute(&validated);
    let needs = keep.io_needs();
    let mut generator = crate::codegen::CodeGenerator::new(&validated).with_keep_set(keep);
    assert!(generator.unlowered_io_leaf(calls.helper_module).is_none());
    let header = generator.generate_export_header();
    Ok((
        crate::ProgramWithHeader {
            c: generator.generate(),
            header,
        },
        needs,
        leaves,
    ))
}

#[test]
fn float_input_sections_replace_placeholder_bodies() {
    for (calls, f32_used, f64_used) in [
        ("io.parse_f32(&b);", true, false),
        ("io.parse_f64(&b);", false, true),
        ("io.parse_f32(&b); io.parse_f64(&b);", true, true),
        ("", false, false),
    ] {
        let source = format!(
            "import io; import hidden; #[export] fn f() {{ let b: [u8; 1] = [0]; {calls} }}"
        );
        let (output, needs, leaves) = float_pipeline(&source, |_| {}).unwrap();
        assert!(leaves.contains(&"ParseF32".to_owned()) && leaves.contains(&"ParseF64".to_owned()));
        assert_eq!(
            output
                .c
                .matches("static inline int cytlus_io_parse_float(")
                .count(),
            usize::from(f32_used || f64_used)
        );
        assert_eq!(
            output.c.matches("static int cytlus_io_parse_f32(").count(),
            usize::from(f32_used)
        );
        assert_eq!(
            output.c.matches("static int cytlus_io_parse_f64(").count(),
            usize::from(f64_used)
        );
        assert_eq!((needs.parse_f32, needs.parse_f64), (f32_used, f64_used));
        assert!(
            !needs.write_bytes
                && !needs.read_byte
                && !needs.parse_digits
                && !needs.f32_fmt
                && !needs.f64_fmt
        );
        assert!(
            !output.c.contains("CYTLUS_IO_PARSE_") && !output.c.contains("cytlus_io_float_digits")
        );
        assert!(!output.header.contains("cytlus_io_parse_"));
    }
}

#[test]
fn float_input_damaged_declarations_stop_generation() {
    for name in FLOAT_NAMES {
        for damage in ["private", "missing", "duplicate"] {
            let result = float_pipeline("import io; fn f(e: io.ParseFloatError) {}", |program| {
                if name == "ParseFloatError" {
                    let index = program
                        .enums
                        .iter()
                        .position(|e| e.name.value == name)
                        .unwrap();
                    match damage {
                        "private" => program.enums[index].public = None,
                        "missing" => {
                            program.enums.remove(index);
                        }
                        _ => program.enums.push(program.enums[index].clone()),
                    }
                } else {
                    let index = program
                        .functions
                        .iter()
                        .position(|f| f.name.value == name)
                        .unwrap();
                    match damage {
                        "private" => program.functions[index].public = None,
                        "missing" => {
                            program.functions.remove(index);
                        }
                        _ => {
                            let ty = name.strip_prefix("parse_").unwrap();
                            let source = format!(
                                "pub fn {name}(text: &[u8]) -> std.Result<{ty}, ParseFloatError> {{ text.len; return std.Result::<{ty}, ParseFloatError>::Err(ParseFloatError::Invalid()); }}"
                            );
                            let mut parser = Parser::new(Lexer::with_base(source, 1_000_000));
                            let mut duplicate = parser.parse_program().functions.remove(0);
                            assert!(parser.diagnostics.is_empty());
                            duplicate.module = program.functions[index].module;
                            program.functions.push(duplicate);
                        }
                    }
                }
            });
            assert_float_internal_error(result, &format!("{name}/{damage}"));
        }
    }
    for name in ["parse_f32", "parse_f64"] {
        for damage in [
            "success", "error", "result", "mutable", "arity", "generic", "export", "callback",
        ] {
            let result = float_pipeline("import io; fn f(e: io.ParseFloatError) {}", |program| {
                let index = program
                    .functions
                    .iter()
                    .position(|f| f.name.value == name)
                    .unwrap();
                let function = &mut program.functions[index];
                match damage {
                    "success" | "error" | "result" => {
                        let crate::types::TypeSyntax::Named {
                            name: result,
                            arguments,
                            ..
                        } = function.return_type.as_mut().unwrap()
                        else {
                            panic!()
                        };
                        if damage == "result" {
                            *result = "Option".into();
                            arguments.pop();
                        } else {
                            let position = usize::from(damage == "error");
                            let crate::types::TypeSyntax::Named { name: ty, .. } =
                                &mut arguments[position]
                            else {
                                panic!()
                            };
                            *ty = if damage == "error" {
                                "ParseIntError"
                            } else if name == "parse_f32" {
                                "f64"
                            } else {
                                "f32"
                            }
                            .into();
                        }
                    }
                    "mutable" => {
                        let crate::types::TypeSyntax::Reference { mut_span, .. } =
                            &mut function.params[0].param_type
                        else {
                            panic!()
                        };
                        *mut_span = Some(function.token.span);
                    }
                    "arity" => function.params.clear(),
                    "generic" => function.type_parameters.push(function.name.clone()),
                    "export" => function.export = Some(function.token.span),
                    _ => function.callback = Some(function.token.span),
                }
            });
            assert_float_internal_error(result, &format!("{name}/{damage}"));
        }
    }
    for damage in ["name", "order", "payload", "generic", "move"] {
        let result = float_pipeline("import io; fn f(e: io.ParseFloatError) {}", |program| {
            let payload = program
                .functions
                .iter()
                .find(|f| f.name.value == "parse_f32")
                .unwrap()
                .params[0]
                .param_type
                .clone();
            let e = program
                .enums
                .iter_mut()
                .find(|e| e.name.value == "ParseFloatError")
                .unwrap();
            match damage {
                "name" => e.variants[0].name.value = "Wrong".into(),
                "order" => e.variants.swap(0, 1),
                "payload" => e.variants[0].payload.push(payload),
                "generic" => e.type_parameters.push(e.name.clone()),
                _ => e.move_span = Some(e.token.span),
            }
        });
        assert_float_internal_error(result, damage);
    }
}

fn assert_float_internal_error(result: FloatPipelineResult, label: &str) {
    let errors = result.unwrap_err();
    assert!(
        errors
            .iter()
            .any(|d| d.message == "internal error: inconsistent bundled io declarations"),
        "{label}: {errors:?}"
    );
}

fn run_float_generated_c(c: &str, label: &str) {
    use std::process::Command;
    #[cfg(windows)]
    let base =
        std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join("AI-Temp/work");
    #[cfg(not(windows))]
    let base = std::env::temp_dir();
    let folder = base.join(format!("io-float-32-{}-{label}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let source = folder.join("generated.c");
    std::fs::write(
        &source,
        format!("{c}\nint main(void) {{ return probe(); }}\n"),
    )
    .unwrap();
    for compiler in ["gcc", "clang"] {
        let executable = folder.join(format!("{compiler}.exe"));
        let build = Command::new(compiler)
            .args([
                "-std=c99",
                "-O2",
                "-pedantic-errors",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .arg(&source)
            .arg("-o")
            .arg(&executable)
            .output()
            .unwrap();
        assert!(build.status.success(), "{compiler}: {build:?}\n{c}");
        let run = Command::new(&executable).output().unwrap();
        assert_eq!(run.status.code(), Some(0), "{label}: {run:?}");
        assert!(
            run.stdout.is_empty() && run.stderr.is_empty(),
            "{label}: {run:?}"
        );
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn float_input_generated_c_observes_success_and_both_errors() {
    for ty in ["f32", "f64"] {
        let source = format!(
            r#"import io;
#[export] fn probe() -> i32 {{
    let b: [u8; 5] = [120, 49, 46, 53, 121];
    let std.Result::Ok(value) = io.parse_{ty}(&b[1..4]) else {{ return 1; }};
    if value != 1.5{ty} {{ return 2; }}
    let invalid = io.parse_{ty}(&b);
    let invalid_code = match (invalid) {{
        std.Result::Err(io.ParseFloatError::Invalid()) => 0,
        _ => 3
    }};
    if invalid_code != 0 {{ return invalid_code; }}
    let range: [u8; 5] = [49, 101, 57, 57, 57];
    return match (io.parse_{ty}(&range)) {{
        std.Result::Err(io.ParseFloatError::OutOfRange()) => 0,
        _ => 4
    }};
}}"#
        );
        let output = public_float_output(&source);
        run_float_generated_c(&output.c, ty);
    }
}

#[test]
fn float_input_runtime_identifiers_are_all_collision_safe() {
    let names = [
        "cytlus_io_parse_float",
        "cytlus_io_parse_f32",
        "cytlus_io_parse_f64",
        "cytlus_io_parse_float_normalized",
        "cytlus_io_parse_float_space",
        "cytlus_io_parse_float_digit",
        "cytlus_io_parse_float_exponent",
        "cytlus_io_parse_float_normalize",
        "cytlus_io_parse_float_cache",
        "cytlus_io_parse_float_midpoint_value",
        "cytlus_io_parse_float_scale",
        "cytlus_io_parse_float_power",
        "cytlus_io_parse_float_midpoint",
        "cytlus_io_parse_float_compare",
    ];
    let declarations: String = names
        .iter()
        .map(|name| format!("fn {name}() {{}}\n"))
        .collect();
    let calls: String = names.iter().map(|name| format!("{name}(); ")).collect();
    let source = format!(
        "import io; {declarations} #[export] fn probe() -> i32 {{ {calls} let b: [u8; 1] = [49]; let std.Result::Ok(a) = io.parse_f32(&b) else {{ return 1; }}; let std.Result::Ok(wide) = io.parse_f64(&b) else {{ return 2; }}; if a != 1.0f32 || wide != 1.0f64 {{ return 3; }} return 0; }}"
    );
    let output = public_float_output(&source);
    for name in names {
        // Runtime identifiers are shortened to the 31 significant characters of C99 before
        // the disambiguating suffix is added.
        let runtime = &name[..name.len().min(29)];
        assert!(output.c.contains(&format!("{runtime}_")), "{name}");
    }
    run_float_generated_c(&output.c, "collisions");
}

#[test]
fn float_input_type_reference_needs_no_runtime() {
    let (output, needs, _) =
        float_pipeline("import io; fn f(e: io.ParseFloatError) {}", |_| {}).unwrap();
    assert_eq!(needs, crate::reachability::IoRuntimeNeeds::default());
    assert!(!output.c.contains("cytlus_io_parse_float"));
}

#[test]
fn float_input_runtime_entrypoints_avoid_external_names() {
    let source = r#"import io;
extern "C" fn cytlus_io_parse_float();
extern "C" fn cytlus_io_parse_f32();
extern "C" fn cytlus_io_parse_f64();
#[export] fn probe() -> i32 {
    let b: [u8; 1] = [49];
    let std.Result::Ok(a) = io.parse_f32(&b) else { return 1; };
    let std.Result::Ok(wide) = io.parse_f64(&b) else { return 2; };
    if a != 1.0f32 || wide != 1.0f64 { return 3; }
    return 0;
}"#;
    let output = public_float_output(source);
    for name in [
        "cytlus_io_parse_float",
        "cytlus_io_parse_f32",
        "cytlus_io_parse_f64",
    ] {
        assert!(output.c.contains(&format!("{name}_")));
    }
    run_float_generated_c(&output.c, "extern");
}

fn public_float_output(source: &str) -> crate::ProgramWithHeader {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    files.add_file(
        "hidden.cyt",
        "import io; fn unused(b: &[u8]) { io.parse_f32(&b); io.parse_f64(&b); }",
    );
    crate::compile_program_with_header("main.cyt", &files, TargetProfile::Hosted).unwrap()
}

#[test]
fn public_float_path_generates_only_reached_widths() {
    for (calls, narrow, wide) in [
        ("io.parse_f32(&b);", true, false),
        ("io.parse_f64(&b);", false, true),
        ("io.parse_f32(&b); io.parse_f64(&b);", true, true),
        ("", false, false),
    ] {
        let output = public_float_output(&format!(
            "import io; #[export] fn probe() -> i32 {{ let b: [u8; 1] = [49]; {calls} return b[0] as i32 - 49; }}"
        ));
        assert_eq!(
            output
                .c
                .matches("static inline int cytlus_io_parse_float(")
                .count(),
            usize::from(narrow || wide)
        );
        assert_eq!(
            output.c.matches("static int cytlus_io_parse_f32(").count(),
            usize::from(narrow)
        );
        assert_eq!(
            output.c.matches("static int cytlus_io_parse_f64(").count(),
            usize::from(wide)
        );
        assert!(!output.header.contains("cytlus_io_parse_"));
        if narrow || wide {
            assert!(
                output.c.find("#include <stdint.h>").unwrap()
                    < output
                        .c
                        .find("static inline int cytlus_io_parse_float(")
                        .unwrap()
            );
        }
        run_float_generated_c(&output.c, &format!("public-{narrow}-{wide}"));
    }
}

#[test]
fn public_float_type_and_unreached_calls_have_no_runtime() {
    for source in [
        "import io; fn f(e: io.ParseFloatError) {}",
        "import io; import hidden; #[export] fn probe() -> i32 { return 0; }",
    ] {
        let output = public_float_output(source);
        assert!(!output.c.contains("cytlus_io_parse_float"));
        assert!(!output.header.contains("cytlus_io_parse_"));
    }
}

#[test]
fn public_float_arguments_use_normal_type_diagnostics() {
    for name in ["parse_f32", "parse_f64"] {
        let mut files = InMemoryModuleSource::new();
        files.add_file("main.cyt", format!("import io; fn f() {{ io.{name}(1); }}"));
        let failure =
            crate::compile_program("main.cyt", &files, TargetProfile::Hosted).unwrap_err();
        assert!(!failure.diagnostics.is_empty());
        assert!(
            failure
                .diagnostics
                .iter()
                .all(|d| !d.message.contains("internal error")
                    && !d.message.contains("undefined function"))
        );
    }
}

#[test]
fn public_float_respects_local_io_and_freestanding() {
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let mut files = InMemoryModuleSource::new();
        files.add_file(
            "main.cyt",
            "import io; #[export] fn probe() -> i32 { return io.parse_f32(); }",
        );
        files.add_file("io.cyt", "pub fn parse_f32() -> i32 { return 0; }");
        let output = crate::compile_program_with_header("main.cyt", &files, profile).unwrap();
        assert!(!output.c.contains("cytlus_io_parse_float"));
    }
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", "import io; fn f() {}");
    assert!(crate::compile_program("main.cyt", &files, TargetProfile::Freestanding).is_err());
}
