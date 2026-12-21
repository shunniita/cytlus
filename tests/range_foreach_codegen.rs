use cytlus::{CompileInput, TargetProfile, compile_with_profile};
use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

fn execute(
    case: &str,
    source: &str,
    harness: &str,
    profile: TargetProfile,
) -> std::process::Output {
    let directory = std::env::current_dir()
        .unwrap()
        .join("target/test-logs/range-foreach")
        .join(format!("{case}-{profile:?}-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("source.cyt"), source).unwrap();
    let c = compile_with_profile(
        CompileInput {
            source_name: "range.cyt",
            source,
        },
        profile,
    )
    .unwrap_or_else(|failure| panic!("{:?}", failure.diagnostics));
    let input = directory.join("generated.c");
    fs::write(&input, format!("{c}\n{harness}\n")).unwrap();
    let executable = directory.join("range.exe");
    let mut previous: Option<std::process::Output> = None;
    for compiler in ["gcc", "clang"] {
        let mut command = Command::new(compiler);
        command
            .args([
                "-std=c99",
                "-O2",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic-errors",
            ])
            .arg(&input)
            .arg("-o")
            .arg(&executable);
        fs::write(
            directory.join(format!("{compiler}.build.command.txt")),
            format!("{command:?}"),
        )
        .unwrap();
        let build = command
            .output()
            .unwrap_or_else(|error| panic!("{compiler}: {error}"));
        fs::write(
            directory.join(format!("{compiler}.build.exit.log")),
            build.status.to_string(),
        )
        .unwrap();
        fs::write(
            directory.join(format!("{compiler}.build.stdout.log")),
            &build.stdout,
        )
        .unwrap();
        fs::write(
            directory.join(format!("{compiler}.build.stderr.log")),
            &build.stderr,
        )
        .unwrap();
        assert!(
            build.status.success(),
            "{compiler}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let stdout_path = directory.join(format!("{compiler}.run.stdout.log"));
        let stderr_path = directory.join(format!("{compiler}.run.stderr.log"));
        let stdout = fs::File::create(&stdout_path).unwrap();
        let stderr = fs::File::create(&stderr_path).unwrap();
        let mut child = Command::new(&executable)
            .stdout(stdout)
            .stderr(stderr)
            .spawn()
            .unwrap();
        let start = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if start.elapsed() > Duration::from_secs(5) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("range timed out: {directory:?}");
            }
            thread::sleep(Duration::from_millis(10));
        };
        let output = std::process::Output {
            status,
            stdout: fs::read(stdout_path).unwrap(),
            stderr: fs::read(stderr_path).unwrap(),
        };
        fs::write(
            directory.join(format!("{compiler}.run.exit.log")),
            status.to_string(),
        )
        .unwrap();
        if let Some(previous) = &previous {
            assert_eq!(output.status, previous.status);
            assert_eq!(output.stdout, previous.stdout);
        }
        previous = Some(output);
    }
    previous.unwrap()
}

#[test]
fn array_foreach_snapshots_values_once_and_preserves_nested_elements() {
    let source = r#"
extern "C" fn mark(value: i32);
fn make() -> [i32; 3] { mark(90); return [1, 2, 3]; }
fn first(value: &i32) -> i32 { return value; }
#[export] fn run() {
    for item in make() { mark(first(&item)); defer mark(item + 10); }
    let mut items: [i32; 3] = [4, 5, 6];
    for item in items { items[1] = 99; mark(item); }
    mark(items[1]);
    let mut grid: [[i32; 2]; 2] = [[7, 8], [9, 10]];
    for row in grid {
        grid[1][0] = 99;
        for item in row { mark(item); }
        mark(row[1]);
    }
    mark(grid[1][0]);
}
"#;
    let harness = "#include <stdio.h>\n#include <stdlib.h>\nvoid mark(i32 v) { printf(\"%d,\", v); }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { run(); return 0; }";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = execute("array-snapshots", source, harness, profile);
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "90,1,11,2,12,3,13,4,5,6,99,7,8,8,9,10,10,99,"
        );
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn array_foreach_bindings_support_fields_indices_references_shadowing_and_generics() {
    let source = r#"
extern "C" fn mark(value: i32);
extern "C" fn index(value: i32) -> i32;
struct Cell { values: [i32; 2] }
fn make() -> [Cell; 2] {
    mark(80);
    return [Cell { values: [11, 12] }, Cell { values: [13, 14] }];
}
fn read(values: &[i32; 2]) -> i32 { return values[1]; }
fn read_cell(value: &Cell) -> i32 { return value.values[0]; }
fn walk<T>(items: [T; 2]) {
    for item in items { mark(60); }
}
fn generic<T>(items: [T; 2], fallback: T) -> T {
    for items in items {
        return items;
    }
    return fallback;
}
fn borrowed(items: &[Cell; 2]) {
    for item in items { mark(read_cell(&item)); mark(read(&item.values)); }
}
#[export] fn run() {
    let item: [Cell; 2] = make();
    for item in item {
        mark(item.values[index(0)]);
        mark(read(&item.values));
        for item in item.values { mark(item); }
    }
    borrowed(&item);
    let grid: [[i32; 2]; 2] = [[21, 22], [23, 24]];
    let row: [i32; 2] = generic::<[i32; 2]>(grid, grid[1]);
    mark(row[0]); mark(row[1]);
    let cells: [Cell; 2] = make();
    walk::<Cell>(cells); walk::<[i32; 2]>(grid);
    let cell: Cell = generic::<Cell>(cells, cells[1]);
    mark(cell.values[0]);
    let small: [i8; 2] = [31, 32];
    mark(generic::<i8>(small, 0) as i32);
    let wide: [i16; 2] = [41, 42];
    mark(generic::<i16>(wide, 0) as i32);
    for row in grid { mark(read(&row)); mark(row[index(0)]); }
    mark(item[index(1)].values[index(0)]);
}
"#;
    let harness = "#include <stdio.h>\n#include <stdlib.h>\nvoid mark(i32 v) { printf(\"%d,\", v); }\ni32 index(i32 v) { printf(\"i%d,\", v); return v; }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { run(); return 0; }";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = execute("array-bindings", source, harness, profile);
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "80,i0,11,12,11,12,i0,13,14,13,14,11,12,13,14,21,22,80,60,60,60,60,11,31,41,22,i0,21,24,i0,23,i1,i0,13,"
        );
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn array_foreach_headers_preserve_projection_order_and_reference_snapshots() {
    let source = r#"
extern "C" fn mark(value: i32);
extern "C" fn index(value: i32) -> i32;
struct Holder { grid: [[i32; 2]; 2] }
fn make() -> Holder {
    mark(70);
    return Holder { grid: [[1, 2], [3, 4]] };
}
fn mutate(items: &mut [i32; 2]) {
    for item in items { items[1] = 99; mark(item); }
}
#[export] fn run() {
    for item in make().grid[index(1)] { mark(item); }
    for item in Holder { grid: [[index(5), index(6)], [index(7), index(8)]] }.grid[index(0)] {
        mark(item);
    }
    let holders: [Holder; 1] = [make()];
    for item in holders[index(0)].grid[index(1)] { mark(item); }
    let mut values: [i32; 2] = [9, 10];
    mutate(&mut values); mark(values[1]);
    let flags: [bool; 2] = [true, false];
    for item in flags { if item { mark(1); } else { mark(0); } }
    for item in flags {}
}
"#;
    let harness = "#include <stdio.h>\n#include <stdlib.h>\nvoid mark(i32 v) { printf(\"%d,\", v); }\ni32 index(i32 v) { printf(\"i%d,\", v); return v; }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { run(); return 0; }";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = execute("array-headers", source, harness, profile);
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "70,i1,3,4,i5,i6,i7,i8,i0,5,6,70,i0,i1,3,4,9,10,99,1,0,"
        );
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn integer_ranges_emit_semantic_sequences_and_stop_before_overflow() {
    let mut source = String::from(
        "extern \"C\" fn mark(value: i64); extern \"C\" fn mark_unsigned(value: u64); #[export] fn run() {",
    );
    for ty in ["i8", "i16", "i32", "i64"] {
        source += &format!(
            "for i in 0{ty}..6{ty} step 2{ty} {{ mark(i as i64); }} for i in 5{ty}..0{ty} step -2{ty} {{ mark(i as i64); }}"
        );
    }
    source += "for i in 2..2 {} for i in 2..2 step -1 { mark(99); } for i in 3..0 { mark(99); } for i in 0..3 step -1 { mark(99); } for i in 1..3 { mark(i as i64); }";
    for (ty, max, min) in [
        ("i8", "127", "-128"),
        ("i16", "32767", "-32768"),
        ("i32", "2147483647", "-2147483648"),
        ("i64", "9223372036854775807", "-9223372036854775808"),
    ] {
        source += &format!(
            "for i in ({max}{ty} - 1{ty})..{max}{ty} step 2{ty} {{ mark(i as i64); }} for i in ({min}{ty} + 1{ty})..{min}{ty} step -2{ty} {{ mark(i as i64); }} for i in 1{ty}..{min}{ty} step {min}{ty} {{ mark(i as i64); }}"
        );
    }
    for (ty, max) in [
        ("u8", "255"),
        ("u16", "65535"),
        ("u32", "4294967295"),
        ("u64", "18446744073709551615"),
    ] {
        source += &format!(
            "for i in 0{ty}..6{ty} step 2{ty} {{ mark_unsigned(i as u64); }} for i in ({max}{ty} - 1{ty})..{max}{ty} step 2{ty} {{ mark_unsigned(i as u64); }}"
        );
    }
    source += "}";
    let harness = "#include <stdio.h>\n#include <stdlib.h>\nvoid mark(i64 v) { printf(\"%lld,\", (long long)v); }\nvoid mark_unsigned(u64 v) { printf(\"%llu,\", (unsigned long long)v); }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { run(); return 0; }";

    let expected = concat!(
        "0,2,4,5,3,1,0,2,4,5,3,1,0,2,4,5,3,1,0,2,4,5,3,1,1,2,",
        "126,-127,1,-127,32766,-32767,1,-32767,2147483646,-2147483647,1,-2147483647,9223372036854775806,-9223372036854775807,1,-9223372036854775807,0,2,4,254,0,2,4,65534,0,2,4,4294967294,0,2,4,18446744073709551614,"
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = execute("sequences", &source, harness, profile);
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn headers_capture_left_to_right_and_bindings_survive_nested_defer_and_references() {
    let source = r#"
extern "C" fn header(value: i32) -> i32;
extern "C" fn mark(value: i32);
fn read(value: &i32) -> i32 { return value; }
fn nested<T>() { if true { for i in 0..2 { mark(i); } } }
fn borrowed(i: &i32) { for i in i..(i + 1) { mark(read(&i)); } mark(i); }
#[export] fn run() -> i32 {
    let i = 7;
    for i in header(0)..header(3) step header(1) {
        mark(read(&i));
        for i in i..(i + 1) { mark(read(&i) + 10); }
        defer mark(read(&i) + 20);
    }
    nested::<i8>(); nested::<i16>();
    borrowed(&i);
    for j in 0..2 { defer mark(j + 30); return i; }
    return 99;
}
"#;
    let harness = "#include <stdio.h>\n#include <stdlib.h>\ni32 header(i32 v) { printf(\"h%d,\", v); return v; }\nvoid mark(i32 v) { printf(\"%d,\", v); }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { printf(\"r%d,\", run()); return 0; }";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = execute("bindings", source, harness, profile);
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "h0,h3,h1,0,10,20,1,11,21,2,12,22,0,1,0,1,7,7,30,r7,"
        );
    }
}

