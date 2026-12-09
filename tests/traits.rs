use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, ProgramFailure, TargetProfile, compile, compile_program};

fn accepted_c(source: &str) -> String {
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("{source}\n{failure:?}"))
}

fn compile_modules(root: &str, support: &str) -> Result<String, ProgramFailure> {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file("main.cyt", root);
    sources.add_file("support.cyt", support);
    compile_program("main.cyt", &sources, TargetProfile::Hosted)
}

fn run_c(c_code: &str, expected_code: i32) {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("traits_e2e");
    std::fs::create_dir_all(&dir).unwrap();
    static TEST_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = TEST_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let c_path = dir.join(format!("test_{id}.c"));
    std::fs::write(
        &c_path,
        format!("{c_code}\n{}", include_str!("traits/matrix/handler.c")),
    )
    .unwrap();

    for compiler in ["gcc", "clang"] {
        let exe_path = dir.join(format!("test_{id}_{compiler}.exe"));
        let build = std::process::Command::new(compiler)
            .args([
                "-std=c99",
                "-pedantic-errors",
                "-Werror=implicit-function-declaration",
                "-Werror=unused-function",
                "-Werror=parentheses",
                "-Werror=unused-label",
                "-Wall",
                "-Wextra",
                "-Werror",
            ])
            .arg(&c_path)
            .arg("-o")
            .arg(&exe_path)
            .output()
            .unwrap_or_else(|e| panic!("failed to run {compiler}: {e}"));
        assert!(
            build.status.success(),
            "{compiler} failed:\nstdout:\n{}\nstderr:\n{}\nC code:\n{c_code}",
            String::from_utf8_lossy(&build.stdout),
            String::from_utf8_lossy(&build.stderr),
        );
        let run = std::process::Command::new(&exe_path)
            .output()
            .unwrap_or_else(|e| panic!("failed to execute {exe_path:?}: {e}"));
        assert_eq!(
            run.status.code(),
            Some(expected_code),
            "execution failed for {compiler}: status={:?}, stderr={}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        );
    }
}

fn rejects(source: &str, message: &str, site: &str) {
    let diagnostics = compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .unwrap_err()
    .diagnostics;
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.message, message);
    assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], site);
}

#[test]
fn requirements_introduction_exits_42_via_direct_calls() {
    let c = accepted_c(include_str!("traits/matrix/introduction.cyt"));
    assert!(!c.contains("(*"), "{c}");
    for name in ["cytlus_impl_fn_1", "cytlus_impl_fn_2"] {
        assert!(
            c.lines()
                .filter(|line| line.starts_with(' '))
                .any(|line| line.contains(&format!("{name}("))),
            "missing direct call to {name}:\n{c}"
        );
    }
    run_c(&c, 42);
}

#[test]
fn impls_can_take_move_structs_by_value() {
    run_c(&accepted_c(include_str!("traits/matrix/move.cyt")), 17);
}

#[test]
fn an_impl_can_call_another_trait_function() {
    run_c(
        &accepted_c(include_str!("traits/matrix/impl_calls_trait.cyt")),
        21,
    );
}

#[test]
fn an_impl_can_call_a_trait_named_self() {
    let c = accepted_c(concat!(
        "impl Self for i32 { fn get() -> i32 { return 41; } } ",
        "impl Self for bool { fn get() -> i32 { return Self::<i32>::get() + 1; } } ",
        "trait Self { fn get() -> i32; } ",
        "fn main() -> i32 { return Self::<bool>::get(); }",
    ));
    run_c(&c, 42);
}

#[test]
fn explicit_type_arguments_do_not_expose_a_module_type_named_self_inside_an_impl() {
    rejects(
        concat!(
            "enum Self<T> { Value(T) } struct Item {} ",
            "impl Item { fn test(value: Self) { Self::<i32>::Value(1); } }",
        ),
        "`Self` can only be used as a type here",
        "Self",
    );
}

