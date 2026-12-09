use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cytlus::modules::InMemoryModuleSource;
use cytlus::{CompileInput, TargetProfile, compile, compile_program};

static TEST_DIR_SEQ: AtomicUsize = AtomicUsize::new(0);

fn temp_test_dir(prefix: &str) -> PathBuf {
    let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("cytlus_tu_codegen_{prefix}_{pid}_{seq}"));
    fs::create_dir_all(&dir).expect("temp dir creation must succeed");
    dir
}

fn compile_c_and_run(prefix: &str, c_code: &str, std_flag: &str) -> i32 {
    let dir = temp_test_dir(prefix);
    let c_path = dir.join("program.c");
    let exe_name = if cfg!(windows) {
        "program.exe"
    } else {
        "program"
    };
    fs::write(&c_path, c_code).expect("C source write must succeed");

    for compiler in ["gcc", "clang"] {
        let exe_path = dir.join(format!("{compiler}_{exe_name}"));
        let compile_out = Command::new(compiler)
            .arg(std_flag)
            .arg("-Wall")
            .arg("-Wextra")
            .arg("-Werror")
            .arg("-pedantic-errors")
            .arg(&c_path)
            .arg("-o")
            .arg(&exe_path)
            .output()
            .unwrap_or_else(|err| panic!("{compiler} invocation must succeed: {err}"));
        assert!(
            compile_out.status.success(),
            "{compiler} {std_flag} failed:\nstdout:\n{}\nstderr:\n{}\nC:\n{c_code}",
            String::from_utf8_lossy(&compile_out.stdout),
            String::from_utf8_lossy(&compile_out.stderr),
        );

        let run_out = Command::new(&exe_path)
            .output()
            .expect("compiled binary execution must succeed");
        let code = run_out
            .status
            .code()
            .expect("program must exit normally without signal");
        if compiler == "gcc" {
            // Remember first run exit code and ensure clang matches
            fs::write(dir.join("gcc.exit"), code.to_string()).unwrap();
        } else {
            let gcc_code: i32 = fs::read_to_string(dir.join("gcc.exit"))
                .unwrap()
                .parse()
                .unwrap();
            assert_eq!(code, gcc_code, "{compiler} diverged from gcc");
            let _ = fs::remove_dir_all(&dir);
            return code;
        }
    }
    unreachable!()
}

fn run_cytlus(prefix: &str, source: &str) -> i32 {
    let c_code = compile(CompileInput {
        source_name: "tagged_unions_codegen.cyt",
        source,
    })
    .unwrap_or_else(|failure| panic!("compile failed: {failure:?}\nsource:\n{source}"));
    compile_c_and_run(prefix, &c_code, "-std=c99")
}

#[test]
fn match_patterns_introduction_runs_with_exit_value_42() {
    let requirements = include_str!("../.kiro/specs/match-patterns/requirements.md");
    let (_, introduction) = requirements.split_once("## Introduction").unwrap();
    let (_, example) = introduction.split_once("```cytlus").unwrap();
    let (source, _) = example.split_once("```").unwrap();
    assert_eq!(run_cytlus("match_patterns_introduction", source.trim()), 42);
}

#[test]
fn statement_and_expression_match_run_across_value_shapes() {
    let source = r#"
enum Flag { On, Off }
enum Value {
    Empty,
    Pair(i32, str),
    Arr([i32; 2]),
    Nested(Flag),
}
#[move] struct Ticket { code: i32 }
#[move] enum Outcome {
    Ok(Ticket),
    Err(i32),
}

struct Boxed { value: i32 }
enum Wrapped {
    Item(Boxed),
    None,
}

fn unwrap_or(w: Wrapped, fallback: i32) -> i32 {
    return match (w) {
        Wrapped::Item(b) => b.value,
        Wrapped::None() => fallback,
    };
}

fn describe(v: Value) -> str {
    return match (v) {
        Value::Empty() => "empty",
        Value::Pair(_, label) => label,
        Value::Arr(_) => "arr",
        Value::Nested(_) => "nested",
    };
}

fn select_array(flag: Flag) -> [i32; 2] {
    return match (flag) {
        Flag::On() => [10, 20],
        Flag::Off() => [30, 40],
    };
}