#[test]
fn dynamic_zero_traps_even_for_empty_range_after_all_headers() {
    let source = "extern \"C\" fn header(value: i32) -> i32; extern \"C\" fn mark(value: i32); fn abort() -> i32 { return 1; } fn cytlus_trap_handler() -> i32 { return 1; } #[export] fn run() { for i in header(2)..header(2) step header(0) { mark(abort()); mark(cytlus_trap_handler()); mark(i); } }";
    let harness = "#include <stdio.h>\n#include <stdlib.h>\ni32 header(i32 v) { printf(\"h%d,\", v); fflush(stdout); return v; }\nvoid mark(i32 v) { printf(\"body%d,\", v); }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { run(); puts(\"continued\"); return 0; }";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        for (case, source) in [
            ("zero", source.to_owned()),
            (
                "zero-generic",
                source.replace("#[export] fn run() {", "fn iterate<T>() {")
                    + " #[export] fn run() { iterate::<i8>(); }",
            ),
        ] {
            let output = execute(case, &source, harness, profile);
            assert!(!output.status.success());
            if profile == TargetProfile::Freestanding {
                assert_eq!(output.status.code(), Some(77));
            }
            assert_eq!(String::from_utf8_lossy(&output.stdout), "h2,h2,h0,");
        }
    }
}