#[test]
fn a_trait_named_self_in_another_module_requires_qualification() {
    let root = concat!(
        "import support; trait Local { fn get() -> i32; } ",
        "impl Local for bool { fn get() -> i32 { return Self::<i32>::get(); } }",
    );
    let failure = compile_modules(root, "pub trait Self { fn get() -> i32; }").unwrap_err();
    let [diagnostic] = failure.diagnostics.as_slice() else {
        panic!("{:?}", failure.diagnostics);
    };
    assert_eq!(diagnostic.message, "`Self` can only be used as a type here");
    assert_eq!(&root[diagnostic.span.start..diagnostic.span.end], "Self");
}

#[test]
fn a_bound_is_resolved_even_without_an_impl() {
    let c = accepted_c("fn identity<T: Score>(value: T) -> T { return value; } trait Score {}");
    assert!(!c.contains("cytlus_generic_fn_"), "{c}");
    rejects(
        "fn identity<T: Score>(value: T) -> T { return value; }",
        "undefined trait `Score`",
        "Score",
    );
}

#[test]
fn trait_declarations_preserve_type_errors_in_ordinary_and_generic_functions() {
    rejects(
        "trait Score {} fn f() -> i32 { return true; }",
        "expected `i32`, found `bool`",
        "true",
    );
    rejects(
        "trait Score {} fn f<T: Score>() -> i32 { return true; }",
        "expected `i32`, found `bool`",
        "true",
    );
}

#[test]
fn an_impl_without_a_trait_declaration_reports_the_unknown_trait() {
    rejects("impl Score for i32 {}", "undefined trait `Score`", "Score");
}

#[test]
fn a_call_in_the_root_uses_the_imported_implementation() {
    let c = compile_modules(
        "import support; fn main() -> i32 { return support.Score::<i32>::score(1); }",
        "pub trait Score { fn score(value: Self) -> i32; } impl Score for i32 { fn score(value: Self) -> i32 { return value; } }",
    )
    .unwrap();
    run_c(&c, 1);
}

#[test]
fn a_trait_call_in_a_const_initializer_gets_the_existing_const_diagnostic() {
    rejects(
        concat!(
            "trait Score { fn score(x: Self) -> Self; } ",
            "impl Score for i32 { fn score(x: Self) -> Self { return x; } } ",
            "const VALUE: i32 = Score::<i32>::score(1);",
        ),
        "constant expressions require a direct const function call",
        "Score::<i32>::score",
    );
}

#[test]
fn self_cannot_be_nested_or_returned_by_reference_in_trait_signatures() {
    for ty in [
        "[Self; 2]",
        "Box<Self>",
        "std.Option<Self>",
        "Self<i32>",
        "&&Self",
    ] {
        rejects(
            &format!("trait Score {{ fn score(value: {ty}); }}"),
            "`Self` is only allowed as `Self`, `&Self` or `&mut Self` in a trait signature, and only `Self` in a return type",
            ty,
        );
    }
    rejects(
        "trait Score { fn score() -> &Self; }",
        "`Self` is only allowed as `Self`, `&Self` or `&mut Self` in a trait signature, and only `Self` in a return type",
        "&Self",
    );
}

#[test]
fn trait_names_share_the_top_level_namespace() {
    for declaration in [
        "struct Score {}",
        "struct Score<T> {}",
        "enum Score { Empty }",
        "fn Score() {}",
        "extern \"C\" fn Score();",
        "trait Score {}",
    ] {
        let source = format!("{declaration} trait Score {{}}");
        rejects(&source, "duplicate trait declaration `Score`", "Score");
    }
}

#[test]
fn duplicate_signature_and_parameter_names_are_rejected() {
    rejects(
        "trait Score { fn score(); fn score(value: Self); }",
        "duplicate trait signature declaration `score`",
        "score",
    );
    rejects(
        "trait Score { fn score(value: Self, value: i32); }",
        "duplicate parameter declaration `value`",
        "value",
    );
}

