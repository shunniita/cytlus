use super::*;

pub(super) fn position_allowed(
    position: TypePosition,
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    if matches!(
        position,
        TypePosition::Parameter | TypePosition::BoundaryParameter
    ) {
        return true;
    }
    diagnostics.push(Diagnostic::new(
        "function types are only allowed as ordinary named function parameter types",
        span,
    ));
    false
}

pub(super) fn check_signature(
    syntax: &TypeSyntax,
    ty: &mut ResolvedType,
    copy_value: &impl Fn(&ResolvedType) -> bool,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let (
        TypeSyntax::Function {
            parameters: syntax_params,
            return_type: syntax_return,
            ..
        },
        ResolvedType::Function {
            parameters,
            return_type,
        },
    ) = (syntax, &*ty)
    else {
        return;
    };
    let mut invalid = false;
    for (syntax, ty) in syntax_params
        .iter()
        .zip(parameters)
        .chain(std::iter::once((&**syntax_return, &**return_type)))
    {
        if !ty.contains_unknown() && !copy_value(ty) {
            diagnostics.push(Diagnostic::new(
                "function signature types must be concrete copy values",
                syntax.span(),
            ));
            invalid = true;
        }
    }
    if invalid {
        *ty = ResolvedType::Unknown;
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::{lexer::Lexer, parser::Parser};

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}: {:?}",
            parser.diagnostics
        );
        program
    }

    fn analyze(program: &Program) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
        if program
            .functions
            .iter()
            .any(|f| !f.type_parameters.is_empty())
            || has_generic_calls(program)
        {
            analyze_function_instances(program, None, None).map(|analysis| analysis.semantic)
        } else {
            analyze_for_compilation(program, None)
        }
    }

    #[test]
    fn concrete_callback_declarations_use_the_semantic_pipeline() {
        for source in [
            "fn take(f: fn() -> Unit) {} fn main() {}",
            "struct Phantom<T> {} struct Node { tag: Phantom<Node> } fn take(f: fn(Node) -> Unit) {} fn main() {}",
            "struct Phantom<T> {} struct Left { tag: Phantom<Right> } struct Right { tag: Phantom<Left> } fn take(f: fn(Left) -> Right) {} fn main() {}",
            "struct Point { x: i32 } enum Choice { A, B(i32) } fn take(f: fn(Point, Choice, [bool; 2], (i32, bool), str, f64) -> Point) {} fn main() {}",
            "pub fn take<T>(f: fn(i32) -> Unit, ignored: T) {} fn main() {}",
            "pub fn take<T>(f: fn(i32) -> Unit, ignored: T) {} fn outer(f: fn(i32) -> Unit) { take::<i32>(f, 1); } fn main() {}",
            "struct Marker<T> {} fn take<T>(f: fn(Marker<i32>) -> Marker<bool>, ignored: T) {} fn main() {}",
        ] {
            assert!(
                analyze(&parse(source)).is_ok(),
                "{source}: {:?}",
                analyze(&parse(source)).err()
            );
        }
        for generic in ["", "<T>"] {
            let mut sources = crate::modules::InMemoryModuleSource::new();
            sources.add_file("main.cyt", "import library; fn main() {}");
            sources.add_file("library.cyt", format!("pub struct Marker<V> {{}} pub fn consume{generic}(f: fn(Marker<i32>) -> Unit) {{}}"));
            let loaded = crate::modules::load_program("main.cyt", &sources).unwrap();
            assert!(
                analyze(&loaded.program).is_ok(),
                "{generic}: {:?}",
                analyze(&loaded.program).err()
            );
        }
    }

    fn rejects(source: &str, fragment: &str, message: &str) {
        let diagnostics = analyze(&parse(source)).expect_err(source);
        let start = source.find(fragment).unwrap();
        assert!(
            diagnostics.iter().any(|d| d.message.contains(message)
                && d.span == Span::new(start, start + fragment.len())),
            "{source}: {diagnostics:?}"
        );
        assert!(
            !diagnostics
                .iter()
                .any(|d| d.message.contains("not yet supported")),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn callback_components_reject_invalid_positions_and_nested_callback_types() {
        for generic in [false, true] {
            for (ty, fragment, message) in [
                (
                    "Unit",
                    "Unit",
                    "`Unit` is not allowed in this type position",
                ),
                ("&i32", "&", "reference types are only allowed"),
                ("&[i32]", "&", "reference types are only allowed"),
                (
                    "fn() -> Unit",
                    "fn() -> Unit",
                    "function types are only allowed",
                ),
                (
                    "[fn() -> Unit; 2]",
                    "fn() -> Unit",
                    "function types are only allowed",
                ),
                (
                    "(i32, fn() -> Unit)",
                    "fn() -> Unit",
                    "function types are only allowed",
                ),
                ("Missing", "Missing", "undefined type name"),
            ] {
                let source = format!(
                    "fn take{}(f: fn({ty}) -> Unit) {{}} fn main() {{}}",
                    if generic { "<T>" } else { "" }
                );
                rejects(&source, fragment, message);
            }
            for (ty, fragment, message) in [
                ("&i32", "&", "reference types are only allowed"),
                (
                    "fn() -> Unit",
                    "fn() -> Unit",
                    "function types are only allowed",
                ),
            ] {
                let source = format!(
                    "fn take{}(f: fn() -> {ty}) {{}} fn main() {{}}",
                    if generic { "<T>" } else { "" }
                );
                rejects(&source, fragment, message);
            }
        }
    }

    #[test]
    fn move_values_and_phantom_move_arguments_are_rejected() {
        for generic in [false, true] {
            for ty in [
                "Resource",
                "Holder",
                "Choice",
                "Marker<Resource>",
                "Marker<Marker<Resource>>",
                "Hidden",
            ] {
                let prefix = "#[move] struct Resource { n: i32 } struct Holder { r: Resource } enum Choice { A, B(Resource) } struct Marker<V> {} struct Hidden { marker: Marker<Resource> }";
                for signature in [format!("fn({ty}) -> Unit"), format!("fn() -> {ty}")] {
                    let source = format!(
                        "{prefix} fn take{}(f: {signature}) {{}} fn main() {{}}",
                        if generic { "<T>" } else { "" }
                    );
                    let diagnostics = analyze(&parse(&source)).expect_err(&source);
                    assert!(
                        diagnostics.iter().any(|d| d.message
                            == "function signature types must be concrete copy values"
                            && &source[d.span.start..d.span.end] == ty),
                        "{source}: {diagnostics:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn dependent_callback_declarations_are_rejected_before_substitution() {
        for ty in [
            "T",
            "[T; 2]",
            "Marker<T>",
            "Marker<Marker<T>>",
            "[Marker<T>; 2]",
        ] {
            for signature in [format!("fn({ty}) -> Unit"), format!("fn() -> {ty}")] {
                for call in ["", "take::<i32>(0, 0);"] {
                    let source = format!(
                        "struct Marker<V> {{}} fn take<T>(f: {signature}, ignored: T) {{}} fn main() {{ {call} }}"
                    );
                    let diagnostics = analyze(&parse(&source)).expect_err(&source);
                    assert!(
                        diagnostics.iter().any(|d| d.message
                            == "function signature types cannot depend on type parameters"
                            && &source[d.span.start..d.span.end] == ty),
                        "{source}: {diagnostics:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn callback_types_are_rejected_in_storage_returns_and_type_arguments() {
        for source in [
            "struct Store { f: fn() -> Unit } fn main() {}",
            "struct Store<T> { f: fn() -> Unit } fn main() {}",
            "enum Store { Item(fn() -> Unit) } fn main() {}",
            "enum Store<T> { Item(fn() -> Unit) } fn main() {}",
            "fn take() -> fn() -> Unit {} fn main() {}",
            "fn take<T>() -> fn() -> Unit {} fn main() {}",
            "fn main() { let f: fn() -> Unit = 0; }",
            "fn take<T>() { let f: fn() -> Unit = 0; } fn main() {}",
            "fn take(f: [fn() -> Unit; 2]) {} fn main() {}",
            "fn take<T>(f: (i32, fn() -> Unit)) {} fn main() {}",
            "struct Store<T> {} fn take(f: Store<fn() -> Unit>) {} fn main() {}",
            "fn take<T>(x: T) {} fn main() { take::<fn() -> Unit>(0); }",
        ] {
            rejects(source, "fn() -> Unit", "function types are only allowed");
        }
    }

    #[test]
    fn external_c_boundaries_reject_unsupported_callback_types() {
        for (source, expected, rejected_type) in [
            (
                "extern \"C\" fn take(f: fn(fn(i32) -> bool) -> Unit); fn main() {}",
                "function types cannot be used in callback function signatures at the external C boundary",
                "fn(i32) -> bool",
            ),
            (
                "#[export] fn take(f: fn(i32) -> bool) {} fn main() {}",
                "function types cannot be used in exported function signatures at the external C boundary",
                "fn(i32) -> bool",
            ),
            (
                "struct Marker<T> {} extern \"C\" fn take(f: fn(Marker<i32>) -> Unit); fn main() {}",
                "generic types cannot be used in callback function types at the external C boundary",
                "Marker<i32>",
            ),
            (
                "struct Marker<T> {} #[export] fn take(f: fn(Marker<i32>) -> Unit) {} fn main() {}",
                "function types cannot be used in exported function signatures at the external C boundary",
                "fn(Marker<i32>) -> Unit",
            ),
        ] {
            let diagnostics = analyze(&parse(source)).expect_err(source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, expected, "{source}");
            assert_eq!(
                &source[diagnostics[0].span.start..diagnostics[0].span.end],
                rejected_type,
                "{source}: {diagnostics:?}"
            );
        }
    }

    #[test]
    fn resolved_callback_identity_uses_components_and_module_type_ids() {
        let mut sources = crate::modules::InMemoryModuleSource::new();
        sources.add_file("main.cyt", "import left; import right; fn a(f: fn(left.Marker, i32) -> bool) {} fn b(f: fn(left.Marker, i32) -> bool) {} fn c(f: fn(right.Marker, i32) -> bool) {} fn d(f: fn(i32, left.Marker) -> bool) {} fn e(f: fn(left.Marker, i32) -> i32) {} fn main() {}");
        sources.add_file("left.cyt", "pub struct Marker { n: i32 }");
        sources.add_file("right.cyt", "pub struct Marker { n: i32 }");
        let loaded = crate::modules::load_program("main.cyt", &sources).unwrap();
        let model = analyze(&loaded.program).unwrap();
        let ty = |name| {
            &model.signatures[loaded
                .program
                .functions
                .iter()
                .position(|f| f.name.value == name)
                .unwrap()]
            .params[0]
                .ty
        };
        assert_eq!(ty("a"), ty("b"));
        for name in ["c", "d", "e"] {
            assert_ne!(ty("a"), ty(name));
        }
    }

    #[test]
    fn mismatched_callback_transfers_identify_module_types() {
        for generic in [false, true] {
            let mut sources = crate::modules::InMemoryModuleSource::new();
            let declaration = if generic { "<T>" } else { "" };
            let extra_parameter = if generic { ", n: T" } else { "" };
            let call = if generic {
                "take::<i32>(f, 1)"
            } else {
                "take(f)"
            };
            let source = format!(
                "import left; import right; fn take{declaration}(f: fn(left.Marker) -> Unit{extra_parameter}) {{}} fn forward(f: fn(right.Marker) -> Unit) {{ {call}; }} fn main() {{}}"
            );
            let site = source.rfind("(f").unwrap() + 1;
            sources.add_file("main.cyt", source);
            sources.add_file("left.cyt", "pub struct Marker { n: i32 }");
            sources.add_file("right.cyt", "pub struct Marker { n: i32 }");
            let loaded = crate::modules::load_program("main.cyt", &sources).unwrap();
            let diagnostics =
                analyze(&loaded.program).expect_err("different nominal types must fail");
            assert!(
                diagnostics.iter().any(|d| d.message
                    == "expected `fn(left.Marker) -> Unit`, found `fn(right.Marker) -> Unit`"
                    && d.span == Span::new(site, site + 1)),
                "{generic}: {diagnostics:?}"
            );
        }
    }

    #[test]
    fn public_callback_signatures_preserve_visibility_checks() {
        for ty in ["Secret", "[Secret; 2]", "(Secret, i32)", "Marker<Secret>"] {
            for generic in ["", "<T>"] {
                let mut sources = crate::modules::InMemoryModuleSource::new();
                sources.add_file("main.cyt", "import library; fn main() {}");
                sources.add_file("library.cyt", format!("struct Secret {{ n: i32 }} pub struct Marker<V> {{}} pub fn expose{generic}(f: fn({ty}) -> Unit) {{}}"));
                let loaded = crate::modules::load_program("main.cyt", &sources).unwrap();
                let diagnostics = analyze(&loaded.program).expect_err(ty);
                assert!(diagnostics.iter().any(|d| d.message == "struct `Secret` is not public and cannot be used in a public declaration"), "{ty} {generic}: {diagnostics:?}");
            }
        }
    }
}