fn unwrap_outcome(o: Outcome) -> i32 {
    match (o) {
        Outcome::Ok(t) => {
            return t.code;
        },
        Outcome::Err(err) => {
            return err;
        },
    }
}

fn main() -> i32 {
    let a: i32 = unwrap_or(Wrapped::Item(Boxed { value: 7 }), 99);
    let b: i32 = unwrap_or(Wrapped::None(), 5);
    let s: str = describe(Value::Pair(1, "hello"));
    let second: i32 = match (Flag::Off()) {
        Flag::On() => select_array(Flag::Off()),
        Flag::Off() => select_array(Flag::On()),
    }[1];
    let len_check: i64 = match (Flag::On()) {
        Flag::On() => "hi",
        Flag::Off() => "zero",
    }.len;
    let struct_field: i32 = match (Flag::On()) {
        Flag::On() => Boxed { value: 4 },
        Flag::Off() => Boxed { value: 9 },
    }.value;
    let moved_code: i32 = unwrap_outcome(Outcome::Ok(Ticket { code: 11 }));
    let nested: i32 = match (Value::Nested(Flag::On())) {
        Value::Nested(inner) => match (inner) {
            Flag::On() => 3,
            Flag::Off() => 0,
        },
        _ => 1,
    };
    let single: i32 = match (Flag::On()) {
        _ => 2,
    };
    // match expressions in statement position (both Unit and discarded value)
    match (Flag::On()) {
        _ => single,
    };
    // Expected: a(7) + b(5) + second(20) + len_check(2) + struct_field(4) + moved_code(11) + nested(3) + single(2) + "hello".len(5) = 59
    return a + b + second + (len_check as i32) + struct_field + moved_code + nested + single + (s.len as i32);
}
"#;
    assert_eq!(run_cytlus("value_shapes", source), 59);
}

#[test]
fn match_evaluates_scrutinee_once_and_skips_unselected_arms() {
    let source = r#"
enum Choice { Left(i32), Right(i32) }
enum Pair { Both(i32, i32), Empty }

struct State {
    scrutinee_calls: i32,
    left_arm_calls: i32,
    right_arm_calls: i32,
}

fn bump_scrutinee(s: &mut State, x: i32) -> Choice {
    s.scrutinee_calls = s.scrutinee_calls + 1;
    if (x > 0) {
        return Choice::Left(x);
    }
    return Choice::Right(-x);
}

fn hit_left(s: &mut State, x: i32) -> i32 {
    s.left_arm_calls = s.left_arm_calls + 1;
    return x + 100;
}

fn hit_right(s: &mut State, x: i32) -> i32 {
    s.right_arm_calls = s.right_arm_calls + 1;
    return x + 200;
}

fn trap_div_zero(z: i32) -> i32 {
    return 10 / z;
}

fn div_checked(num: i32, den: i32) -> i32 {
    return num / den;
}

fn loop_forever() -> i32 {
    while (true) {}
    return 0;
}

fn main() -> i32 {
    let mut state: State = State {
        scrutinee_calls: 0,
        left_arm_calls: 0,
        right_arm_calls: 0,
    };
    let r1: i32 = match (bump_scrutinee(&mut state, 5)) {
        Choice::Left(v) => hit_left(&mut state, v),
        Choice::Right(_) => trap_div_zero(0),
    };
    match (bump_scrutinee(&mut state, 0)) {
        Choice::Left(_) => {
            trap_div_zero(0);
        },
        Choice::Right(v) => {
            hit_right(&mut state, v);
        },
    }
    // Choice/Pair constructors with two OrderedAggregate calls preserve left-to-right execution
    let mut s_left: State = State {
        scrutinee_calls: 0,
        left_arm_calls: 0,
        right_arm_calls: 0,
    };
    let mut s_right: State = State {
        scrutinee_calls: 0,
        left_arm_calls: 0,
        right_arm_calls: 0,
    };
    let ordered: i32 = match (Pair::Both(
        hit_left(&mut s_left, 1),
        hit_right(&mut s_right, 2),
    )) {
        Pair::Both(x, y) => x * 1000 + y,
        Pair::Empty() => 0,
    };
    // Match arm trapping precedes nothing in unselected loop_forever()
    let non_zero: i32 = match (Choice::Left(20)) {
        Choice::Left(n) => div_checked(n, 2),
        Choice::Right(_) => loop_forever(),
    };
    if (state.scrutinee_calls != 2
        || state.left_arm_calls != 1
        || state.right_arm_calls != 1
        || s_left.left_arm_calls != 1
        || s_right.right_arm_calls != 1)
    {
        return 1;
    }
    if (ordered != 101202 || r1 != 105 || non_zero != 10) {
        return 2;
    }
    return 0;
}
"#;
    assert_eq!(run_cytlus("single_eval", source), 0);
}