#[test]
fn public_trait_signatures_cannot_expose_private_types() {
    for (source, site) in [
        (
            "struct Hidden {} pub trait Score { fn score(value: &Hidden); }",
            "&Hidden",
        ),
        (
            "enum Hidden { Empty } pub trait Score { fn score() -> Hidden; }",
            "Hidden",
        ),
        (
            "pub struct Box<T> {} struct Hidden {} pub trait Score { fn score() -> Box<Hidden>; }",
            "Box<Hidden>",
        ),
    ] {
        let kind = if source.starts_with("enum") {
            "enum"
        } else {
            "struct"
        };
        rejects(
            source,
            &format!("{kind} `Hidden` is not public and cannot be used in a public declaration"),
            site,
        );
    }
}

#[test]
fn impl_headers_require_a_resolved_concrete_type() {
    for ty in ["(i32, bool)", "Unit", "str", "&i32", "fn(i32) -> i32"] {
        rejects(
            &format!("trait Score {{}} impl Score for {ty} {{}}"),
            "impl requires a concrete implementation type",
            ty,
        );
    }
    rejects(
        "trait Score {} impl Score for Missing {}",
        "undefined type name `Missing`",
        "Missing",
    );
    rejects(
        "trait Score {} #[move] struct Owned {} impl Score for [Owned; 1] {}",
        "array element types cannot contain move types",
        "[Owned; 1]",
    );
}

#[test]
fn an_unresolved_impl_header_is_reported_only_at_the_header() {
    for prefix in ["", "struct Box<T> {} "] {
        rejects(
            &format!(
                "{prefix}trait A {{ fn f(x: Self); }} impl A for Missing {{ fn f(x: Self) {{ let y: Self = x; }} }}"
            ),
            "undefined type name `Missing`",
            "Missing",
        );
    }
    rejects(
        "struct Box<T> {} trait A { fn f(x: Self); } impl A for Box<Missing> { fn f(x: Self) {} }",
        "undefined type name `Missing`",
        "Missing",
    );
}

#[test]
fn impl_headers_require_a_trait() {
    for declaration in ["struct Score {}", "struct Score<T> {}", "fn Score() {}"] {
        rejects(
            &format!("{declaration} impl Score for i32 {{}}"),
            "`Score` is not a trait",
            "Score",
        );
    }
    rejects(
        "impl missing.Score for i32 {}",
        "unknown module `missing`",
        "missing",
    );
}

#[test]
fn impls_must_supply_each_required_function() {
    rejects(
        "trait Score { fn score(); } impl Score for i32 {}",
        "impl is missing function `score`",
        "impl Score for i32",
    );
    rejects(
        "trait Score {} impl Score for i32 { fn extra() {} }",
        "impl function `extra` is not declared by the trait",
        "extra",
    );
    rejects(
        "trait Score { fn score(); } impl Score for i32 { fn score() {} fn score() {} }",
        "duplicate impl function `score`",
        "score",
    );
}

#[test]
fn impl_signatures_check_arity_types_and_reference_access() {
    for implementation in [
        "fn score() -> i32 { return 0; }",
        "fn score(value: bool) -> i32 { return 0; }",
        "fn score(value: i32) -> bool { return true; }",
        "fn score(value: &i32) -> i32 { return 0; }",
    ] {
        rejects(
            &format!(
                "trait Score {{ fn score(x: Self) -> Self; }} impl Score for i32 {{ {implementation} }}"
            ),
            "impl function `score` does not match the trait signature",
            "score",
        );
    }
    rejects(
        "trait Score { fn score(x: &mut Self); } impl Score for i32 { fn score(value: &Self) {} }",
        "impl function `score` does not match the trait signature",
        "score",
    );
}

#[test]
fn a_duplicate_impl_points_to_the_first_header() {
    rejects(
        "trait Score {} impl Score for [i32; 1] {} impl Score for [i32; 0 + 1] {}",
        "duplicate impl for trait `Score` (first impl starts at byte 15)",
        "impl Score for [i32; 0 + 1]",
    );
}

