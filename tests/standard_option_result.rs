use cytlus::diagnostic::Span;
use cytlus::modules::{InMemoryModuleSource, ModuleSource};
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

const USE_STANDARD_OPTION: &str = r"
import std;
fn main() -> i32 {
    let value = std.Option::<i32>::Some(42);
    return match(value) { std.Option::Some(n) => n, std.Option::None() => 1 };
}
";

#[test]
fn std_is_available_without_a_local_file() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", USE_STANDARD_OPTION);
    compile_program("main.cyt", &sources, TargetProfile::Hosted)
        .expect("the standard module must be available without an on-disk provider");
}

#[test]
fn an_exact_local_std_file_supplies_its_own_variants() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("std.cyt", "pub enum Option<T> { Missing, Value(T) }");
    sources.add_file(
        "main.cyt",
        r"
import std;
fn main() -> i32 {
    let value = std.Option::<i32>::Value(42);
    return match(value) { std.Option::Value(n) => n, std.Option::Missing() => 1 };
}
",
    );
    let failure = compile_program("main.cyt", &sources, TargetProfile::Hosted)
        .expect_err("local std.cyt is reserved and cannot shadow bundled std");
    assert_eq!(failure.diagnostics.len(), 1, "{:?}", failure.diagnostics);
    assert_eq!(
        failure.diagnostics[0].message,
        "module name `std` is reserved and cannot be defined by local file `std.cyt`"
    );
}

#[test]
fn a_case_folded_root_can_import_the_bundled_std() {
    struct CaseFoldedRoot;

    impl ModuleSource for CaseFoldedRoot {
        fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
            assert_eq!((dir, file_name), ("", "std.cyt"));
            Ok(USE_STANDARD_OPTION.to_owned())
        }

        fn exists_exact(&self, dir: &str, file_name: &str) -> bool {
            assert_eq!((dir, file_name), ("", "std.cyt"));
            false
        }
    }

    compile_program("std.cyt", &CaseFoldedRoot, TargetProfile::Hosted)
        .expect("an on-disk Std.cyt read as std.cyt is distinct from the bundled module");
}

#[test]
fn an_unreadable_local_std_file_does_not_select_the_bundled_module() {
    struct UnreadableStd;

    impl ModuleSource for UnreadableStd {
        fn read(&self, _dir: &str, file_name: &str) -> Result<String, String> {
            match file_name {
                "main.cyt" => Ok(USE_STANDARD_OPTION.to_owned()),
                "std.cyt" => Err("access denied".to_owned()),
                _ => panic!("unexpected file {file_name}"),
            }
        }

        fn exists_exact(&self, _dir: &str, _file_name: &str) -> bool {
            true
        }
    }

    let failure = compile_program("main.cyt", &UnreadableStd, TargetProfile::Hosted)
        .expect_err("reserved local std.cyt entry must fail without fallback");
    assert_eq!(failure.diagnostics.len(), 1);
    let diagnostic = &failure.diagnostics[0];
    assert_eq!(
        diagnostic.message,
        "module name `std` is reserved and cannot be defined by local file `std.cyt`"
    );
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(file.display_path, "main.cyt");
    assert_eq!(span, Span::new(8, 11));
}

#[test]
fn failed_lookups_are_reported_for_std_and_ordinary_imports() {
    struct UnlistableDirectory;

    impl ModuleSource for UnlistableDirectory {
        fn read(&self, dir: &str, file_name: &str) -> Result<String, String> {
            assert_eq!((dir, file_name), ("work", "main.cyt"));
            Ok("import std;\nimport helper;\nfn main() -> i32 { return 42; }".to_owned())
        }

        fn exists_exact(&self, _dir: &str, file_name: &str) -> bool {
            file_name == "main.cyt"
        }

        fn try_exists_exact(&self, dir: &str, file_name: &str) -> Result<bool, String> {
            assert_eq!(dir, "work");
            assert!(matches!(file_name, "std.cyt" | "helper.cyt"));
            Err("directory listing failed".to_owned())
        }
    }

    let source = &UnlistableDirectory;
    let failure = compile_program("work/main.cyt", &source, TargetProfile::Hosted)
        .expect_err("lookup errors must remain diagnostics");
    let expected = [("std", Span::new(7, 10)), ("helper", Span::new(19, 25))];
    assert_eq!(failure.diagnostics.len(), expected.len());
    for (diagnostic, (name, span)) in failure.diagnostics.iter().zip(expected) {
        assert_eq!(
            diagnostic.message,
            format!("could not inspect module file `work/{name}.cyt`: directory listing failed")
        );
        let (file, local_span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "work/main.cyt");
        assert_eq!(local_span, span);
    }
}

#[test]
fn a_missing_std_root_is_not_replaced_by_the_bundled_module() {
    let failure = compile_program(
        "work/std.cyt",
        &InMemoryModuleSource::new(),
        TargetProfile::Hosted,
    )
    .expect_err("the bundled module is supplied only to imports");
    assert_eq!(failure.diagnostics.len(), 1);
    assert!(
        failure.diagnostics[0]
            .message
            .starts_with("could not read module file `work/std.cyt`:")
    );
}

#[test]
fn the_single_source_api_also_provides_std() {
    compile(CompileInput {
        source_name: "isolated/main.cyt",
        source: USE_STANDARD_OPTION,
    })
    .expect("the single-source API must use the same standard declarations");
}