#[test]
fn observed_place_and_ref_param_match_avoid_moves_and_evaluate_place_once() {
    let source = r#"
#[move] struct Token { val: i32 }
enum CopyBag {
    One(i32),
    Two(i32, i32),
}
#[move] enum MoveBag {
    One(Token),
    Two(i32, i32),
}

struct Counter {
    n: i32,
}

fn inspect_param(b: &MoveBag) -> i32 {
    return match (b) {
        MoveBag::One(_) => 77,
        MoveBag::Two(x, y) => x + y,
    };
}

fn bump_idx(counter: &mut Counter) -> i64 {
    counter.n = counter.n + 1;
    return 1;
}

fn main() -> i32 {
    let items: [CopyBag; 2] = [CopyBag::Two(10, 20), CopyBag::Two(3, 4)];
    let mut counter: Counter = Counter { n: 0 };
    let total: i32 = match (&items[bump_idx(&mut counter)]) {
        CopyBag::One(v) => v,
        CopyBag::Two(a, b) => a * 10 + b,
    };
    let held: MoveBag = MoveBag::One(Token { val: 42 });
    let inspected: i32 = inspect_param(&held);
    let consumed: i32 = match (held) {
        MoveBag::One(t) => t.val,
        MoveBag::Two(x, _) => x,
    };
    if (counter.n != 1 || total != 34 || inspected != 77 || consumed != 42) {
        return 1;
    }
    return 0;
}
"#;
    assert_eq!(run_cytlus("observed_place", source), 0);
}

#[test]
fn match_bindings_shadow_cleanly_and_defer_runs_before_arm_exit() {
    let source = r#"
enum Step { Next(i32), Stop }

struct Log {
    code: i32,
}

fn trace(log: &mut Log, v: i32) {
    log.code = log.code * 10 + v;
}

fn run_loop(log: &mut Log) -> i32 {
    let x: i32 = 100;
    let mut i: i32 = 0;
    while (i < 3) {
        defer trace(&mut log, 9);
        let mut step: Step = Step::Stop();
        if (i == 0) {
            step = Step::Next(1);
        }
        if (i == 0) {
            match (step) {
                Step::Next(x) => {
                    defer trace(&mut log, 2);
                    trace(&mut log, x);
                },
                Step::Stop() => {},
            }
        } else {
            defer match (step) {
                Step::Next(_) => trace(&mut log, 8),
                Step::Stop() => trace(&mut log, 7),
            };
            trace(&mut log, 5);
            if (i == 1) {
                return x;
            }
        }
        i = i + 1;
    }
    return 0;
}

fn main() -> i32 {
    let mut log: Log = Log { code: 0 };
    let ret: i32 = run_loop(&mut log);
    // Iteration 0: x=1, arm defer=2, loop defer=9 -> 129
    // Iteration 1: trace(5), return exits defers in LIFO: defer match(7), loop defer(9) -> 129579
    if (ret != 100 || log.code != 129579) {
        return 1;
    }
    return 0;
}
"#;
    assert_eq!(run_cytlus("shadow_defer", source), 0);
}

#[test]
fn multi_module_reachability_keeps_enum_and_match_dependencies() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import provider; fn main() -> i32 { return provider.eval(); }",
    );
    sources.add_file(
        "provider.cyt",
        r#"
pub enum Kind {
    Small(i32),
    Dead(Unused),
}
pub struct Unused { x: i32 }
fn helper(v: i32) -> i32 { return v + 40; }
fn unused_fn() -> i32 { return 999; }
pub fn eval() -> i32 {
    let k: Kind = Kind::Small(2);
    return match (k) {
        Kind::Small(v) => helper(v),
        Kind::Dead(_) => 0,
    };
}
"#,
    );
    let c_code =
        compile_program("main.cyt", &sources, TargetProfile::Hosted).expect("program must compile");
    assert!(!c_code.contains("unused_fn"), "{c_code}");
    assert_eq!(
        compile_c_and_run("reachability_match", &c_code, "-std=c99"),
        42
    );
}