#[test]
fn impl_function_names_are_local_to_the_impl() {
    rejects(
        "trait Score { fn score(x: Self) -> i32; } impl Score for i32 { fn score(x: i32) -> i32 { return x; } } fn main() -> i32 { return score(1); }",
        "undefined function `score`",
        "score",
    );
    accepted_c(
        "trait Score { fn score(x: Self) -> i32; } struct Item {} struct score {} impl Score for Item { fn score(value: Self) -> i32 { return 0; } }",
    );
    let c = accepted_c(concat!(
        "trait Score { fn score(x: Self) -> i32; } ",
        "impl Score for i32 { fn score(value: Self) -> i32 { return value; } } ",
        "impl Score for bool { fn score(value: Self) -> i32 { return 0; } } ",
        "fn score(value: bool) -> i32 { if value { return 1; } return 0; } ",
        "fn main() -> i32 { return score(true); }",
    ));
    assert!(!c.contains("cytlus_impl_fn_"), "{c}");
    run_c(&c, 1);
    accepted_c(concat!(
        "trait Score { fn abcdefghijklmnopqrstuvwxyzabcde_suffix(); } ",
        "impl Score for i32 { fn abcdefghijklmnopqrstuvwxyzabcde_suffix() {} } ",
        "extern \"C\" fn abcdefghijklmnopqrstuvwxyzabcde(); ",
        "const VALUE: i32 = 1;",
    ));
    accepted_c(
        "trait Score { fn score(); } const score: i32 = 1; impl Score for i32 { fn score() {} }",
    );
}

#[test]
fn uncalled_impl_bodies_are_type_checked() {
    for prefix in ["", "fn identity<T>(value: T) -> T { return value; } "] {
        rejects(
            &format!(
                "{prefix}trait Score {{ fn score() -> i32; }} impl Score for i32 {{ fn score() -> i32 {{ return true; }} }}"
            ),
            "expected `i32`, found `bool`",
            "true",
        );
    }
}

#[test]
fn self_in_an_impl_denotes_the_implementing_type_even_with_a_struct_named_self() {
    accepted_c(concat!(
        "struct Self { hidden: bool } ",
        "trait Score { fn score(value: Self) -> Self; fn read(value: &Self); fn change(value: &mut Self); } ",
        "impl Score for i32 { ",
        "fn score(x: Self) -> Self { let xs: [Self; 1] = [x]; return xs[0]; } ",
        "fn read(x: &Self) {} fn change(x: &mut Self) {} }",
    ));
}

#[test]
fn a_root_impl_main_can_coexist_with_the_entry_point() {
    let c = accepted_c(include_str!("traits/matrix/impl_main.cyt"));
    assert!(!c.contains("987654321"), "{c}");
    let impl_definitions = c
        .lines()
        .filter(|line| {
            !line.starts_with(' ') && line.contains("cytlus_impl_fn_") && line.ends_with(" {")
        })
        .count();
    assert_eq!(impl_definitions, 1, "{c}");
    run_c(&c, 23);
}

fn rejects_modules(root: &str, support: &str, file_name: &str, message: &str, site: &str) {
    let failure = compile_modules(root, support).unwrap_err();
    assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
    let diagnostic = &failure.diagnostics[0];
    let (file, span) = failure.sources.locate(diagnostic.span);
    assert_eq!(diagnostic.message, message);
    assert_eq!(file.display_path, file_name);
    assert_eq!(&file.source[span.start..span.end], site);
}

#[test]
fn a_trait_name_cannot_shadow_an_import_in_its_module() {
    let root = "import support; trait support {} fn main() {}";
    let failure = compile_modules(root, "fn helper() {}").unwrap_err();
    let [diagnostic] = failure.diagnostics.as_slice() else {
        panic!("{failure:?}");
    };
    assert_eq!(
        diagnostic.message,
        "trait name `support` conflicts with imported module `support`",
    );
    let (file, span) = failure.sources.locate(diagnostic.span);
    let start = root.rfind("support").unwrap();
    assert_eq!(file.display_path, "main.cyt");
    assert_eq!(span.start..span.end, start..start + "support".len());
}

