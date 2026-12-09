use cytlus::{CompileInput, TargetProfile, compile_with_profile};

#[test]
fn generated_subslices_preserve_storage_empty_ranges_and_evaluation_order() {
    let cases = [
        (
            "mutable_propagating_bounds",
            r#"import std;
extern "C" fn mark(tag: i32) -> i32;
fn end(ok: bool) -> std.Option<u64> {
    mark(2);
    if ok { return std.Option::<u64>::Some(3u64); }
    return std.Option::<u64>::None();
}
fn change(xs: &mut [i32], delta: i32) -> i32 { mark(4); xs[0] += delta; return xs[0]; }
fn apply(rows: &mut [[i32; 3]], ok: bool) -> std.Option<i32> {
    return std.Option::<i32>::Some(change(&mut rows[mark(0)][mark(1)..end(ok)?], mark(3)));
}
#[export] fn probe() -> i32 {
    let mut rows: [[i32; 3]; 1] = [[10,20,30]];
    let a = apply(&mut rows, false);
    let b = apply(&mut rows, true);
    let first = match(a) { std.Option::Some(v) => v, std.Option::None() => -1 };
    let second = match(b) { std.Option::Some(v) => v, std.Option::None() => -1 };
    if first != -1 || second != 23 { return 0; }
    return rows[0][0] + rows[0][1] + rows[0][2];
}"#,
            "probe() == 63 && trace == 12312345",
        ),
        (
            "mutable_payload",
            "fn bump(xs: &mut [i32]) { for i in 0..xs.len { xs[i] += 3; } } #[export] fn probe() -> i32 { let mut frame: [i32; 4] = [90,10,20,99]; bump(&mut frame[1..3]); if frame[0] != 90 || frame[1] != 13 || frame[2] != 23 || frame[3] != 99 { return 1; } return 0; }",
            "probe() == 0",
        ),
        (
            "order",
            "extern \"C\" fn mark(tag: i32) -> i32; fn begin() -> i8 { mark(1); return 1i8; } fn end() -> u64 { mark(2); return 3u64; } fn take(xs: &[i32], extra: i32) -> i32 { mark(4); return xs[0] + xs[1] + extra; } #[export] fn probe() -> i32 { let matrix: [[i32; 3]; 2] = [[10,20,30],[40,50,60]]; return take(&matrix[mark(0)][begin()..end()], mark(3)); }",
            "probe() == 53 && trace == 12345",
        ),
        (
            "empty",
            "fn length(xs: &[i32]) -> i32 { return xs.len as i32; } fn again(xs: &[i32]) -> i32 { return length(&xs[0u64..0i8]); } fn forward(xs: &mut [i32]) -> i32 { return again(&xs[3u64..3i8]); } #[export] fn probe() -> i32 { let mut a: [i32; 3] = [1,2,3]; return forward(&mut a); }",
            "probe() == 0",
        ),
        (
            "generic_defer",
            "extern \"C\" fn mark(tag: i32) -> i32; fn consume(xs: &[i32]) { mark(xs[0]); } fn pass<T>(xs: &[i32], result: T) -> T { defer consume(&xs[1..2]); return result; } #[export] fn probe() -> i32 { let a: [i32; 3] = [10,20,30]; return pass::<i32>(&a, 7); }",
            "probe() == 7 && trace == 21",
        ),
        (
            "branch_endpoints",
            "fn take(xs: &[i32]) -> i32 { return xs[0]; } #[export] fn probe() -> i32 { let a: [i32; 3] = [10,20,30]; return take(&a[if true { 1i8 } else { 0i8 }..if true { let last = 2u64 in last } else { 3u64 }]); }",
            "probe() == 20",
        ),
        (
            "propagation",
            "import std; fn take(xs: &[i32]) -> i32 { return xs[0]; } fn bound(value: i32) -> std.Option<i32> { return std.Option::<i32>::Some(value); } fn read(xs: &[i32]) -> std.Option<i32> { return std.Option::<i32>::Some(take(&xs[bound(1)?..bound(3)?])); } #[export] fn probe() -> i32 { let a: [i32; 3] = [10,20,30]; return match(read(&a)) { std.Option::Some(value) => value, std.Option::None() => 0 }; }",
            "probe() == 20",
        ),
        (
            "propagating_base",
            "import std; fn take(xs: &[i32]) -> i32 { return xs[0]; } fn bound(value: i32) -> std.Option<i32> { return std.Option::<i32>::Some(value); } fn read(rows: &[[i32; 3]]) -> std.Option<i32> { return std.Option::<i32>::Some(take(&rows[bound(0)?][bound(1)?..bound(3)?])); } #[export] fn probe() -> i32 { let rows: [[i32; 3]; 1] = [[10,20,30]]; return match(read(&rows)) { std.Option::Some(value) => value, std.Option::None() => 0 }; }",
            "probe() == 20",
        ),
        (
            "captured_base_before_propagation",
            "import std; extern \"C\" fn mark(tag: i32) -> i32; fn take(xs: &[i32]) -> i32 { return xs[0]; } fn bound(value: i32) -> std.Option<i32> { mark(value); return std.Option::<i32>::Some(value); } fn read(rows: &[[i32; 3]]) -> std.Option<i32> { return std.Option::<i32>::Some(take(&rows[mark(0)][bound(1)?..bound(3)?])); } #[export] fn probe() -> i32 { let rows: [[i32; 3]; 1] = [[10,20,30]]; return match(read(&rows)) { std.Option::Some(value) => value, std.Option::None() => 0 }; }",
            "probe() == 20 && trace == 124",
        ),
    ];
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/test-logs/readonly-subslice-arguments-task3");
    std::fs::create_dir_all(&directory).unwrap();
    for (name, source, expected) in cases {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let c = compile_with_profile(
                CompileInput {
                    source_name: "subslice.cyt",
                    source,
                },
                profile,
            )
            .unwrap_or_else(|failure| panic!("{name}: {failure:?}"));
            let harness = format!(
                "\n#include <stdlib.h>\nstatic int trace;\nint32_t mark(int32_t tag) {{ trace = trace * 10 + tag + 1; return tag; }}\nvoid cytlus_trap_handler(void) {{ _Exit(99); }}\nint main(void) {{ return ({expected}) ? 0 : 1; }}\n"
            );
            let c_path = directory.join(format!("{name}-{profile:?}.c"));
            std::fs::write(&c_path, c + &harness).unwrap();
            for compiler in ["gcc", "clang"] {
                let executable = directory.join(format!("{name}-{profile:?}-{compiler}.exe"));
                let output = std::process::Command::new(compiler)
                    .args(["-std=c99", "-O2", "-Wall", "-Wextra", "-Werror"])
                    .arg(&c_path)
                    .arg("-o")
                    .arg(&executable)
                    .output()
                    .unwrap();
                assert!(
                    output.status.success(),
                    "{name} {profile:?} {compiler}: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
                let output = std::process::Command::new(&executable).output().unwrap();
                assert_eq!(
                    output.status.code(),
                    Some(0),
                    "{name} {profile:?} {compiler}: {output:?}"
                );
            }
        }
    }
}

#[test]
fn pure_variable_subslices_are_captured_before_later_trapping_arguments() {
    use cytlus::ast::Expression;
    use cytlus::types::{EvaluationPlan, OperandCapture, ReferenceArgumentKind};
    let source = "fn take(a: &[i32], b: &[i32]) {} fn f(xs: &[i32], a: i8, b: u64) { take(&xs[a..b], &xs[a..b]); }";
    let mut parser = cytlus::parser::Parser::new(cytlus::lexer::Lexer::new(source.into()));
    let program = parser.parse_program();
    let validated = cytlus::validated::validate_program(&program).unwrap();
    let cytlus::ast::Statement::Expression {
        expression: call, ..
    } = &program.functions[1].body.statements[0]
    else {
        panic!()
    };
    let Expression::Call { arguments, .. } = call else {
        panic!()
    };
    assert!(
        matches!(validated.evaluation_plans_at(call.span()), [EvaluationPlan::OrderedValues { captures }] if matches!(captures.as_slice(), [OperandCapture::SliceDescriptor { argument, kind: ReferenceArgumentKind::Subslice { .. }, .. }] if *argument == arguments[0].span()))
    );
}