#[test]
fn earlier_header_traps_prevent_later_header_effects() {
    let harness = "#include <stdio.h>\n#include <stdlib.h>\ni32 header(i32 v) { printf(\"h%d,\", v); fflush(stdout); return v; }\nvoid mark(i32 v) { printf(\"body%d,\", v); }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { run(); puts(\"continued\"); return 0; }";
    for (case, header, expected) in [
        (
            "start-trap",
            "(header(0) / header(0))..header(2) step header(1)",
            "h0,h0,",
        ),
        (
            "end-trap",
            "header(1)..(header(2) / header(0)) step header(1)",
            "h1,h2,h0,",
        ),
    ] {
        let source = format!(
            "extern \"C\" fn header(value: i32) -> i32; extern \"C\" fn mark(value: i32); #[export] fn run() {{ for i in {header} {{ mark(i); }} }}"
        );
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let output = execute(case, &source, harness, profile);
            assert!(!output.status.success());
            if profile == TargetProfile::Freestanding {
                assert_eq!(output.status.code(), Some(77));
            }
            assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        }
    }
}

#[test]
fn inclusive_ranges_emit_endpoints_and_stop_normally_at_integer_limits() {
    let mut source = String::from(
        "extern \"C\" fn mark(value: i64); extern \"C\" fn mark_unsigned(value: u64); #[export] fn run() {",
    );
    for ty in ["i8", "i16", "i32", "i64"] {
        source += &format!(
            "for i in 1{ty}..=5{ty} step 2{ty} {{ mark(i as i64); }} for i in 1{ty}..=6{ty} step 2{ty} {{ mark(i as i64); }} for i in 5{ty}..=1{ty} step -2{ty} {{ mark(i as i64); }} for i in 5{ty}..=0{ty} step -2{ty} {{ mark(i as i64); }}"
        );
    }
    source += "for i in 2..=2 { mark(i as i64); } for i in 2..=2 step -1 { mark(i as i64); } for i in 3..=0 { mark(99); } for i in 0..=3 step -1 { mark(99); }";
    for (ty, max, min) in [
        ("i8", "127", "-128"),
        ("i16", "32767", "-32768"),
        ("i32", "2147483647", "-2147483648"),
        ("i64", "9223372036854775807", "-9223372036854775808"),
    ] {
        source += &format!(
            "for i in {max}{ty}..={max}{ty} {{ mark(i as i64); }} for i in {min}{ty}..={min}{ty} step -1{ty} {{ mark(i as i64); }} for i in ({max}{ty} - 1{ty})..={max}{ty} step 2{ty} {{ mark(i as i64); }} for i in ({min}{ty} + 1{ty})..={min}{ty} step -2{ty} {{ mark(i as i64); }} for i in 0{ty}..={min}{ty} step {min}{ty} {{ mark(i as i64); }}"
        );
    }
    for (ty, max) in [
        ("u8", "255"),
        ("u16", "65535"),
        ("u32", "4294967295"),
        ("u64", "18446744073709551615"),
    ] {
        source += &format!(
            "for i in 0{ty}..=2{ty} {{ mark_unsigned(i as u64); }} for i in {max}{ty}..={max}{ty} {{ mark_unsigned(i as u64); }} for i in ({max}{ty} - 1{ty})..={max}{ty} step 2{ty} {{ mark_unsigned(i as u64); }}"
        );
    }
    source += "}";
    let harness = "#include <stdio.h>\n#include <stdlib.h>\nvoid mark(i64 v) { printf(\"%lld,\", (long long)v); }\nvoid mark_unsigned(u64 v) { printf(\"%llu,\", (unsigned long long)v); }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { run(); return 0; }";
    let expected = concat!(
        "1,3,5,1,3,5,5,3,1,5,3,1,1,3,5,1,3,5,5,3,1,5,3,1,1,3,5,1,3,5,5,3,1,5,3,1,1,3,5,1,3,5,5,3,1,5,3,1,2,2,",
        "127,-128,126,-127,0,-128,32767,-32768,32766,-32767,0,-32768,2147483647,-2147483648,2147483646,-2147483647,0,-2147483648,9223372036854775807,-9223372036854775808,9223372036854775806,-9223372036854775807,0,-9223372036854775808,",
        "0,1,2,255,254,0,1,2,65535,65534,0,1,2,4294967295,4294967294,0,1,2,18446744073709551615,18446744073709551614,"
    );
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = execute("inclusive-sequences", &source, harness, profile);
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn inclusive_headers_share_evaluation_binding_defer_and_generic_rules() {
    let source = r#"
extern "C" fn header(value: i32) -> i32;
extern "C" fn mark(value: i32);
fn read(value: &i32) -> i32 { return value; }
fn nested<T>() { if true { for i in 0..=1 { mark(i); } } }
#[export] fn run() -> i32 {
    let i = 7;
    for i in header(1)..=header(3) step header(2) {
        mark(read(&i));
        for j in i..=i { mark(j + 10); }
        defer mark(read(&i) + 20);
    }
    mark(i);
    nested::<i8>(); nested::<i16>();
    for j in 2..=2 { defer mark(j + 30); return i; }
    return 99;
}
"#;
    let harness = "#include <stdio.h>\n#include <stdlib.h>\ni32 header(i32 v) { printf(\"h%d,\", v); return v; }\nvoid mark(i32 v) { printf(\"%d,\", v); }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { printf(\"r%d,\", run()); return 0; }";
    for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
        let output = execute("inclusive-bindings", source, harness, profile);
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "h1,h3,h2,1,11,21,3,13,23,7,0,1,0,1,32,r7,"
        );
    }
}