#[test]
fn impls_can_live_with_the_trait_or_with_the_outermost_type() {
    compile_modules(
        "import support; trait Score { fn main(value: support.Item); } impl Score for support.Item { fn main(x: Self) {} }",
        "pub struct Item {}",
    )
    .unwrap();
    compile_modules(
        "import support; struct Item<T> {} impl support.Score for [[Item<i32>; 1]; 2] { fn support(x: Self) {} }",
        "pub trait Score { fn support(value: Self); }",
    )
    .unwrap();
    let c = compile_modules(
        "import support; fn main() -> i32 { return 0; }",
        "trait Score { fn main(x: Self); } impl Score for i32 { fn main(x: Self) {} }",
    )
    .unwrap();
    assert!(!c.contains("cytlus_impl_fn_"), "{c}");
}

#[test]
fn the_trait_module_resolves_its_own_signature_types() {
    compile_modules(
        "import support; struct Item {} impl support.Score for Item { fn score(x: support.Result) {} }",
        "pub struct Result {} pub trait Score { fn score(x: Result); }",
    )
    .unwrap();
}

#[test]
fn an_impl_cannot_name_a_private_trait_from_an_import() {
    rejects_modules(
        "import support; struct Item {} impl support.Score for Item {}",
        "trait Score {}",
        "main.cyt",
        "trait `Score` is not public in module `support`",
        "support.Score",
    );
}

#[test]
fn an_impl_cannot_live_outside_both_declaring_modules() {
    for ty in [
        "support.Item",
        "[[support.Item; 1]; 2]",
        "support.Box<Local>",
        "i32",
        "[bool; 1]",
    ] {
        let site = format!("impl support.Score for {ty}");
        rejects_modules(
            &format!("import support; pub struct Local {{}} {site} {{}}"),
            "pub trait Score {} pub struct Item {} pub struct Box<T> {}",
            "main.cyt",
            "impl for trait `Score` must be in the trait's or the type's declaring module",
            &site,
        );
    }
}

#[test]
fn generic_types_and_const_lengths_resolve_in_trait_and_impl_types() {
    for prefix in ["", "fn identity<T>(value: T) -> T { return value; } "] {
        accepted_c(&format!(
            "{prefix}const COUNT: i32 = 1; struct Box<T> {{}} trait Score {{ fn score(x: Box<i32>) -> [i32; COUNT]; }} impl Score for [i32; COUNT] {{ fn score(x: Box<i32>) -> Self {{ return [0]; }} }}"
        ));
    }
}

#[test]
fn bounds_can_be_forwarded_across_parameters_and_combined() {
    let c = accepted_c(
        "
trait A {}
trait B {}
impl A for i32 {}
impl B for i32 {}
fn inner<T: A + B, U>(a: T, b: U) -> T { return a; }
fn outer<T: B + A>(a: T) -> T { return inner::<T, bool>(a, true); }
fn main() -> i32 { return outer::<i32>(42); }
",
    );
    assert!(c.contains("return cytlus_generic_fn_2(a, true);"), "{c}");
}

#[test]
fn bounds_require_visible_traits_and_reject_duplicates() {
    for (source, message, site) in [
        (
            "struct Score<T> {} fn unused<T: Score>() {}",
            "`Score` is not a trait",
            "Score",
        ),
        (
            "const SCORE: i32 = 42; fn unused<T: SCORE>() {}",
            "`SCORE` is not a trait",
            "SCORE",
        ),
        (
            "trait Score {} fn unused<T: Score + Score>() {}",
            "duplicate trait bound `Score`",
            "Score",
        ),
        (
            "trait Score {} pub fn unused<T: Score>() {}",
            "trait `Score` is not public and cannot be used in a public declaration",
            "Score",
        ),
        (
            "trait Score { fn score(x: Self); } fn unused<T: Missing>(x: T) { Score::<T>::score(x); }",
            "undefined trait `Missing`",
            "Missing",
        ),
    ] {
        rejects(source, message, site);
    }
    rejects_modules(
        "import support; fn unused<T: support.Score>() {}",
        "trait Score {}",
        "main.cyt",
        "trait `Score` is not public in module `support`",
        "support.Score",
    );
    rejects_modules(
        "import support; pub fn unused<T: support.Score>() {}",
        "trait Score {}",
        "main.cyt",
        "trait `Score` is not public and cannot be used in a public declaration",
        "support.Score",
    );
}

