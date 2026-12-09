use cytlus::diagnostic::Diagnostic;
use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program, compile_with_profile};

#[path = "iterator_for/run_c.rs"]
mod c_execution;

fn compile_main(source: &str) -> Result<String, Vec<Diagnostic>> {
    compile(CompileInput {
        source_name: "main.cyt",
        source,
    })
    .map_err(|err| err.diagnostics)
}

fn rejects(source: &str, message: &str, site: &str) {
    let diagnostics = compile_main(source).unwrap_err();
    let [diagnostic] = diagnostics.as_slice() else {
        panic!("{diagnostics:?}")
    };
    assert_eq!(diagnostic.message, message);
    assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], site);
}

#[test]
fn ordinary_entry_points_emit_direct_next_and_run_accepted_compatibility_inputs() {
    for source in [
        include_str!("iterator_for/introduction.cyt"),
        include_str!("iterator_for/compat/iterator_accepted.cyt"),
        include_str!("iterator_for/compat/mixed.cyt"),
    ] {
        let c = compile_main(source).unwrap();
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", source);
        assert_eq!(
            compile_program("main.cyt", &modules, TargetProfile::Hosted).unwrap(),
            c
        );
        let definition = c
            .lines()
            .find(|line| {
                line.starts_with("static ")
                    && line.contains(" cytlus_impl_fn_")
                    && line.ends_with(" {")
            })
            .unwrap();
        let (prefix, _) = definition.split_once('(').unwrap();
        let name = prefix.split_whitespace().last().unwrap();
        assert_eq!(c.matches(&format!(" = {name}(")).count(), 1, "{c}");
        assert!(!c.contains("cytlus_callable_"), "{c}");
        c_execution::run_c(&c, 42);
    }
}

#[test]
fn ordinary_entry_points_settle_mixed_syntax_and_step_before_semantics() {
    const MIXED: &str = include_str!("iterator_for/compat/iterator_then_array.cyt");
    const CONTROL: &str = include_str!("iterator_for/compat/iterator_then_array_control.cyt");
    const STEP: &str = include_str!("iterator_for/compat/iterator_step.cyt");
    const ARRAY_STEP: &str = include_str!("iterator_for/compat/array_step.cyt");
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        for (source, expected) in [
            (MIXED, vec![("(u, v)", ","), ("let =", "=")]),
            (CONTROL, vec![("(u, v)", ","), ("let =", "=")]),
            (STEP, vec![("step 2", "step")]),
            (ARRAY_STEP, vec![("(a, b)", ",")]),
        ] {
            let single = compile_with_profile(
                CompileInput {
                    source_name: "main.cyt",
                    source,
                },
                profile,
            )
            .unwrap_err();
            let mut modules = InMemoryModuleSource::new();
            modules.add_file("main.cyt", "import support; fn main() {}");
            modules.add_file("support.cyt", source);
            let module = compile_program("main.cyt", &modules, profile).unwrap_err();
            assert_eq!(single.diagnostics.len(), expected.len(), "{single:?}");
            assert_eq!(module.diagnostics.len(), expected.len(), "{module:?}");
            for ((marker, token), (actual, imported)) in expected
                .into_iter()
                .zip(single.diagnostics.iter().zip(&module.diagnostics))
            {
                let message = match token {
                    "," => "expected `;` after the expression statement, found `,`",
                    "=" => "expected a variable name after `let`, found `=`",
                    "step" => "`step` is only allowed after an integer range",
                    _ => unreachable!(),
                };
                let start = source.find(marker).unwrap() + marker.find(token).unwrap();
                let end = start + token.len();
                assert_eq!(actual.message, message);
                assert_eq!((actual.span.start, actual.span.end), (start, end));
                let (file, local) = module.sources.locate(imported.span);
                assert!(file.display_path.ends_with("support.cyt"));
                assert_eq!(imported.message, message);
                assert_eq!(local, actual.span);
            }
        }
    }
}

#[test]
fn iterator_step_recovery_skips_a_function_literal_with_a_nested_pattern_loop() {
    rejects(
        "struct Cursor {}
fn make() -> Cursor { return Cursor {}; }
fn scan() {
    for (a, b) in make() step fn() -> i32 {
        for (x, y) in make() {}
        return 0;
    } {}
}",
        "`step` is only allowed after an integer range",
        "step",
    );
}

#[test]
fn iterator_wildcard_leaves_the_array_length_constant_in_scope() {
    let source = "import std;
const _: i32 = 1;
struct Cursor { value: i32 }
enum Answer { Value(i32) }
impl Cursor {
    fn next(c: &mut Self) -> std.Option<Answer> {
        if c.value == 0 { return std.Option::<Answer>::None(); }
        let value = c.value;
        c.value = 0;
        return std.Option::<Answer>::Some(Answer::Value(value));
    }
}
fn main() -> i32 {
    for _ in Cursor { value: 1 } {
        let mut cursors: [Cursor; _] = [Cursor { value: 42 }];
        for Answer::Value(answer) in cursors[0] { return answer; }
    }
    return 0;
}";
    c_execution::run_c(&compile_main(source).unwrap(), 42);
}

