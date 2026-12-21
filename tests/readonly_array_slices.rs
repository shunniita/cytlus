use cytlus::diagnostic::Span;
use cytlus::lexer::Lexer;
use cytlus::parser::Parser;
use cytlus::types::TypeSyntax;
use cytlus::{CompileInput, compile};

#[test]
fn slice_cli_and_generated_c_obey_runtime_contracts() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = std::process::Command::new("python")
        .arg(root.join("tests/readonly_array_slices/runtime.py"))
        .arg(env!("CARGO_BIN_EXE_cytlusc"))
        .arg(root.join("target/test-logs/readonly-array-slices-task6/runtime"))
        .output()
        .expect("Python, GCC and Clang are required for slice execution tests");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn slice_borrows_capture_descriptors_and_original_storage() {
    let c = compile(CompileInput {
        source_name: "slices.cyt",
        source: "extern \"C\" fn tick() -> i32; fn take(xs: &[i32], n: i32) -> i32 { return xs[0] + n; } #[export] fn entry() -> i32 { let matrix: [[i32; 2]; 2] = [[4, 7], [11, 13]]; return take(&matrix[tick()], tick()); }",
    }).unwrap();
    assert!(c.contains("cytlus_slice_0 cytlus_temp"), "{c}");
    assert!(c.contains("const cytlus_array_i32_2 *cytlus_temp"), "{c}");
    assert!(c.contains(".cytlus_data = (*cytlus_temp"), "{c}");
    assert!(c.contains(".cytlus_len = 2"), "{c}");
    assert!(!c.contains("cytlus_array_i32_2 cytlus_temp"), "{c}");
    assert!(!c.contains("malloc(") && !c.contains("memcpy("), "{c}");
}

#[test]
fn slice_declarations_compile_through_the_public_entry() {
    for source in [
        "fn unused(xs: &[i32]) {} fn main() {}",
        "fn unused<U>(xs: &[i32], u: U) {} fn main() {}",
        "struct Box<T> { value: T } fn unused(xs: &[Box<i32>]) {} fn main() {}",
    ] {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}: {:?}",
            parser.diagnostics
        );
        assert!(
            matches!(&program.functions[0].params[0].param_type, TypeSyntax::Reference { referent, .. } if matches!(&**referent, TypeSyntax::Slice { .. }))
        );
        compile(CompileInput {
            source_name: "slices.cyt",
            source,
        })
        .unwrap_or_else(|diagnostics| panic!("{source}: {diagnostics:?}"));
    }
}

#[test]
fn parser_preserves_slice_reference_and_element_spans() {
    let source = "fn f(xs: &[[i32; 2]], fixed: &[i32; 3], mutable: &mut [str]) {}";
    let mut parser = Parser::new(Lexer::new(source.into()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let syntax = &program.functions[0].params[0].param_type;
    let TypeSyntax::Reference {
        referent,
        amp_span,
        mut_span,
        span,
    } = syntax
    else {
        panic!("{syntax:?}")
    };
    assert_eq!(*amp_span, Span::new(9, 10));
    assert!(mut_span.is_none());
    assert_eq!(&source[span.start..span.end], "&[[i32; 2]]");
    let TypeSyntax::Slice { element, span } = &**referent else {
        panic!("{referent:?}")
    };
    assert_eq!(&source[span.start..span.end], "[[i32; 2]]");
    assert!(
        matches!(&**element, TypeSyntax::Array { length, .. } if length.literal_magnitude().unwrap().value() == 2)
    );
    assert!(
        matches!(&program.functions[0].params[1].param_type, TypeSyntax::Reference { referent, .. } if matches!(&**referent, TypeSyntax::Array { .. }))
    );
    assert!(
        matches!(&program.functions[0].params[2].param_type, TypeSyntax::Reference { mut_span: Some(_), referent, .. } if matches!(&**referent, TypeSyntax::Slice { .. }))
    );
}

#[test]
fn invalid_slice_declarations_report_at_the_declaration() {
    for (declaration, expected, needle) in [
        (
            "extern \"C\" fn f(xs: &[i32]);",
            "slice parameter `xs` of an external C function needs a length parameter marked `#[length_of(xs)]`",
            "&[i32]",
        ),
        (
            "#[export] fn f(xs: &[i32]) {}",
            "slice parameters cannot be used at the external C boundary",
            "&",
        ),
        (
            "fn f<T>(xs: &[T]) {}",
            "slice element types cannot depend on type parameters",
            "[T]",
        ),
        (
            "struct Box<T> { value: T } fn f<T>(xs: &[Box<T>]) {}",
            "slice element types cannot depend on type parameters",
            "[Box<T>]",
        ),
        (
            "fn f(xs: &[Unit]) {}",
            "`Unit` is not allowed in this type position",
            "Unit",
        ),
        (
            "fn f(xs: &[Missing]) {}",
            "undefined type name `Missing`",
            "Missing",
        ),
        (
            "fn f(xs: &[[i32; 0]]) {}",
            "an array type cannot declare zero elements",
            "0",
        ),
        (
            "#[move] struct Resource { value: i32 } fn f(xs: &[Resource]) {}",
            "array element types cannot contain move types",
            "[Resource]",
        ),
        (
            "fn f(xs: &[[i64; 9223372036854775807]]) {}",
            "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
            "[i64; 9223372036854775807]",
        ),
        (
            "fn f() -> &[i32] { }",
            "reference types are only allowed as function parameter types",
            "&",
        ),
        (
            "struct Holder { value: &[i32] }",
            "reference types are only allowed as function parameter types",
            "&",
        ),
        (
            "fn f() { let xs: &[i32] = 1; }",
            "reference types are only allowed as function parameter types",
            "&",
        ),
        (
            "enum Holder { Value(&[i32]) }",
            "reference types are only allowed as function parameter types",
            "&",
        ),
        (
            "fn f<T>(x: T) {} fn caller() { f::<&[i32]>(1); }",
            "reference types are only allowed as function parameter types",
            "&",
        ),
        (
            "fn f(xs: &&[i32]) {}",
            "references to references are not allowed",
            "&&",
        ),
    ] {
        for prefix in ["", "struct ForceGeneric<T> { value: T } "] {
            let source = format!("{prefix}{declaration} fn main() {{}}");
            let diagnostics = compile(CompileInput {
                source_name: "slices.cyt",
                source: &source,
            })
            .expect_err("invalid declarations must not produce C")
            .diagnostics;
            let start = source.find(needle).unwrap();
            if expected.starts_with("object size exceeds") {
                assert_eq!(
                    diagnostics.len(),
                    1,
                    "an oversized element has one declaration error: {source}: {diagnostics:?}"
                );
            }
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message == expected && d.span.start == start),
                "{source}\nexpected {expected} at {start}, got {diagnostics:?}"
            );
        }
    }
}