#[test]
fn opaque_type_arguments_require_bounds_at_declaration_time() {
    let source = concat!(
        "trait Score { fn score(x: Self); } ",
        "fn unused<T>(x: T) { Score::<T>::score(x); }",
    );
    rejects(
        source,
        "type parameter `T` is missing trait bound `Score`",
        "T",
    );
    rejects(
        &format!("{source} fn main() {{ unused::<i32>(42); }}"),
        "type parameter `T` is missing trait bound `Score`",
        "T",
    );

    let source = concat!(
        "trait A {} trait B {} impl A for i32 {} ",
        "fn requires_b<T: A + B>(x: T) {} ",
        "fn unused<U: A>(x: U) { requires_b::<U>(x); }",
    );
    rejects(source, "type parameter `U` is missing trait bound `B`", "U");
    rejects(
        &format!("{source} fn main() {{ unused::<i32>(42); }}"),
        "type parameter `U` is missing trait bound `B`",
        "U",
    );
    rejects(
        "trait Score {} fn bounded<T: Score>() {} fn f<T: Missing>() { bounded::<T>(); } fn main() { f::<i32>(); }",
        "undefined trait `Missing`",
        "Missing",
    );
}

#[test]
fn trait_calls_require_one_concrete_or_bounded_type_and_a_declared_function() {
    let prelude = "trait Score { fn score(x: Self); } struct Box<T> {}";
    for (call, message, site) in [
        (
            "Score::score(42)",
            "trait function call requires exactly one type argument",
            "Score::score(42)",
        ),
        (
            "Score::<i32, bool>::score(42)",
            "trait function call requires exactly one type argument",
            "bool",
        ),
        (
            "Score::<i32>::missing(42)",
            "trait `Score` has no function `missing`",
            "Score::<i32>::missing(42)",
        ),
        (
            "Score::<i32>::score(42)",
            "`i32` does not implement `Score`",
            "Score::<i32>::score(42)",
        ),
        (
            "Score::<Box<T>>::score(42)",
            "trait function type argument must be a concrete type or a type parameter",
            "Score::<Box<T>>::score(42)",
        ),
        (
            "Score::<[T; 1]>::score(42)",
            "trait function type argument must be a concrete type or a type parameter",
            "Score::<[T; 1]>::score(42)",
        ),
    ] {
        rejects(
            &format!("{prelude} fn unused<T>() {{ {call}; }}"),
            message,
            site,
        );
    }
}

#[test]
fn trait_paths_must_be_calls() {
    rejects(
        "trait Score { fn score(x: Self); } enum E { A } fn f() { match (E::A()) { Score::score(_) => {} } }",
        "trait `Score` cannot be used in a pattern",
        "Score",
    );
    rejects(
        "trait Score { fn score(x: Self); } enum E { A } fn f() { match (E::A()) { Score::<i32>::score(_) => {} } }",
        "expected a variant name after `::`, found `<`",
        "<",
    );
    rejects(
        "trait Score { fn score(x: Self); } fn unused<T>() { Score::<T>::score; }",
        "expected `(` after the variant name, found `;`",
        ";",
    );
}