#[test]
fn range_and_array_underscores_shadow_the_array_length_constant() {
    for iteration in ["0..1", "value"] {
        let source = format!(
            "const _: i32 = 1;
fn main() {{
    let value: [i32; 1] = [42];
    for _ in {iteration} {{ let a: [i32; _] = value; }}
}}"
        );
        rejects(
            &source,
            "constant expression cannot depend on runtime name `_`",
            "_",
        );
    }
}

#[test]
fn deferred_move_is_checked_before_the_next_iteration() {
    let source = "import std;
#[move] struct Cursor {}
impl Cursor { fn next(c: &mut Self) -> std.Option<i32> { return std.Option::<i32>::None(); } }
fn consume(c: Cursor) {}
fn main() {
    let mut c = Cursor {};
    for _ in c { defer consume(c); continue; }
}";
    let diagnostics = compile_main(source).unwrap_err();
    let sites = [
        source.find("in c {").unwrap() + "in ".len(),
        source.find("defer consume(c)").unwrap() + "defer consume(".len(),
    ];
    assert_eq!(
        diagnostics,
        sites.map(|site| {
            Diagnostic::new(
                "use of moved value",
                cytlus::diagnostic::Span::new(site, site + 1),
            )
        })
    );
}

#[test]
fn reentry_diagnostic_names_the_implicit_call_site() {
    rejects(
        "import std;
struct Cursor {}
fn make() -> Cursor { return Cursor {}; }
impl Cursor { fn next(c: &mut Self) -> std.Option<i32> {
    scan::<i64>(); return std.Option::<i32>::None();
} }
fn scan<T>() { for _ in make() {} }
fn main() { scan::<i32>(); }",
        "generic function re-entry with different type arguments: \
         scan::<i32> (requested at main.cyt:8:13) --[for-each header at main.cyt:7:16] -> \
         Cursor.next --[main.cyt:5:5] -> scan::<i64>",
        "scan::<i64>()",
    );
}

#[test]
fn iterator_loop_cleanup_runs_on_continue_break_and_defer_copies() {
    let source = "import std;
struct Cursor { n: i32 }
impl Cursor {
    fn next(c: &mut Self) -> std.Option<i32> {
        if c.n == 3 { return std.Option::<i32>::None(); }
        c.n += 1;
        return std.Option::<i32>::Some(c.n);
    }
}
fn cleanup(total: &mut i32, early: bool) -> i32 {
    defer {
        let mut c = Cursor { n: 2 };
        for x in c { total += x; }
    }
    if early { return 0; }
    return 1;
}
fn main() -> i32 {
    let mut total = 0;
    let mut c = Cursor { n: 0 };
    for x in c {
        defer total = total * 10 + x;
        if x == 1 { continue; }
        if x == 2 { break; }
    }
    if c.n != 2 { return 1; }
    cleanup(&mut total, true);
    cleanup(&mut total, false);
    return total;
}";
    c_execution::run_c(&compile_main(source).unwrap(), 18);
}

#[test]
fn projected_iterator_handles_header_propagation_before_calling_next() {
    let source = "import std;
struct Cursor { count: i32 }
struct Cell { cursor: Cursor }
impl Cursor {
    fn next(c: &mut Self) -> std.Option<i32> {
        if c.count != 0 { return std.Option::<i32>::None(); }
        c.count = 1;
        return std.Option::<i32>::Some(3);
    }
}
fn first(trail: &mut i32) -> i32 {
    trail = trail * 10 + 1;
    return 0;
}
fn later(trail: &mut i32, fail: bool) -> std.Result<i32, i32> {
    trail = trail * 10 + 2;
    if fail { return std.Result::<i32, i32>::Err(7); }
    return std.Result::<i32, i32>::Ok(0);
}
fn scan(prefix: &mut i32, trail: &mut i32, fail: bool) -> std.Result<i32, i32> {
    let mut grid: [[Cell; 1]; 1] = [[Cell { cursor: Cursor { count: 0 } }]];
    defer trail = trail * 10 + 5;
    errdefer trail = trail * 10 + 4;
    for n in grid[first(&mut prefix)][later(&mut trail, fail)?].cursor {
        trail = trail * 10 + n;
    }
    if grid[0][0].cursor.count != 1 { return std.Result::<i32, i32>::Err(9); }
    return std.Result::<i32, i32>::Ok(42);
}
fn main() -> i32 {
    let mut prefix = 0;
    let mut trail = 0;
    scan(&mut prefix, &mut trail, true);
    if prefix != 1 || trail != 245 { return 1; }
    prefix = 0;
    trail = 0;
    scan(&mut prefix, &mut trail, false);
    if prefix != 1 || trail != 235 { return 2; }
    return 42;
}";
    c_execution::run_c(&compile_main(source).unwrap(), 42);
}
