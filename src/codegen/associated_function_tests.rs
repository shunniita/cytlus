use super::*;
use crate::modules::{InMemoryModuleSource, load_for_compilation};
use crate::validated::validate_program;

#[test]
fn type_paths_emit_direct_calls_and_only_reached_definitions() {
    for (import, qualified_call) in [("", ""), ("import library;", "library.Point::pick();")] {
        let root = format!(
            "{import}
             pub struct Point {{}}
             impl Point {{
                 pub fn pick(p: &Self) {{}}
                 pub fn unused() {{}}
             }}
             struct Other {{}}
             impl Other {{ fn pick() {{}} }}
             trait Score {{ fn pick(p: Self); }}
             impl Score for i32 {{ fn pick(p: Self) {{}} }}
             fn pick() {{}}
             fn main() {{
                 let p = Point {{}};
                 Point::pick(&p);
                 p.pick();
                 Other::pick();
                 pick();
                 Score::<i32>::pick(1);
                 {qualified_call}
             }}"
        );
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("main.cyt", &root);
        sources.add_file(
            "library.cyt",
            "pub struct Point {} impl Point { pub fn pick() {} pub fn unused() {} }",
        );
        let (loaded, _) = load_for_compilation("main.cyt", &sources).unwrap();
        let validated = validate_program(&loaded.program).unwrap();
        let mut generator = CodeGenerator::new(&validated);
        if !import.is_empty() {
            generator = generator.with_keep_set(KeepSet::compute(&validated));
        }
        let output = generator.generate();
        let main = output.split_once("void main(void) {\n").unwrap().1;
        let main = main.split_once("\n}").unwrap().0;
        let mut names = std::collections::HashSet::new();
        for (id, function) in validated.defined_functions() {
            let name = generator.names.function_c_name(id);
            assert!(names.insert(name), "duplicate C name: {name}");
            let signature = generator.format_signature(id, &function.params);
            match function.name.value.as_str() {
                "unused" => assert!(!output.contains(&format!("{signature} {{")), "{output}"),
                "pick" => {
                    assert_eq!(
                        output.matches(&format!("{signature} {{")).count(),
                        1,
                        "{output}"
                    );
                    let calls = if signature.contains("const Point *") {
                        2
                    } else {
                        1
                    };
                    assert_eq!(main.matches(&format!("{name}(")).count(), calls, "{main}");
                    if calls == 2 {
                        assert_eq!(main.matches(&format!("{name}(&p)")).count(), 2, "{main}");
                    }
                }
                _ => {}
            }
        }
        assert!(!main.contains("(*"), "{main}");
        assert_eq!(names.len(), if import.is_empty() { 6 } else { 8 });
    }
}

fn after<'a>(c: &'a str, fragment: &str) -> &'a str {
    c.split_once(fragment)
        .unwrap_or_else(|| panic!("missing {fragment:?} in:\n{c}"))
        .1
}

#[test]
fn type_paths_render_checked_addresses_before_later_operands_and_in_cleanups() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "
        import std;
        struct Point { n: i32 }
        impl Point { fn read(p: &Self, n: i32, m: i32) -> i32 { return p.n + n + m; } }
        fn slot() -> i32 { return 0; }
        fn later() -> i32 { return 42; }
        fn plain(points: &[Point; 1]) -> i32 {
            return Point::read(&points[slot()], later(), 0);
        }
        fn expanded(points: &[Point; 1], input: std.Result<i32, i32>, flag: bool) -> std.Result<i32, i32> {
            defer Point::read(&points[slot()], later(), 0);
            errdefer Point::read(&points[slot()], if flag { let x = later() in x } else { 0 }, 0);
            let value = Point::read(&points[slot()], input?, if flag { let x = later() in x } else { 0 });
            return std.Result::<i32, i32>::Ok(value);
        }
        fn main() -> i32 {
            let points: [Point; 1] = [Point { n: 1 }];
            let result = expanded(&points, std.Result::<i32, i32>::Ok(1), true);
            return plain(&points);
        }",
    );
    let (mut loaded, bundled) = load_for_compilation("main.cyt", &sources).unwrap();
    let validated = crate::validated::analyze_loaded(&mut loaded, bundled).unwrap();
    let mut generator = CodeGenerator::new(&validated);
    let c = generator.generate();
    let site = |name| {
        validated
            .defined_functions()
            .find(|(_, function)| function.name.value == name)
            .unwrap()
    };
    let function_body = |name| {
        let (id, function) = site(name);
        let signature = generator.format_signature(id, &function.params);
        after(&c, &format!("{signature} {{\n"))
            .split_once("\n}")
            .unwrap()
            .0
    };
    let target = generator.names.function_c_name(site("read").0);
    let call = format!("{target}(");
    let check = generator.names.index_signed().unwrap();
    let address = |body| {
        after(
            after(body, " = &(*points)."),
            &format!("[{check}(slot(), 1u)]"),
        )
    };

    let plain = function_body("plain");
    assert_eq!(plain.matches("slot()").count(), 1, "{plain}");
    assert!(
        after(address(plain), &call).contains(", later(), 0);"),
        "{plain}"
    );

    let expanded = function_body("expanded");
    let (first_operand, branches) = expanded.split_once(" = input;").unwrap();
    address(first_operand);
    assert!(!first_operand.contains("later()"), "{expanded}");
    let (failure, success) = branches.split_once("return cytlus_return_").unwrap();
    let error_cleanup = after(address(failure), "if (flag) {");
    let always_cleanup = after(after(error_cleanup, "const i32 x = "), &call);
    assert!(
        after(address(always_cleanup), &call).contains(", later(), 0);"),
        "{failure}"
    );
    let success = after(after(success, "if (flag) {"), "const i32 x = ");
    assert!(
        success.contains(&format!("const i32 value = {call}")),
        "{success}"
    );
}
