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
            format!("import io; fn f() {{ let mut b: [u8; 1] = [0]; {call} }}"),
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
        add_input_declarations_with_float(&mut loaded);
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
        add_input_declarations_with_float(&mut loaded);
        assert_eq!(loaded.program, before);
        assert_eq!(loaded.sources, sources);
    }
    let mut loaded =
        load("import io; fn f(e: io.ParseFloatError) { io.parse_f32(&b); io.parse_f64(&b); }");
    let before = loaded.program.clone();
    add_input_declarations(&mut loaded);
    assert_eq!(loaded.program, before);
    for name in ["parse_f32", "parse_f64"] {
        assert!(analyzed(&format!("import io; fn f(b: &[u8]) {{ io.{name}(&b); }}")).is_err());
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
    add_input_declarations_with_float(&mut loaded);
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
        add_input_declarations_with_float(&mut loaded);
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