#[test]
fn trait_calls_check_self_and_reference_access_like_ordinary_calls() {
    let source = include_str!("traits/matrix/references.cyt");
    run_c(&accepted_c(source), 42);
    for (call, message, site) in [
        (
            "Score::<i32>::score()",
            "`score` takes 1 argument(s) but 0 were supplied",
            "score",
        ),
        (
            "Score::<i32>::score(a)",
            "reference parameter requires an explicit reference argument with matching access",
            "a",
        ),
        (
            "Score::<i32>::change(&a)",
            "reference argument access does not match the parameter",
            "&a",
        ),
        (
            "Score::<i32>::score(&b)",
            "expected `i32`, found `bool`",
            "&b",
        ),
    ] {
        rejects(
            &format!("{source} fn f() {{ let a = 42; let b = false; {call}; }}"),
            message,
            site,
        );
    }
}

#[test]
fn a_missing_impl_is_reported_once_for_a_bounded_generic_call() {
    rejects(
        "
trait A { fn run(x: Self); }
trait B {}
fn bounded<T: A + B>(x: T) { A::<T>::run(x); }
fn main() { bounded::<i32>(42); }
",
        "`i32` does not implement `A`",
        "bounded::<i32>(42)",
    );
    rejects(
        concat!(
            "trait Score {} struct Box<T> {}\n",
            "fn bounded<T: Score>() {}\n",
            "fn f<T>() { bounded::<Box<T>>(); }\n",
            "fn main() { f::<i32>(); }",
        ),
        "`Box<i32>` does not implement `Score` (in f::<i32>, requested at main.cyt:4:13)",
        "bounded::<Box<T>>()",
    );
}

#[test]
fn concrete_type_arguments_are_bound_checked_in_generic_declarations() {
    let source = "trait A {} fn needs<T: A>() {} fn unused<T>() { needs::<i32>(); }";
    for main in ["fn main() {}", "fn main() { unused::<bool>(); }"] {
        rejects(
            &format!("{source} {main}"),
            "`i32` does not implement `A`",
            "needs::<i32>()",
        );
    }
    rejects(
        "trait A {} struct Box<T> {} fn needs<X: A, Y: A>() {} fn f<T>() { needs::<Box<T>, Box<i32>>(); } fn main() { f::<bool>(); }",
        "`Box<i32>` does not implement `A`",
        "needs::<Box<T>, Box<i32>>()",
    );
    accepted_c(
        "trait A {} struct Box<T> {} impl A for Box<i32> {} fn needs<X: A>() {} fn f<T>() { needs::<Box<i32>>(); } fn main() { f::<bool>(); }",
    );
}

#[test]
fn trait_calls_inside_impl_bodies_are_checked() {
    rejects(
        "trait A { fn run(); } trait B { fn run(); } impl A for i32 { fn run() { B::<i32>::run(); } }",
        "`i32` does not implement `B`",
        "B::<i32>::run()",
    );
    rejects(
        "trait A { fn run(); } impl A for i32 {} fn f() { A::<i32>::run(); }",
        "impl is missing function `run`",
        "impl A for i32",
    );
}

#[test]
fn library_generic_uses_the_root_modules_implementation() {
    let c = compile_modules(
        include_str!("traits/matrix/cross_module/main.cyt"),
        include_str!("traits/matrix/cross_module/support.cyt"),
    )
    .unwrap();
    run_c(&c, 42);
    compile_modules(
        "import support; fn f<T: support.Score>(x: T) { support.Score::<T>::score(x); }",
        "pub trait Score { fn score(x: Self); }",
    )
    .unwrap();
}

#[test]
fn reentry_paths_include_the_impl_selected_for_an_instance() {
    rejects(
        concat!(
            "trait Score { fn score(x: Self) -> i32; } struct W {}\n",
            "impl Score for i32 { fn score(x: Self) -> i32 { return x; } }\n",
            "impl Score for W { fn score(x: Self) -> i32 { return total::<i32>(42); } }\n",
            "fn total<T: Score>(x: T) -> i32 { return Score::<T>::score(x); }\n",
            "fn main() -> i32 { return total::<W>(W {}); }",
        ),
        "generic function re-entry with different type arguments: total::<W> (requested at main.cyt:5:27) --[main.cyt:4:42] -> Score::<W>::score --[main.cyt:3:54] -> total::<i32>",
        "total::<i32>(42)",
    );
}