#[test]
fn inclusive_dynamic_zero_traps_before_equal_or_reverse_range_entry() {
    let harness = "#include <stdio.h>\n#include <stdlib.h>\ni32 header(i32 v) { printf(\"h%d,\", v); fflush(stdout); return v; }\nvoid mark(i32 v) { printf(\"body%d,\", v); }\nvoid cytlus_trap_handler(void) { exit(77); }\nint main(void) { run(); puts(\"continued\"); return 0; }";
    for (case, end, stride, expected) in [
        ("inclusive-zero-equal", 2, "header(0)", "h2,h2,h0,"),
        ("inclusive-zero-reverse", 1, "header(0)", "h2,h1,h0,"),
        (
            "inclusive-zero-arithmetic",
            2,
            "header(1) - header(1)",
            "h2,h2,h1,h1,",
        ),
    ] {
        let source = format!(
            "extern \"C\" fn header(value: i32) -> i32; extern \"C\" fn mark(value: i32); fn iterate<T>() {{ for i in header(2)..=header({end}) step {stride} {{ mark(i); }} }} #[export] fn run() {{ iterate::<i8>(); }}"
        );
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let output = execute(case, &source, harness, profile);
            assert!(!output.status.success());
            if profile == TargetProfile::Freestanding {
                assert_eq!(output.status.code(), Some(77));
            }
            assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
        }
    }
}

#[test]
fn inclusive_ranges_keep_header_and_binding_diagnostics() {
    for (header, body, message, marker) in [
        ("0..=2 step (-0)", "", "range step cannot be zero", "-0"),
        (
            "0i8..=2i16",
            "",
            "range operands must have the same integer type",
            "2i16",
        ),
        (
            "0..=2 step 1.5",
            "",
            "range operands must have the same integer type",
            "1.5",
        ),
        ("0..=2", "i = 1;", "immutable", "i = 1"),
    ] {
        let source = format!("#[export] fn run() {{ for i in {header} {{ {body} }} }}");
        let failure = compile_with_profile(
            CompileInput {
                source_name: "inclusive.cyt",
                source: &source,
            },
            TargetProfile::Hosted,
        )
        .unwrap_err();
        assert!(
            failure
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(message)),
            "{failure:?}"
        );
        if body.is_empty() {
            let start = source.find(marker).unwrap();
            assert!(
                failure.diagnostics.iter().any(|diagnostic| diagnostic.span
                    == cytlus::diagnostic::Span::new(start, start + marker.len())),
                "{failure:?}"
            );
        }
    }
}
