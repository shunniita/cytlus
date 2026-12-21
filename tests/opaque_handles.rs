use std::{fs, path::PathBuf, process::Command};

fn directory(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("opaque-{name}"));
    fs::create_dir_all(&path).unwrap();
    path
}

fn emit(name: &str, source: &str) -> String {
    let path = directory(name).join("main.cyt");
    fs::write(&path, source).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(&path)
        .output()
        .unwrap();
    fs::write(path.with_extension("stdout.c"), &result.stdout).unwrap();
    fs::write(path.with_extension("stderr"), &result.stderr).unwrap();
    fs::write(path.with_extension("exit"), result.status.to_string()).unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn compile_c(name: &str, c: &str) {
    let path = directory(name).join("generated.c");
    fs::write(&path, c).unwrap();
    for compiler in ["gcc", "clang"] {
        let result = Command::new(compiler)
            .args(["-std=c11", "-Werror", "-c"])
            .arg(&path)
            .arg("-o")
            .arg(path.with_extension(format!("{compiler}.o")))
            .output()
            .unwrap();
        fs::write(
            path.with_extension(format!("{compiler}.log")),
            format!(
                "command: {compiler} -std=c11 -Werror -c {} -o {}\nexit: {}\n{}",
                path.display(),
                path.with_extension(format!("{compiler}.o")).display(),
                result.status,
                String::from_utf8_lossy(&result.stderr)
            ),
        )
        .unwrap();
        assert!(
            result.status.success(),
            "{compiler}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[test]
fn ordinary_slots_locals_patterns_and_reborrows_compile() {
    let c = emit(
        "slots",
        r#"
extern "C" type Handle;
enum Packet { Item(Handle), Empty }
enum Single { Item(Handle) }
fn take(value: Handle) {}
fn read(value: &Handle) {}
fn write(value: &mut Handle) {}
fn number() -> i32 { return 1; }
fn ordered(value: &Handle, n: i32) {}
fn reborrow(value: &mut Handle) { read(&value); write(&mut value); }
fn relay(first: Handle, second: Handle) -> Handle {
    let fixed = first;
    read(&fixed);
    ordered(&fixed, number());
    let mut changing = second;
    reborrow(&mut changing);
    let packet = Packet::Item(fixed);
    match (packet) { Packet::Item(handle) => { read(&handle); take(handle); }, Packet::Empty() => {} }
    let Single::Item(handle) = Single::Item(changing);
    read(&handle);
    return handle;
}
fn scoped(value: Handle, flag: bool) -> i32 {
    let n = if flag { let local = value in consume(local) } else { 0 };
    return n;
}
fn consume(value: Handle) -> i32 { return 0; }
extern "C" fn make_handle() -> Handle;
fn main() { let relayed = relay(make_handle(), make_handle()); let count = scoped(make_handle(), true); }
"#,
    );
    assert!(c.contains("struct Handle * const local"), "{c}");
    assert_eq!(c.matches("struct Handle;").count(), 1, "{c}");
    assert!(
        c.find("struct Handle;").unwrap() < c.find("typedef struct {").unwrap(),
        "{c}"
    );
    assert!(c.contains("struct Handle * const *value"), "{c}");
    assert!(c.contains("struct Handle * *value"), "{c}");
    assert!(c.contains("struct Handle * const fixed"), "{c}");
    assert!(c.contains("struct Handle * const handle"), "{c}");
    compile_c("slots", &c);
}

#[test]
fn imported_tags_are_canonical_and_unused_imports_are_pruned() {
    let dir = directory("imports");
    fs::write(
        dir.join("support.cyt"),
        r#"
extern "C" type Handle;
extern "C" type Unused;
pub fn relay(value: Handle) -> Handle { return value; }
fn unused(value: Unused) {}
pub struct Other { n: i32 }
"#,
    )
    .unwrap();
    let c = emit(
        "imports",
        r#"
import support;
extern "C" type Handle;
fn relay(value: Handle) -> Handle { return support.relay(value); }
extern "C" fn make_handle() -> Handle;
fn main() { let relayed = relay(make_handle()); }
"#,
    );
    assert_eq!(c.matches("struct Handle;").count(), 1, "{c}");
    assert!(!c.contains("Unused"), "{c}");
    assert!(!c.contains("Other"), "{c}");
    compile_c("imports", &c);
}

#[test]
fn fixed_opaque_tags_do_not_collide_with_imported_structs() {
    let dir = directory("collision");
    fs::write(dir.join("support.cyt"), "pub struct Handle { n: i32 }").unwrap();
    let c = emit(
        "collision",
        r#"
import support;
extern "C" type Handle;
fn take(value: Handle) {}
extern "C" fn make_handle() -> Handle;
fn main() { let value = support.Handle { n: 1 }; take(make_handle()); }
"#,
    );
    assert_eq!(c.matches("struct Handle;").count(), 1, "{c}");
    assert!(!c.contains("typedef struct Handle {"), "{c}");
    compile_c("collision", &c);
}

#[test]
fn option_payloads_compile() {
    let c = emit(
        "option-closure",
        r#"
import std;
extern "C" type Handle;
fn take(value: Handle) {}
fn read(value: &Handle) {}
fn wrap(value: Handle) -> std.Option<Handle> {

    return std.Option::<Handle>::Some(value);
}
fn relay(value: std.Option<Handle>) -> std.Option<Handle> {
    match (value) {
        std.Option::Some(handle) => { read(&handle); return wrap(handle); },
        std.Option::None() => { return std.Option::<Handle>::None(); }
    }
}
extern "C" fn make_handle() -> Handle;
fn main() { let relayed = relay(wrap(make_handle())); }
"#,
    );
    assert_eq!(c.matches("struct Handle;").count(), 1, "{c}");
    compile_c("option-closure", &c);
}

#[test]
fn cli_keeps_type_move_storage_and_external_abi_rejections() {
    for (name, source, message) in [
        (
            "mismatch",
            r#"extern "C" type A; extern "C" type B; fn take(value: A) {} fn relay(value: B) { take(value); }"#,
            "expected `A`, found `B`",
        ),
        (
            "moved",
            r#"extern "C" type A; fn take(value: A) {} fn relay(value: A) { take(value); take(value); }"#,
            "use of moved value",
        ),
        (
            "storage",
            r#"extern "C" type A; struct Holder { value: A }"#,
            "struct fields cannot contain opaque handle values",
        ),
        (
            "array",
            r#"extern "C" type A; fn take(value: [A; 1]) {}"#,
            "array element types cannot contain move types",
        ),
        (
            "export-reference",
            r#"extern "C" type A; #[export] fn take(value: &A) {}"#,
            "references cannot be used at the external C boundary",
        ),
        (
            "export-mutable-reference",
            r#"extern "C" type A; #[export] fn take(value: &mut A) {}"#,
            "references cannot be used at the external C boundary",
        ),
        (
            "extern-reference-return",
            r#"extern "C" type A; extern "C" fn acquire() -> &A;"#,
            "reference types are only allowed as function parameter types",
        ),
        (
            "extern-release-during-borrow",
            r#"extern "C" type A; extern "C" fn consume(value: A); extern "C" fn inspect(value: &A, n: i32); fn dispose(value: A) -> i32 { consume(value); return 0; } fn relay(value: A) { inspect(&value, dispose(value)); }"#,
            "reference argument overlaps a move in another argument of the same call",
        ),
        (
            "extern-nested-option-return",
            r#"import std; extern "C" type A; extern "C" fn acquire() -> std.Option<std.Option<A>>;"#,
            "generic types cannot be used in external function types at the external C boundary",
        ),
        (
            "extern-option-argument",
            r#"import std; extern "C" type A; extern "C" fn take(value: std.Option<A>);"#,
            "generic types cannot be used in external function types at the external C boundary",
        ),
        (
            "export-option",
            r#"import std; extern "C" type A; #[export] fn take(value: std.Option<A>) {}"#,
            "generic types cannot be used in exported function types at the external C boundary",
        ),
        (
            "user-option-return",
            r#"extern "C" type A; enum Option<T> { Some(T), None } extern "C" fn acquire() -> Option<A>;"#,
            "generic types cannot be used in external function types at the external C boundary",
        ),
        (
            "extern-double-free",
            r#"extern "C" type A; extern "C" fn consume(value: A); fn relay(value: A) { consume(value); consume(value); }"#,
            "use of moved value",
        ),
        (
            "export-owned",
            r#"extern "C" type A; #[export] fn consume(value: A) {}"#,
            "move types cannot be used in exported function types at the external C boundary",
        ),
        (
            "export-owned-return",
            r#"extern "C" type A; extern "C" fn make() -> A; #[export] fn acquire() -> A { return make(); }"#,
            "move types cannot be used in exported function types at the external C boundary",
        ),
    ] {
        let path = directory(name).join("main.cyt");
        fs::write(&path, format!("{source} fn main() {{}}")).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
            .arg(&path)
            .output()
            .unwrap();
        fs::write(path.with_extension("stdout"), &output.stdout).unwrap();
        fs::write(path.with_extension("stderr"), &output.stderr).unwrap();
        fs::write(path.with_extension("exit"), output.status.to_string()).unwrap();
        assert_eq!(output.status.code(), Some(1), "{name}");
        assert!(output.stdout.is_empty(), "{name}");
        let error = String::from_utf8(output.stderr).unwrap();
        let messages: Vec<_> = error
            .lines()
            .filter_map(|line| line.strip_prefix("error: "))
            .collect();
        assert_eq!(messages, [message], "{name}: {error}");
    }
}

#[test]
fn external_owned_declarations_keep_nominal_signature_identity() {
    for prefix in ["", "struct Marker<T> {}"] {
        for (name, declaration, message) in [
            (
                "same",
                r#"extern "C" type A; extern "C" fn consume(value: A);"#,
                None,
            ),
            (
                "different-argument",
                r#"extern "C" type B; extern "C" fn consume(value: B);"#,
                Some("consume"),
            ),
            (
                "owned-versus-mutable",
                r#"extern "C" type A; extern "C" fn consume(value: &mut A);"#,
                Some("consume"),
            ),
            (
                "shared-versus-mutable",
                r#"extern "C" type A; extern "C" fn borrow(value: &mut A);"#,
                Some("borrow"),
            ),
            (
                "different-return",
                r#"extern "C" type B; extern "C" fn acquire() -> B;"#,
                Some("acquire"),
            ),
        ] {
            let name = format!("nominal-{name}-{}", prefix.len());
            let dir = directory(&name);
            fs::write(dir.join("support.cyt"), declaration).unwrap();
            let source = format!(
                r#"
import support;
{prefix}
extern "C" type A;
extern "C" fn consume(value: A);
extern "C" fn acquire() -> A;
extern "C" fn borrow(value: &A);
fn main() {{}}
"#
            );
            if let Some(symbol) = message {
                let path = dir.join("main.cyt");
                fs::write(&path, source).unwrap();
                let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
                    .arg(&path)
                    .output()
                    .unwrap();
                fs::write(path.with_extension("stdout"), &output.stdout).unwrap();
                fs::write(path.with_extension("stderr"), &output.stderr).unwrap();
                fs::write(path.with_extension("exit"), output.status.to_string()).unwrap();
                assert_eq!(output.status.code(), Some(1));
                assert!(output.stdout.is_empty());
                let error = String::from_utf8(output.stderr).unwrap();
                let messages: Vec<_> = error
                    .lines()
                    .filter_map(|line| line.strip_prefix("error: "))
                    .collect();
                assert_eq!(
                    messages,
                    [format!(
                        "extern \"C\" function `{symbol}` has a conflicting signature with an earlier declaration"
                    )],
                    "{error}"
                );
            } else {
                let c = emit(&name, &source);
                assert_eq!(c.matches("void consume(").count(), 1, "{c}");
                compile_c(&name, &c);
            }
        }
    }
}

#[test]
fn external_owned_handles_match_fixed_header_and_run() {
    for (name, prefix) in [
        ("extern-owned", ""),
        ("extern-owned-generic", "struct Marker<T> {}"),
    ] {
        let c = emit(
            name,
            &format!(
                r#"
{prefix}
extern "C" type cia_counter;
extern "C" fn cia_counter_free(counter: cia_counter);
extern "C" fn owned_fixture_new() -> cia_counter;
extern "C" fn owned_fixture_consume(counter: cia_counter);
extern "C" fn owned_fixture_live() -> c_int;
fn compatible_free(counter: cia_counter) {{ cia_counter_free(counter); }}
fn relay(counter: cia_counter) -> cia_counter {{ return counter; }}
fn main() -> i32 {{
    let counter = relay(owned_fixture_new());
    if owned_fixture_live() as i32 != 1 {{ return 1; }}
    owned_fixture_consume(counter);
    if owned_fixture_live() as i32 != 0 {{ return 2; }}
    return 0;
}}
"#
            ),
        );
        assert_eq!(c.matches("struct cia_counter;").count(), 1, "{c}");
        let library = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/c_interop/library");
        let dir = directory(name);
        let path = dir.join("generated.c");
        fs::write(
            &path,
            format!(
                r#"
#include "cia.h"
#include <stdlib.h>
{c}
struct cia_counter {{ int value; }};
static struct cia_counter fixture;
static int fixture_live;
struct cia_counter * owned_fixture_new(void) {{
    if (fixture_live != 0) abort();
    fixture_live = 1;
    return &fixture;
}}
void owned_fixture_consume(struct cia_counter *counter) {{
    if (counter != &fixture || fixture_live != 1) abort();
    fixture_live = 0;
}}
int owned_fixture_live(void) {{ return fixture_live; }}
"#
            ),
        )
        .unwrap();
        for compiler in ["gcc", "clang"] {
            let executable = dir.join(format!("{compiler}.exe"));
            let mut command = Command::new(compiler);
            command
                .args(["-std=c11", "-Werror", "-I"])
                .arg(&library)
                .arg(&path)
                .arg(library.join("cia.c"))
                .arg("-o")
                .arg(&executable);
            let output = command.output().unwrap();
            fs::write(
                dir.join(format!("{compiler}.log")),
                format!(
                    "command: {command:?}\nexit: {}\n{}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ),
            )
            .unwrap();
            assert!(
                output.status.success(),
                "{compiler}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let output = Command::new(&executable).output().unwrap();
            fs::write(
                dir.join(format!("{compiler}-run.log")),
                format!(
                    "command: {}\nexit: {}\nstdout: {}\nstderr: {}",
                    executable.display(),
                    output.status,
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                ),
            )
            .unwrap();
            assert_eq!(output.status.code(), Some(0), "{compiler}: {output:?}");
            assert!(output.stdout.is_empty());
            assert!(output.stderr.is_empty());
        }
    }
}

#[test]
fn external_borrowed_handles_match_fixed_header_and_run() {
    for (name, prefix) in [
        ("extern-borrowed", ""),
        ("extern-borrowed-generic", "struct Marker<T> {}"),
    ] {
        let c = emit(
            name,
            &format!(
                r#"
{prefix}
extern "C" type cia_counter;
extern "C" fn cia_counter_get(counter: &cia_counter) -> c_int;
extern "C" fn cia_counter_add(counter: &mut cia_counter, delta: c_int) -> c_int;
extern "C" fn borrowed_fixture_new() -> cia_counter;
extern "C" fn borrowed_fixture_consume(counter: cia_counter);
extern "C" fn borrowed_fixture_step(step: c_int) -> c_int;
extern "C" fn borrowed_fixture_ordered(first: c_int, counter: &mut cia_counter, last: c_int) -> c_int;
fn read(counter: &cia_counter) -> i32 {{ return cia_counter_get(&counter) as i32; }}
fn update(counter: &mut cia_counter) -> i32 {{ return cia_counter_add(&mut counter, 3 as c_int) as i32; }}
fn forward(counter: &mut cia_counter) -> i32 {{
    if read(&counter) as i32 != 7 {{ return 1; }}
    if update(&mut counter) as i32 != 10 {{ return 2; }}
    return 0;
}}
fn main() -> i32 {{
    let mut counter = borrowed_fixture_new();
    if cia_counter_get(&counter) as i32 != 4 {{ return 1; }}
    if cia_counter_add(&mut counter, 3 as c_int) as i32 != 7 {{ return 2; }}
    if forward(&mut counter) as i32 != 0 {{ return 3; }}
    if borrowed_fixture_ordered(borrowed_fixture_step(1 as c_int), &mut counter, borrowed_fixture_step(2 as c_int)) as i32 != 12 {{ return 4; }}
    if read(&counter) as i32 != 12 {{ return 5; }}
    borrowed_fixture_consume(counter);
    return 0;
}}
"#
            ),
        );
        assert!(c.contains("const struct cia_counter *counter"), "{c}");
        assert!(c.contains("struct cia_counter * const *counter"), "{c}");
        assert!(c.contains("struct cia_counter * *counter"), "{c}");
        let library = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/c_interop/library");
        let dir = directory(name);
        let path = dir.join("generated.c");
        fs::write(&path, format!(r#"
#include "cia.h"
#include <stdlib.h>
{c}
struct cia_counter {{ int value; }};
static struct cia_counter fixture;
static int fixture_live;
static int fixture_order;
struct cia_counter *borrowed_fixture_new(void) {{
    if (fixture_live != 0) abort();
    fixture_live = 1;
    fixture.value = 4;
    return &fixture;
}}
void borrowed_fixture_consume(struct cia_counter *counter) {{
    if (counter != &fixture || fixture_live != 1 || fixture.value != 12 || fixture_order != 2) abort();
    fixture_live = 0;
}}
int borrowed_fixture_step(int step) {{
    if (step != fixture_order + 1 || fixture.value != 10) abort();
    fixture_order = step;
    return step;
}}
int borrowed_fixture_ordered(int first, struct cia_counter *counter, int last) {{
    if (first != 1 || last != 2 || fixture_order != 2 || counter != &fixture) abort();
    return cia_counter_add(counter, 2);
}}
"#)).unwrap();
        for compiler in ["gcc", "clang"] {
            let executable = dir.join(format!("{compiler}.exe"));
            let mut command = Command::new(compiler);
            command
                .args(["-std=c11", "-Werror", "-I"])
                .arg(&library)
                .arg(&path)
                .arg(library.join("cia.c"))
                .arg("-o")
                .arg(&executable);
            let output = command.output().unwrap();
            fs::write(
                dir.join(format!("{compiler}.log")),
                format!(
                    "command: {command:?}\nexit: {}\n{}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ),
            )
            .unwrap();
            assert!(
                output.status.success(),
                "{compiler}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let output = Command::new(&executable).output().unwrap();
            fs::write(
                dir.join(format!("{compiler}-run.log")),
                format!(
                    "command: {}\nexit: {}\nstdout: {}\nstderr: {}",
                    executable.display(),
                    output.status,
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                ),
            )
            .unwrap();
            assert_eq!(output.status.code(), Some(0), "{compiler}: {output:?}");
            assert!(output.stdout.is_empty());
            assert!(output.stderr.is_empty());
        }
    }
}

#[test]
fn nullable_external_results_convert_once_with_ordered_and_long_calls() {
    for (name, generic) in [("nullable", false), ("nullable-generic", true)] {
        let long = (0..70).fold("0".to_owned(), |inner, _| format!("nullable_step({inner})"));
        let relay = if generic {
            "fn relay<T>(value: T) -> T { return value; } fn obtain<T>(value: T) -> std.Option<cia_counter> { return cia_counter_new(-1 as c_int); }"
        } else {
            "fn relay(value: std.Option<cia_counter>) -> std.Option<cia_counter> { return value; } fn obtain(value: i32) -> std.Option<cia_counter> { return cia_counter_new(-1 as c_int); }"
        };
        let forward = if generic {
            "relay::<std.Option<cia_counter>>"
        } else {
            "relay"
        };
        let obtain = if generic { "obtain::<i32>" } else { "obtain" };
        let c = emit(
            name,
            &format!(
                r#"
import std;
extern "C" type cia_counter;
extern "C" fn cia_counter_new(initial: c_int) -> std.Option<cia_counter>;
extern "C" fn cia_counter_free(counter: cia_counter);
extern "C" fn cia_counter_get(counter: &cia_counter) -> c_int;
extern "C" fn nullable_step(value: i32) -> i32;
extern "C" fn nullable_long(value: i32) -> std.Option<cia_counter>;
extern "C" fn nullable_ordered(first: i32, last: i32) -> std.Option<cia_counter>;
extern "C" fn nullable_check() -> c_int;
{relay}
fn consume(value: std.Option<cia_counter>) -> i32 {{
    match (value) {{
        std.Option::Some(counter) => {{
            let result = cia_counter_get(&counter) as i32;
            cia_counter_free(counter);
            return result;
        }},
        std.Option::None() => {{ return -1; }}
    }}
}}
fn main() -> i32 {{
    if consume({forward}(nullable_long({long}))) != 70 {{ return 1; }}
    if consume(nullable_ordered(nullable_step(70), nullable_step(71))) != 72 {{ return 2; }}
    match ({obtain}(1)) {{
        std.Option::Some(counter) => {{ cia_counter_free(counter); return 3; }},
        std.Option::None() => {{}}
    }}
    if nullable_check() as i32 != 1 {{ return 4; }}
    return 0;
}}
"#
            ),
        );
        assert!(
            c.contains("extern struct cia_counter * cia_counter_new("),
            "{c}"
        );
        assert!(
            c.contains("extern struct cia_counter * nullable_ordered("),
            "{c}"
        );
        let library = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/c_interop/library");
        let dir = directory(name);
        let path = dir.join("generated.c");
        fs::write(&path, format!(r#"
#include "cia.h"
#include <stdlib.h>
{c}
struct cia_counter {{ int value; }};
static struct cia_counter fixture;
static int calls, steps, frees, alive;
struct cia_counter * cia_counter_new(int initial) {{
    ++calls;
    if (initial == -1) {{ if (calls != 3 || alive || frees != 2) abort(); return 0; }}
    if (alive || (calls == 1 && (steps != 70 || initial != 70)) || (calls == 2 && (steps != 72 || initial != 72))) abort();
    alive = 1; fixture.value = initial; return &fixture;
}}
void cia_counter_free(struct cia_counter *counter) {{ if (counter != &fixture || !alive) abort(); alive = 0; ++frees; }}
int cia_counter_get(const struct cia_counter *counter) {{ if (counter != &fixture || !alive) abort(); return counter->value; }}
struct cia_counter *nullable_long(int32_t value) {{ return cia_counter_new(value); }}
int32_t nullable_step(int32_t value) {{ if (value != steps || alive) abort(); return ++steps; }}
struct cia_counter * nullable_ordered(int32_t first, int32_t last) {{ if (first != 71 || last != 72 || steps != 72) abort(); return cia_counter_new(last); }}
int nullable_check(void) {{ return calls == 3 && steps == 72 && frees == 2 && alive == 0; }}
"#)).unwrap();
        for compiler in ["gcc", "clang"] {
            let executable = dir.join(format!("{compiler}.exe"));
            let mut command = Command::new(compiler);
            command
                .args(["-std=c11", "-Werror", "-I"])
                .arg(&library)
                .arg(&path)
                .arg("-o")
                .arg(&executable);
            let output = command.output().unwrap();
            fs::write(
                dir.join(format!("{compiler}.log")),
                format!(
                    "command: {command:?}\nexit: {}\n{}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                ),
            )
            .unwrap();
            assert!(
                output.status.success(),
                "{compiler}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            let output = Command::new(&executable).output().unwrap();
            fs::write(
                dir.join(format!("{compiler}-run.log")),
                format!(
                    "command: {}\nexit: {}\nstdout: {}\nstderr: {}",
                    executable.display(),
                    output.status,
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                ),
            )
            .unwrap();
            assert_eq!(output.status.code(), Some(0), "{compiler}: {output:?}");
        }
    }
}

#[test]
fn nullable_helpers_follow_retained_calls_and_canonical_externs() {
    let dir = directory("nullable-imports");
    fs::write(
        dir.join("support.cyt"),
        r#"
import std;
extern "C" type Handle;
extern "C" type Unused;
extern "C" fn acquire() -> std.Option<Handle>;
extern "C" fn unused() -> std.Option<Unused>;
pub fn relay() -> std.Option<Handle> { return acquire(); }
fn ignored() { let result = unused(); }
"#,
    )
    .unwrap();
    let c = emit(
        "nullable-imports",
        r#"
import std;
import support;
extern "C" type Handle;
extern "C" fn acquire() -> std.Option<Handle>;
fn cytlus_nullable_opaque_0() {}
fn main() { let a = acquire(); let b = support.relay(); }
"#,
    );
    assert_eq!(
        c.matches("extern struct Handle * acquire(void);").count(),
        1,
        "{c}"
    );
    assert_eq!(
        c.lines()
            .filter(|line| line.starts_with("static ") && line.contains(" != 0 ? "))
            .count(),
        1,
        "{c}"
    );
    assert!(!c.contains("Unused"), "{c}");
    assert!(c.contains("cytlus_nullable_opaque_0_0("), "{c}");
    compile_c("nullable-imports", &c);

    fs::write(
        dir.join("support.cyt"),
        r#"
import std;
extern "C" type Handle;
extern "C" fn acquire() -> std.Option<Handle>;
fn ignored() { let result = acquire(); }
pub fn retained() {}
"#,
    )
    .unwrap();
    let c = emit(
        "nullable-imports",
        "import support; fn main() { support.retained(); }",
    );
    assert!(!c.contains("nullable_opaque"), "{c}");
    assert!(!c.contains("Handle"), "{c}");
    compile_c("nullable-unused", &c);
    let c = emit(
        "nullable-closure",
        r#"
import std;
extern "C" type Handle;
extern "C" fn acquire() -> std.Option<Handle>;
fn main() { let f = fn() -> Unit { let value = acquire(); }; f(); }
"#,
    );
    assert_eq!(
        c.lines()
            .filter(|line| line.starts_with("static ") && line.contains(" != 0 ? "))
            .count(),
        1,
        "{c}"
    );
    compile_c("nullable-closure", &c);
}

#[test]
fn nullable_values_require_match_before_handle_arguments() {
    for (name, parameter, argument) in [
        ("owned", "Handle", "value"),
        ("shared", "&Handle", "&value"),
        ("mutable", "&mut Handle", "&mut value"),
    ] {
        let source = format!(
            r#"import std; extern "C" type Handle; extern "C" fn acquire() -> std.Option<Handle>; fn take(value: {parameter}) {{}} fn main() {{ let mut value = acquire(); take({argument}); }}"#
        );
        let path = directory(&format!("nullable-negative-{name}")).join("main.cyt");
        fs::write(&path, &source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_cytlusc"))
            .arg(&path)
            .output()
            .unwrap();
        fs::write(path.with_extension("stderr"), &output.stderr).unwrap();
        fs::write(path.with_extension("stdout"), &output.stdout).unwrap();
        fs::write(path.with_extension("exit"), output.status.to_string()).unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        let messages: Vec<_> = error
            .lines()
            .filter_map(|line| line.strip_prefix("error: "))
            .collect();
        assert_eq!(messages.len(), 1, "{name}: {error}");
        assert_eq!(
            messages,
            ["expected `Handle`, found `std.Option<Handle>`"],
            "{name}: {error}"
        );
        let column = source.rfind(argument).unwrap() + 1;
        assert!(
            error.contains(&format!("main.cyt:1:{column}")),
            "{name}: {error}"
        );
    }
}
