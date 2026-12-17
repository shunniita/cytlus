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
