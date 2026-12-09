use cytlus::{TargetProfile, compile_program, modules::InMemoryModuleSource};

fn compile(source: &str, extra: &[(&str, &str)]) -> Vec<cytlus::diagnostic::Diagnostic> {
    let mut files = InMemoryModuleSource::new();
    files.add_file("main.cyt", source);
    for &(path, text) in extra {
        files.add_file(path, text);
    }
    let mut observed = None;
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let diagnostics = match compile_program("main.cyt", &files, profile) {
            Ok(_) => vec![],
            Err(failure) => failure.diagnostics,
        };
        if let Some(expected) = &observed {
            assert_eq!(&diagnostics, expected);
        }
        observed = Some(diagnostics);
    }
    observed.unwrap()
}

fn accepts(source: &str) {
    assert_eq!(compile(source, &[]), vec![], "{source}");
}

fn rejects(source: &str, extra: &[(&str, &str)], message: &str, site: &str) {
    let diagnostics = compile(source, extra);
    assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
    assert_eq!(diagnostics[0].message, message, "{source}");
    let span = diagnostics[0].span;
    assert_eq!(&source[span.start..span.end], site);
}

#[test]
fn option_propagation_accepts_distinct_payloads_nested_generics_and_literals() {
    accepts(
        "import std;
        fn relay<T,U>(x:std.Option<T>,fallback:std.Option<U>)->std.Option<U> {
            let n=x?; return fallback;
        }
        fn normal(x:std.Option<i32>)->std.Option<bool> {
            let n=x?; return std.Option::<bool>::Some(n>0);
        }
        fn main() {
            relay::<str,bool>(std.Option::<str>::Some(\"value\"),std.Option::<bool>::None());
            let f=fn(x:std.Option<std.Option<i32>>)->std.Option<bool> {
                let n=x??; return std.Option::<bool>::Some(n>0);
            };
            f(std.Option::<std.Option<i32>>::Some(std.Option::<i32>::Some(1)));
            normal(std.Option::<i32>::None());
        }",
    );
}

#[test]
fn option_propagation_checks_family_and_own_body_even_when_unused() {
    for (input, output) in [
        ("Option<i32>", "Result<bool,u8>"),
        ("Result<i32,u8>", "Option<bool>"),
    ] {
        let source = format!(
            "import std; fn unused<T>(x:std.{input}, fallback:std.{output})->std.{output} {{x?; return fallback;}}"
        );
        rejects(
            &source,
            &[],
            "postfix `?` cannot propagate between bundled std.Option and std.Result",
            "?",
        );
    }
    rejects(
        "import std; fn unused<T>(x:std.Option<T>)->i32 {x?; return 0;}",
        &[],
        "postfix `?` requires the current function to return bundled std.Option",
        "?",
    );
    rejects(
        "import std; fn outer()->std.Option<i32> { let f=fn(x:std.Option<i32>)->i32{x?;return 0;}; return std.Option::<i32>::None();}",
        &[],
        "postfix `?` requires the current function to return bundled std.Option",
        "?",
    );
    accepts(
        "import std; fn outer()->i32 {let f=fn(x:std.Option<i32>)->std.Option<bool>{let n=x?;return std.Option::<bool>::Some(n>0);}; return 0;}",
    );
}

#[test]
fn option_propagation_rejects_lookalikes_and_nonstandard_destinations() {
    let source = "import std; fn f(x:std.Option<i32>)->std.Option<i32>{x?;return x;}";
    rejects(
        source,
        &[("std.cyt", "pub enum Option<T>{Some(T),None}")],
        "module name `std` is reserved and cannot be defined by local file `std.cyt`",
        "std",
    );
    rejects(
        "import fake; fn f(x:fake.Option<i32>)->fake.Option<i32>{x?;return x;}",
        &[("fake.cyt", "pub enum Option<T>{Some(T),None}")],
        "postfix `?` requires a bundled std.Result or std.Option operand",
        "?",
    );
    rejects(
        "import std; enum Option<T>{Some(T),None} fn f(x:Option<i32>)->std.Option<i32>{x?;return std.Option::<i32>::None();}",
        &[],
        "postfix `?` requires a bundled std.Result or std.Option operand",
        "?",
    );
    rejects(
        "import std; enum Option<T>{Some(T),None} fn f(x:std.Option<i32>)->Option<i32>{x?;return Option::<i32>::None();}",
        &[],
        "postfix `?` requires the current function to return bundled std.Option",
        "?",
    );
}

#[test]
fn option_propagation_preserves_cleanup_ban_and_result_only_errdefer() {
    for definition in [
        "fn f(x:std.Option<i32>)->std.Option<bool>{errdefer {} let n=x?;return std.Option::<bool>::Some(n>0);}",
        "fn unused<T>(x:std.Option<T>)->std.Option<bool>{errdefer {} x?;return std.Option::<bool>::None();}",
        "fn outer(){let f=fn(x:std.Option<i32>)->std.Option<bool>{errdefer {} x?;return std.Option::<bool>::None();};}",
    ] {
        let source = format!("import std; {definition}");
        rejects(
            &source,
            &[],
            "`errdefer` requires a direct bundled `std.Result` return type",
            "errdefer",
        );
    }
    for expression in [
        "std.Option::<i32>::Some(1)?;",
        "if false { std.Option::<i32>::Some(1)?; }",
    ] {
        let source = format!(
            "import std; fn f()->std.Option<bool>{{defer {{{expression}}} return std.Option::<bool>::None();}}"
        );
        rejects(
            &source,
            &[],
            "postfix `?` is not allowed inside `defer`",
            "?",
        );
    }
    accepts(
        "import std; fn f()->std.Option<bool>{defer {let g=fn(x:std.Option<i32>)->std.Option<bool>{let n=x?;return std.Option::<bool>::Some(n>0);};} return std.Option::<bool>::None();}",
    );
}

#[test]
fn result_destination_diagnostic_retains_the_existing_contract() {
    rejects(
        "import std; fn f(x:std.Result<i32,u8>)->i32{x?;return 0;}",
        &[],
        "postfix `?` requires the current function to return bundled std.Result",
        "?",
    );
}
