use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cytlus::{CompileInput, TargetProfile, compile, compile_with_profile};

static RUN: AtomicUsize = AtomicUsize::new(0);
const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

fn compiled(source: &str, profile: TargetProfile) -> String {
    compile_with_profile(
        CompileInput {
            source_name: "main.cyt",
            source,
        },
        profile,
    )
    .unwrap_or_else(|failure| panic!("{profile:?}: {:?}\n{source}", failure.diagnostics))
}

fn run(name: &str, source: &str, expected: i32) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "std_abs_{name}_{}_{}",
        std::process::id(),
        RUN.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    for profile in PROFILES {
        let mut c = compiled(source, profile);
        if profile == TargetProfile::Freestanding {
            c.push_str("\n#include <stdlib.h>\nvoid cytlus_trap_handler(void) { exit(43); }\n");
        } else {
            // Hosted traps call abort(); map it to the same code so a normal return cannot pass.
            c.push_str(concat!(
                "\n#include <signal.h>\n#include <stdlib.h>\n",
                "static void on_abort(int sig) { (void)sig; _Exit(43); }\n",
                "__attribute__((constructor)) static void catch_abort(void) { signal(SIGABRT, on_abort); }\n",
            ));
        }
        let c_path = dir.join(format!("{profile:?}.c"));
        std::fs::write(&c_path, &c).unwrap();
        for compiler in ["gcc", "clang"] {
            let exe = dir.join(format!("{profile:?}_{compiler}.exe"));
            let mut command = Command::new(compiler);
            command.args([
                "-std=c99",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic-errors",
            ]);
            if profile == TargetProfile::Freestanding {
                command.args(["-ffreestanding", "-fno-builtin"]);
            }
            let build = command.arg(&c_path).arg("-o").arg(&exe).output().unwrap();
            assert!(
                build.status.success(),
                "{name} {compiler} {profile:?}: {build:?}"
            );
            let status = Command::new(&exe).status().unwrap();
            assert_eq!(
                status.code(),
                Some(expected),
                "{name} {compiler} {profile:?}"
            );
        }
    }
}

#[test]
fn abs_returns_the_magnitude_for_every_signed_type() {
    for ty in ["i8", "i16", "i32", "i64", "f32", "f64"] {
        let one = if ty.starts_with('f') { "1.0" } else { "1" };
        let five = if ty.starts_with('f') { "5.0" } else { "5" };
        let zero = if ty.starts_with('f') { "0.0" } else { "0" };
        let source = format!(
            "fn main() -> i32 {{
    let neg: {ty} = {zero} - {five};
    if std.abs::<{ty}>(neg) != {five} {{ return 1; }}
    if std.abs::<{ty}>({five}) != {five} {{ return 2; }}
    if std.abs::<{ty}>({zero}) != {zero} {{ return 3; }}
    if std.abs::<{ty}>({zero} - {one}) != {one} {{ return 4; }}
    return 42;
}}"
        );
        run(ty, &source, 42);
    }
}

#[test]
fn abs_keeps_float_special_values() {
    for (ty, big) in [("f32", "3.0e38"), ("f64", "1.0e308")] {
        let source = format!(
            "fn main() -> i32 {{
    let inf: {ty} = {big} * 10.0;
    let nan: {ty} = inf - inf;
    let a = std.abs::<{ty}>(nan);
    if a == a {{ return 1; }}
    if std.abs::<{ty}>(-inf) != inf {{ return 2; }}
    if std.abs::<{ty}>(inf) != inf {{ return 3; }}
    let negative_zero: {ty} = -0.0;
    let kept = std.abs::<{ty}>(negative_zero);
    if kept != 0.0 {{ return 4; }}
    return 42;
}}"
        );
        run(&format!("special_{ty}"), &source, 42);
    }
}

#[test]
fn abs_of_the_signed_minimum_stops() {
    for (ty, max) in [
        ("i8", "127"),
        ("i16", "32767"),
        ("i32", "2147483647"),
        ("i64", "9223372036854775807"),
    ] {
        let source = format!(
            "fn main() -> i32 {{
    let min: {ty} = -{max} - 1;
    if std.abs::<{ty}>(min) == min {{ return 1; }}
    return 2;
}}"
        );
        run(&format!("minimum_{ty}"), &source, 43);
    }
}

#[test]
fn abs_requires_ordered_negatable_types() {
    for (ty, args, bound) in [("u8", "1", "Neg"), ("bool", "true", "Ord")] {
        let call = format!("std.abs::<{ty}>({args})");
        let source = format!("fn main() -> i32 {{ {call}; return 0; }}");
        let failure = compile(CompileInput {
            source_name: "main.cyt",
            source: &source,
        })
        .expect_err("rejected");
        let found: Vec<_> = failure
            .diagnostics
            .iter()
            .map(|d| (d.message.clone(), &source[d.span.start..d.span.end]))
            .collect();
        assert_eq!(
            found,
            [(
                format!("`{ty}` does not satisfy built-in bound `{bound}`"),
                call.as_str()
            )],
        );
    }
}

#[test]
fn unused_abs_is_not_emitted() {
    let prototypes = |c: &str| {
        c.lines()
            .filter(|line| line.starts_with("static ") && line.ends_with(");"))
            .count()
    };
    for profile in PROFILES {
        let unused = compiled(
            "fn main() -> i32 { return std.min::<i32>(1, 2) - 1; }",
            profile,
        );
        let used = compiled(
            "fn main() -> i32 { return std.min::<i32>(1, 2) - std.abs::<i32>(-1); }",
            profile,
        );
        assert_eq!(prototypes(&used), prototypes(&unused) + 1, "{profile:?}");
    }
}