#[test]
fn concrete_calls_cannot_erase_slice_element_parameter_dependencies() {
    for element in ["T", "Box<T>", "[T; 2]"] {
        let source = format!(
            "struct Box<V> {{ value: V }} fn f<T>(xs: &[{element}]) {{}} fn main() {{ let a: [i32; 1] = [1]; f::<i32>(&a); }}"
        );
        let failure = compile(CompileInput {
            source_name: "slices.cyt",
            source: &source,
        })
        .expect_err("substitution must not permit parameter-dependent slices");
        let start = source.find(&format!("[{element}]")).unwrap();
        assert!(
            failure.diagnostics.iter().any(|d| d.message
                == "slice element types cannot depend on type parameters"
                && d.span.start == start),
            "{source}: {:?}",
            failure.diagnostics
        );
    }
}

#[test]
fn slice_element_visibility_is_checked_inside_aggregates_and_type_arguments() {
    for element in ["Secret", "[Secret; 2]", "(Secret, i32)", "Box<Secret>"] {
        let mut sources = cytlus::modules::InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import library; fn main() {}");
        let box_definition = if element == "Box<Secret>" {
            "pub struct Box<T> {}"
        } else {
            ""
        };
        sources.add_file("library.cyt", format!("struct Secret {{ value: i32 }} {box_definition} pub fn expose(xs: &[{element}]) {{}}"));
        let failure = cytlus::compile_program("root.cyt", &sources, cytlus::TargetProfile::Hosted)
            .expect_err("private slice elements must not escape");
        assert!(
            failure.diagnostics.iter().any(|d| d.message
                == "struct `Secret` is not public and cannot be used in a public declaration"),
            "{element}: {:?}",
            failure.diagnostics
        );
    }
}

#[test]
fn bare_nested_and_malformed_arrays_keep_the_old_syntax_diagnostics() {
    for (ty, message, found) in [
        (
            "[i32]",
            "expected `;` after the array element type, found `]`",
            "]",
        ),
        (
            "&[[i32]]",
            "expected `;` after the array element type, found `]`",
            "]",
        ),
        (
            "&[i32 2]",
            "expected `;` after the array element type, found `2`",
            "2",
        ),
        ("&[i32;]", "expected an array size, found `]`", "]"),
        (
            "&[i32; 2",
            "expected `]` to close the array type, found `)`",
            ")",
        ),
    ] {
        let source = format!("fn f(xs: {ty}) {{}}");
        let mut parser = Parser::new(Lexer::new(source.clone()));
        parser.parse_program();
        let start = if found == "2" {
            source.rfind(found).unwrap()
        } else {
            source.find(found).unwrap()
        };
        assert_eq!(parser.diagnostics[0].message, message, "{source}");
        assert_eq!(
            parser.diagnostics[0].span,
            Span::new(start, start + found.len()),
            "{source}"
        );
    }
}

#[test]
fn invalid_slice_uses_report_source_errors_in_both_profiles() {
    for (body, message) in [
        (
            "let copy = xs;",
            "a slice parameter cannot be used as a value",
        ),
        ("xs[-1];", "slice index `-1` cannot be negative"),
        ("xs[true];", "an array index does not accept `bool`"),
        (
            "read(&xs.len);",
            "reference argument requires a place; slice length is not a place",
        ),
        (
            "xs[0] = 1;",
            "cannot assign to a field or element of parameter `xs`; parameters are immutable",
        ),
    ] {
        let source =
            format!("fn read(x: &i64) {{}} fn unused(xs: &[i32]) {{ {body} }} fn main() {{}}");
        for profile in [
            cytlus::TargetProfile::Hosted,
            cytlus::TargetProfile::Freestanding,
        ] {
            let failure = cytlus::compile_with_profile(
                CompileInput {
                    source_name: "slices.cyt",
                    source: &source,
                },
                profile,
            )
            .expect_err("invalid slice operations must not emit C");
            assert_eq!(
                failure.diagnostics.len(),
                1,
                "{source}: {:?}",
                failure.diagnostics
            );
            assert_eq!(failure.diagnostics[0].message, message);
        }
    }
}