#[test]
fn two_importers_share_the_same_standard_types_across_a_function_call() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        r"
import maker;
import std;
fn consume(x: std.Result<std.Option<i32>, bool>) -> i32 {
    return match(x) {
        std.Result::Ok(option) => match(option) { std.Option::Some(n) => n, std.Option::None() => 0 },
        std.Result::Err(_) => 1
    };
}
fn main() -> i32 { return consume(maker.value()); }
",
    );
    sources.add_file(
        "maker.cyt",
        r"
import std;
pub fn value() -> std.Result<std.Option<i32>, bool> {
    return std.Result::<std.Option<i32>, bool>::Ok(std.Option::<i32>::Some(42));
}
",
    );
    compile_program("main.cyt", &sources, TargetProfile::Hosted)
        .expect("the two importers must agree on the declaration and the concrete type");
}

#[test]
fn the_root_uses_std_without_importing_it_beside_a_dependency_that_does() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", "import maker; fn take(x: std.Option<i32>) {}");
    sources.add_file(
        "maker.cyt",
        "import std; pub fn answer() -> i32 { return 42; }",
    );
    compile_program("main.cyt", &sources, TargetProfile::Hosted)
        .expect("every module sees the bundled std without its own import");
}

#[test]
fn standard_declarations_leave_their_unqualified_names_available() {
    let source = r"
import std;
enum Option<T> { OwnValue(T) }
enum Result<T, E> { OwnSuccess(T), OwnFailure(E) }
fn Some() -> i32 { return 1; }
fn None() -> i32 { return 2; }
fn Ok() -> i32 { return 3; }
fn Err() -> i32 { return 4; }
fn main() -> i32 {
    let value = std.Option::<i32>::Some(32);
    let own = Option::<i32>::OwnValue(9);
    let status = Result::<i32, bool>::OwnSuccess(5);
    let reward = match(value) { std.Option::Some(n) => n, std.Option::None() => 0 };
    let extra = match(own) { Option::OwnValue(n) => n };
    return match(status) { Result::OwnSuccess(n) => n + reward + extra, Result::OwnFailure(_) => 0 }
        + Some() + None() + Ok() + Err();
}
";
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .expect("importing std must not reserve names in the importer's scope");
}

#[test]
fn importing_std_without_using_any_types_does_not_change_the_generated_c() {
    let c = |source| {
        compile(CompileInput {
            source_name: "main.cyt",
            source,
        })
        .expect("test source must compile")
    };
    assert_eq!(
        c("import std; fn main() -> i32 { return 42; }"),
        c("fn main() -> i32 { return 42; }")
    );
}

#[test]
fn invalid_standard_enum_values_report_the_violation_in_the_user_source() {
    let cases = [
        (
            "type argument count",
            "fn take(x: std.Result<i32>) {}",
            "expected 2 type arguments",
            "std.Result<i32>",
        ),
        (
            "type argument order",
            "fn take(x: std.Result<i32, bool>) {} fn main() { take(std.Result::<bool, i32>::Ok(true)); }",
            "found `std.Result<bool, i32>`",
            "std.Result::<bool, i32>",
        ),
        (
            "payload count",
            "fn main() { let x = std.Option::<i32>::Some(); }",
            "takes 1 argument(s) but 0 were supplied",
            "Some()",
        ),
        (
            "payload type",
            "fn main() { let x = std.Option::<i32>::Some(true); }",
            "expected `i32`, found `bool`",
            "true",
        ),
        (
            "pattern declaration",
            "enum Option<T> { Some(T), None } fn take(x: std.Option<i32>) { match(x) { Option::Some(_) => {}, _ => {} } }",
            "expected enum `std.Option<i32>`",
            "Option::Some",
        ),
        (
            "missing pattern",
            "fn main() -> i32 { return match(std.Option::<i32>::None()) { std.Option::Some(n) => n }; }",
            "missing variant(s): None",
            "match(",
        ),
        (
            "move classification includes the unselected payload",
            "#[move] struct Owned { n: i32 } fn consume(x: std.Option<Owned>) {} fn main() { let x = std.Option::<Owned>::None(); consume(x); consume(x); }",
            "use of moved value",
            "x);",
        ),
        (
            "observed move payload",
            "#[move] struct Owned { n: i32 } fn read(x: &std.Result<Owned, i32>) -> i32 { return match(x) { std.Result::Ok(item) => item.n, std.Result::Err(n) => n }; }",
            "cannot bind a move payload",
            "item)",
        ),
        (
            "extern ABI",
            "extern \"C\" fn send(x: std.Option<i32>);",
            "generic types cannot be used in extern",
            "std.Option<i32>",
        ),
        (
            "export ABI",
            "#[export] fn receive() -> std.Result<i32, bool> { return std.Result::<i32, bool>::Ok(42); }",
            "generic types cannot be used in export",
            "std.Result<i32, bool>",
        ),
    ];

    for (label, body, reason, marker) in cases {
        let source = format!("import std;\n{body}");
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", &source);
        let failure =
            compile_program("main.cyt", &sources, TargetProfile::Hosted).expect_err(label);
        let diagnostic = failure
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.message.contains(reason))
            .unwrap_or_else(|| panic!("{label}: {reason:?} missing in {:?}", failure.diagnostics));
        let (file, span) = failure.sources.locate(diagnostic.span);
        assert_eq!(file.display_path, "main.cyt", "{label}");
        assert_eq!(span.start, source.rfind(marker).unwrap(), "{label}");
    }
}