#[test]
fn unused_pattern_bindings_and_nested_or_for_update_unit_matches_compile_cleanly() {
    let source = r#"
enum Boxed { Val(i32), Empty }
enum Flag { On, Off }

struct Acc {
    total: i32,
}

fn noop() {}

fn add_to(acc: &mut Acc, delta: i32) {
    acc.total = acc.total + delta;
}

fn main() -> i32 {
    let b: Boxed = Boxed::Val(99);
    let expr_res: i32 = match (b) {
        Boxed::Val(unused_expr) => 10,
        Boxed::Empty() => 0,
    };
    let mut sum: i32 = 0;
    match (Boxed::Val(42)) {
        Boxed::Val(unused_stmt) => {
            sum = sum + 5;
        },
        Boxed::Empty() => {},
    }
    let outer: Flag = Flag::On();
    let inner: Flag = Flag::Off();
    // Nested Unit Expression::Match mixing void call and assignment expression
    match (outer) {
        Flag::On() => match (inner) {
            Flag::On() => noop(),
            Flag::Off() => sum = sum + 7,
        },
        Flag::Off() => sum = sum + 100,
    };
    // Unit Expression::Match in `for` update mixing void call, assignment, and unused bindings
    let mut acc: Acc = Acc { total: 0 };
    for (let mut i: i32 = 0; i < 2; match (Boxed::Val(i)) {
        Boxed::Val(unused_upd) => sum = sum + 1,
        Boxed::Empty() => add_to(&mut acc, 10),
    }) {
        i = i + 1;
    }
    // sum = 5 + 7 + 2 = 14, expr_res = 10, acc.total = 0 -> 24
    return expr_res + sum + acc.total;
}
"#;
    assert_eq!(run_cytlus("unused_and_unit_nested", source), 24);
}

#[test]
fn array_literal_arms_and_mut_ref_param_observed_match_run_cleanly() {
    let source = r#"
enum Flag { On, Off }
enum Pair { Two(i32, i32), Zero }
struct PairHolder { pair: Pair }

fn sum_pair_array(arr: [i32; 2]) -> i32 {
    return arr[0] + arr[1];
}

fn mutate_and_observe(h: &mut PairHolder, f: Flag) -> i32 {
    h.pair = Pair::Two(3, 4);
    return match (&h.pair) {
        Pair::Two(x, y) => match (f) {
            Flag::On() => x * 10 + y,
            Flag::Off() => x + y,
        },
        Pair::Zero() => 0,
    };
}

fn main() -> i32 {
    let f: Flag = Flag::On();
    let initialized: [i32; 2] = match (f) {
        Flag::On() => [1, 2],
        Flag::Off() => [3, 4],
    };
    let mut assigned: [i32; 2] = [0, 0];
    assigned = match (Flag::Off()) {
        Flag::On() => [5, 6],
        Flag::Off() => [7, 8],
    };
    let arg_sum: i32 = sum_pair_array(match (Flag::On()) {
        Flag::On() => [10, 20],
        Flag::Off() => [1, 1],
    });
    let grid: [[i32; 2]; 2] = match (Flag::On()) {
        Flag::On() => [[2, 3], [4, 5]],
        Flag::Off() => [[0, 0], [0, 0]],
    };
    let mut holder: PairHolder = PairHolder { pair: Pair::Zero() };
    let observed: i32 = mutate_and_observe(&mut holder, Flag::On());
    // 1+2 + 7+8 + 30 + (2+5) + 34 = 89
    return initialized[0]
        + initialized[1]
        + assigned[0]
        + assigned[1]
        + arg_sum
        + grid[0][0]
        + grid[1][1]
        + observed;
}
"#;
    assert_eq!(run_cytlus("array_arms_and_mut_ref", source), 89);
}
