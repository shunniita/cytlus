use std::collections::HashSet;

use crate::TargetProfile;
use crate::ast::{FunctionOwner, ModuleId};
use crate::cmacros::{LimitsMacroKind, limits_macro_kind};
use crate::diagnostic::{Diagnostic, Span};
use crate::reachability::KeepSet;
use crate::types::{FunctionId, IntWidth, ResolvedType};
use crate::validated::ValidatedProgram;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum EntryPointPlan {
    None,
    FreestandingLimits {
        names: LimitsNamePolicy,
    },
    HostedLibrary {
        names: LimitsNamePolicy,
    },
    HostedUnit {
        function: FunctionId,
        names: LimitsNamePolicy,
    },
    HostedI32 {
        function: FunctionId,
        names: LimitsNamePolicy,
    },
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct LimitsNamePolicy {
    pub(crate) guards: Vec<LimitsNameGuard>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LimitsNameGuard {
    pub(crate) name: String,
    pub(crate) span: Span,
    pub(crate) location: String,
}

pub(crate) fn plan_entry_point(
    validated: &ValidatedProgram<'_>,
    profile: TargetProfile,
    keep_set: &KeepSet,
    locate: &dyn Fn(Span) -> String,
) -> Result<EntryPointPlan, Vec<Diagnostic>> {
    let uses_c_int = validated.uses_c_int(keep_set);
    if profile == TargetProfile::Freestanding {
        return if uses_c_int {
            Ok(EntryPointPlan::FreestandingLimits {
                names: plan_limits_names(validated, keep_set, locate, true)?,
            })
        } else {
            Ok(EntryPointPlan::None)
        };
    }
    let Some((id, function)) = validated.defined_functions().find(|(id, function)| {
        !validated.is_instance(*id)
            && function.owner == FunctionOwner::TopLevel
            && function.module == ModuleId(0)
            && function.name.value == "main"
    }) else {
        return Ok(EntryPointPlan::HostedLibrary {
            names: plan_limits_names(validated, keep_set, locate, uses_c_int)?,
        });
    };

    let mut diagnostics = Vec::new();
    if let (Some(first), Some(last)) = (function.params.first(), function.params.last()) {
        diagnostics.push(Diagnostic::new(
            "hosted entry function main must have no parameters",
            Span::new(first.span().start, last.param_type.span().end),
        ));
    }
    let returns_i32 = match validated.function_signature(id).return_type {
        ResolvedType::Unit => false,
        ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        } => true,
        _ => {
            diagnostics.push(Diagnostic::new(
                "hosted entry function main must return Unit or i32",
                function
                    .return_type
                    .as_ref()
                    .expect("a non-Unit return type has an annotation")
                    .span(),
            ));
            return Err(diagnostics);
        }
    };
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let names = plan_limits_names(validated, keep_set, locate, uses_c_int)?;
    Ok(if returns_i32 {
        EntryPointPlan::HostedI32 {
            function: id,
            names,
        }
    } else {
        EntryPointPlan::HostedUnit {
            function: id,
            names,
        }
    })
}

fn plan_limits_names(
    validated: &ValidatedProgram<'_>,
    keep_set: &KeepSet,
    locate: &dyn Fn(Span) -> String,
    uses_c_int: bool,
) -> Result<LimitsNamePolicy, Vec<Diagnostic>> {
    let exports = validated
        .defined_functions()
        .filter(|(id, function)| function.export.is_some() && keep_set.keeps_function(*id))
        .map(|(_, function)| &function.name);
    let externs = validated
        .extern_functions()
        .filter(|(id, _)| validated.canonical_function(*id) == *id && keep_set.keeps_extern(*id))
        .map(|(_, function)| &function.name);
    let repr_c_structs = validated
        .program()
        .structs
        .iter()
        .enumerate()
        .filter(|(index, structure)| {
            structure.repr_c.is_some()
                && validated
                    .singleton_struct_id(*index)
                    .is_some_and(|id| keep_set.keeps_type(&ResolvedType::Struct(id)))
        })
        .map(|(_, structure)| &structure.name);
    let mut kept_opaque_tags: HashSet<_> = validated
        .opaque_types()
        .into_iter()
        .filter(|(id, _)| keep_set.keeps_type(&ResolvedType::OpaqueHandle(*id)))
        .map(|(_, tag)| tag)
        .collect();
    let opaque_tags = validated
        .program()
        .extern_types
        .iter()
        .filter(|declaration| kept_opaque_tags.remove(declaration.name.value.as_str()))
        .map(|declaration| &declaration.name);
    let mut names: Vec<_> = exports
        .chain(externs)
        .chain(repr_c_structs)
        .chain(opaque_tags)
        .collect();
    names.sort_by_key(|name| name.token.span.start);
    let mut policy = LimitsNamePolicy::default();
    let mut diagnostics = Vec::new();
    for name in names {
        if (keep_set.io_needs().write_bytes || keep_set.io_needs().read_byte)
            && crate::cnames::io_header_conflict(
                &name.value,
                crate::creserved::NamePosition::FileScope,
            )
        {
            diagnostics.push(Diagnostic::new(
                format!(
                    "fixed C name `{}` conflicts with a Windows CRT header name",
                    name.value
                ),
                name.token.span,
            ));
            continue;
        }
        if uses_c_int && crate::creserved::is_stddef_name(&name.value) {
            diagnostics.push(Diagnostic::new(
                format!(
                    "fixed C name `{}` conflicts with a <stddef.h> name",
                    name.value
                ),
                name.token.span,
            ));
            continue;
        }
        match limits_macro_kind(&name.value) {
            Some(LimitsMacroKind::AllDialects) => diagnostics.push(Diagnostic::new(
                format!(
                    "fixed C name `{}` conflicts with a <limits.h> macro that hosted C headers may define",
                    name.value
                ),
                name.token.span,
            )),
            Some(LimitsMacroKind::TargetConditional) => policy.guards.push(LimitsNameGuard {
                name: name.value.clone(),
                span: name.token.span,
                location: locate(name.token.span),
            }),
            None => {}
        }
    }
    if diagnostics.is_empty() {
        Ok(policy)
    } else {
        Err(diagnostics)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Program;
    use crate::diagnostic::Span;
    use crate::lexer::Lexer;
    use crate::modules::{InMemoryModuleSource, load_program};
    use crate::parser::Parser;
    use crate::validated::validate_program;

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    fn plan(source: &str, profile: TargetProfile) -> Result<EntryPointPlan, Vec<Diagnostic>> {
        let program = parse(source);
        let validated = validate_program(&program).expect("valid semantic input");
        plan_entry_point(
            &validated,
            profile,
            &KeepSet::compute(&validated),
            &|span| crate::diagnostic::source_position(source, "root.cyt", span),
        )
    }

    fn at(source: &str, needle: &str) -> Span {
        let start = source.find(needle).expect("span text occurs");
        Span::new(start, start + needle.len())
    }

    fn limits_error(name: &str, span: Span) -> Diagnostic {
        Diagnostic::new(
            format!(
                "fixed C name `{name}` conflicts with a <limits.h> macro that hosted C headers may define"
            ),
            span,
        )
    }

    #[test]
    fn common_fixed_name_errors_follow_declaration_order_across_kinds() {
        for main in ["", "fn main() {}", "fn main() -> i32 { return 0; }"] {
            let source = format!(
                "extern \"C\" fn CHAR_BIT(); extern \"C\" type LONG_MAX; extern \"C\" fn acquire() -> LONG_MAX; #[export] fn MB_LEN_MAX() {{}} {main}"
            );
            assert_eq!(
                plan(&source, TargetProfile::Hosted),
                Err(vec![
                    limits_error("CHAR_BIT", at(&source, "CHAR_BIT")),
                    limits_error("LONG_MAX", at(&source, "LONG_MAX")),
                    limits_error("MB_LEN_MAX", at(&source, "MB_LEN_MAX")),
                ]),
            );
        }
    }

    #[test]
    fn a_called_module_extern_is_checked_from_the_same_keep_set_as_codegen() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import child; fn main() -> i32 { child.call(); return 0; }",
        );
        sources.add_file(
            "child.cyt",
            "extern \"C\" fn CHAR_BIT(); pub fn call() { CHAR_BIT(); }",
        );
        let loaded = load_program("root.cyt", &sources).unwrap();
        let validated = validate_program(&loaded.program).unwrap();
        let keep = KeepSet::compute(&validated);
        let declaration = &loaded.program.extern_functions[0];
        let result = plan_entry_point(
            &validated,
            TargetProfile::Hosted,
            &keep,
            &|_| unreachable!(),
        );
        assert_eq!(
            result,
            Err(vec![limits_error("CHAR_BIT", declaration.name.token.span)])
        );
        let c = crate::codegen::CodeGenerator::new(&validated)
            .with_keep_set(keep)
            .generate();
        assert!(c.contains("extern void CHAR_BIT(void);"));
    }

    #[test]
    fn an_uncalled_root_extern_is_checked_in_all_and_selected_sets() {
        for imports in [false, true] {
            let root = format!(
                "{}extern \"C\" fn CHAR_BIT(); fn main() -> i32 {{ return 0; }}",
                if imports { "import child;\n" } else { "" }
            );
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("root.cyt", &root);
            sources.add_file("child.cyt", "pub fn unused() {} ");
            let loaded = load_program("root.cyt", &sources).unwrap();
            let validated = validate_program(&loaded.program).unwrap();
            let keep = KeepSet::compute(&validated);
            assert_eq!(matches!(keep, KeepSet::All), !imports);
            let errors = plan_entry_point(
                &validated,
                TargetProfile::Hosted,
                &keep,
                &|_| unreachable!(),
            )
            .unwrap_err();
            assert_eq!(
                errors,
                vec![limits_error("CHAR_BIT", at(&root, "CHAR_BIT"))]
            );
            let c = crate::codegen::CodeGenerator::new(&validated)
                .with_keep_set(keep)
                .generate();
            assert_eq!(c.matches("extern void CHAR_BIT(void);").count(), 1);
        }
    }

    #[test]
    fn uncalled_module_exports_are_checked_at_their_declaration() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import child; fn main() -> i32 { return 0; }");
        sources.add_file("child.cyt", "\n#[export] pub fn CHAR_BIT() {} ");
        let loaded = load_program("root.cyt", &sources).unwrap();
        let validated = validate_program(&loaded.program).unwrap();
        let keep = KeepSet::compute(&validated);
        let declaration = loaded
            .program
            .functions
            .iter()
            .find(|f| f.name.value == "CHAR_BIT")
            .unwrap();
        let errors = plan_entry_point(
            &validated,
            TargetProfile::Hosted,
            &keep,
            &|_| unreachable!(),
        )
        .unwrap_err();
        assert_eq!(
            errors,
            vec![limits_error("CHAR_BIT", declaration.name.token.span)]
        );
        assert!(
            crate::diagnostic::render_in(&loaded.sources, &errors[0]).contains("child.cyt:2:18")
        );
        let c = crate::codegen::CodeGenerator::new(&validated)
            .with_keep_set(keep)
            .generate();
        assert!(c.contains("void CHAR_BIT(void) {"));
    }

    #[test]
    fn an_unretained_module_extern_is_checked_only_when_it_is_emitted() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import child; fn main() -> i32 { return 0; }");
        sources.add_file(
            "child.cyt",
            "extern \"C\" fn CHAR_BIT(); extern \"C\" fn LONG_WIDTH();",
        );
        let loaded = load_program("root.cyt", &sources).unwrap();
        let validated = validate_program(&loaded.program).unwrap();
        let keep = KeepSet::compute(&validated);
        let plan = plan_entry_point(
            &validated,
            TargetProfile::Hosted,
            &keep,
            &|_| unreachable!(),
        )
        .unwrap();
        assert!(matches!(plan, EntryPointPlan::HostedI32 { names, .. } if names.guards.is_empty()));
        let c = crate::codegen::CodeGenerator::new(&validated)
            .with_keep_set(keep)
            .generate();
        assert!(!c.contains("CHAR_BIT"));
        assert!(!c.contains("LONG_WIDTH"));

        let errors = plan_entry_point(&validated, TargetProfile::Hosted, &KeepSet::All, &|_| {
            String::new()
        })
        .unwrap_err();
        assert_eq!(
            errors,
            vec![limits_error(
                "CHAR_BIT",
                loaded.program.extern_functions[0].name.token.span
            )]
        );
        let c = crate::codegen::CodeGenerator::new(&validated)
            .with_keep_set(KeepSet::All)
            .generate();
        assert!(c.contains("extern void CHAR_BIT(void);"));
        assert!(c.contains("extern void LONG_WIDTH(void);"));
    }

    #[test]
    fn merged_externs_use_one_canonical_declaration_for_errors_and_guards() {
        for name in ["CHAR_BIT", "LONG_WIDTH"] {
            let mut sources = InMemoryModuleSource::new();
            sources.add_file(
                "root.cyt",
                format!("import child; extern \"C\" fn {name}(); fn main() -> i32 {{ return 0; }}"),
            );
            sources.add_file("child.cyt", format!("\n\nextern \"C\" fn {name}();"));
            let loaded = load_program("root.cyt", &sources).unwrap();
            let validated = validate_program(&loaded.program).unwrap();
            let keep = KeepSet::compute(&validated);
            let (canonical, declaration) = validated
                .extern_functions()
                .find(|(id, _)| validated.canonical_function(*id) == *id)
                .unwrap();
            assert!(
                validated
                    .extern_functions()
                    .all(|(id, _)| validated.canonical_function(id) == canonical)
            );
            let result = plan_entry_point(&validated, TargetProfile::Hosted, &keep, &|span| {
                let (file, local) = loaded.sources.locate(span);
                crate::diagnostic::source_position(&file.source, &file.display_path, local)
            });
            if name == "CHAR_BIT" {
                assert_eq!(
                    result,
                    Err(vec![limits_error(name, declaration.name.token.span)])
                );
            } else {
                let EntryPointPlan::HostedI32 { names, .. } = result.unwrap() else {
                    panic!("i32 plan")
                };
                assert_eq!(
                    names.guards,
                    vec![LimitsNameGuard {
                        name: name.to_string(),
                        span: declaration.name.token.span,
                        location: "root.cyt:1:29".to_string(),
                    }]
                );
            }
            let c = crate::codegen::CodeGenerator::new(&validated)
                .with_keep_set(keep)
                .generate();
            assert_eq!(c.matches(&format!("extern void {name}(void);")).count(), 1);
        }
    }

    #[test]
    fn conditional_fixed_names_keep_their_spans_and_location_text_in_source_order() {
        let source = "extern \"C\" type LONG_WIDTH; extern \"C\" fn acquire() -> LONG_WIDTH; extern \"C\" fn LLONG_WIDTH(); #[export] fn BOOL_WIDTH() {} fn main() -> i32 { return 0; }";
        let program = parse(source);
        let validated = validate_program(&program).unwrap();
        let location = "root\"\\??/\r\n.cyt:1:15";
        let result = plan_entry_point(
            &validated,
            TargetProfile::Hosted,
            &KeepSet::compute(&validated),
            &|_| location.to_string(),
        );
        let EntryPointPlan::HostedI32 { names, .. } = result.unwrap() else {
            panic!("i32 plan")
        };
        let expected: Vec<_> = ["LONG_WIDTH", "LLONG_WIDTH", "BOOL_WIDTH"]
            .into_iter()
            .map(|name| LimitsNameGuard {
                name: name.to_string(),
                span: at(source, name),
                location: location.to_string(),
            })
            .collect();
        assert_eq!(names.guards, expected);
    }

    #[test]
    fn retained_opaque_tag_follows_freestanding_c_integer_policy() {
        let source = "extern \"C\" type CHAR_BIT; extern \"C\" fn acquire() -> CHAR_BIT;";
        assert_eq!(
            plan(source, TargetProfile::Freestanding),
            Ok(EntryPointPlan::None),
        );
        let source = "extern \"C\" type CHAR_BIT; extern \"C\" fn acquire(n: c_int) -> CHAR_BIT;";
        assert_eq!(
            plan(source, TargetProfile::Freestanding),
            Err(vec![limits_error("CHAR_BIT", at(source, "CHAR_BIT"))]),
        );
    }

    #[test]
    fn fixed_limits_checks_skip_freestanding_internal_names_and_invalid_entries() {
        for (source, profile) in [
            (
                "extern \"C\" fn CHAR_BIT(); extern \"C\" fn LONG_WIDTH(); fn main() -> i32 { return 0; }",
                TargetProfile::Freestanding,
            ),
            (
                "struct LONG_WIDTH { CHAR_BIT: i32 } fn CHAR_BIT(CHAR_WIDTH: i32) -> i32 { return CHAR_WIDTH; } fn main() -> i32 { let SCHAR_WIDTH: LONG_WIDTH = LONG_WIDTH { CHAR_BIT: 1 }; return CHAR_BIT(SCHAR_WIDTH.CHAR_BIT); }",
                TargetProfile::Hosted,
            ),
        ] {
            let program = parse(source);
            let validated = validate_program(&program).unwrap();
            let result = plan_entry_point(
                &validated,
                profile,
                &KeepSet::compute(&validated),
                &|_| unreachable!(),
            );
            assert!(result.is_ok(), "{source}: {result:?}");
        }
        let source = "extern \"C\" fn CHAR_BIT(); fn main(value: i32) -> bool { return true; }";
        let errors = plan(source, TargetProfile::Hosted).unwrap_err();
        assert_eq!(errors.len(), 2);
        assert!(
            errors
                .iter()
                .all(|error| error.message.starts_with("hosted entry function"))
        );
    }

    #[test]
    fn hosted_selects_the_resolved_root_definition_and_return_type() {
        for (main, expected) in [
            (
                "fn main() {}",
                EntryPointPlan::HostedUnit {
                    function: FunctionId(1),
                    names: LimitsNamePolicy::default(),
                },
            ),
            (
                "fn main() -> Unit {}",
                EntryPointPlan::HostedUnit {
                    function: FunctionId(1),
                    names: LimitsNamePolicy::default(),
                },
            ),
            (
                "fn main() -> i32 { return id::<i32>(7); }",
                EntryPointPlan::HostedI32 {
                    function: FunctionId(1),
                    names: LimitsNamePolicy::default(),
                },
            ),
        ] {
            let source = format!("fn id<T>(value: T) -> T {{ return value; }} {main}");
            assert_eq!(plan(&source, TargetProfile::Hosted), Ok(expected), "{main}");
        }
    }

    #[test]
    fn libraries_and_an_extern_main_have_no_startup_plan() {
        for source in [
            "",
            "#[export] fn answer() -> i32 { return 42; }",
            "extern \"C\" fn main(value: i32) -> i32;",
            "fn id<T>(value: T) -> T { return value; } fn answer() -> i32 { return id::<i32>(42); }",
        ] {
            assert_eq!(
                plan(source, TargetProfile::Hosted),
                Ok(EntryPointPlan::HostedLibrary {
                    names: LimitsNamePolicy::default(),
                }),
                "{source}"
            );
        }
    }

    #[test]
    fn parameters_are_diagnosed_from_the_first_name_to_the_last_type() {
        let source = "fn main(first: i32,\n last: [i32; 2]) {}";
        assert_eq!(
            plan(source, TargetProfile::Hosted),
            Err(vec![Diagnostic::new(
                "hosted entry function main must have no parameters",
                at(source, "first: i32,\n last: [i32; 2]"),
            )]),
        );
    }

    #[test]
    fn other_resolved_return_types_are_diagnosed_at_the_annotation() {
        for (prefix, ty, value) in [
            ("", "bool", "true"),
            ("", "u32", "1"),
            ("", "i16", "1"),
            ("", "i64", "1"),
            ("", "[i32; 2]", "[1, 2]"),
            (
                "struct Result { value: i32 } ",
                "Result",
                "Result { value: 1 }",
            ),
            ("", "(i32, bool)", "(1, true)"),
        ] {
            let source = format!("{prefix}fn main() -> {ty} {{ return {value}; }}");
            let start = source.find("-> ").unwrap() + 3;
            assert_eq!(
                plan(&source, TargetProfile::Hosted),
                Err(vec![Diagnostic::new(
                    "hosted entry function main must return Unit or i32",
                    Span::new(start, start + ty.len()),
                )]),
                "{source}",
            );
        }
    }

    #[test]
    fn parameter_and_return_errors_are_both_reported_in_source_order() {
        let source = "fn main(first: i32, last: i32) -> bool { return true; }";
        assert_eq!(
            plan(source, TargetProfile::Hosted),
            Err(vec![
                Diagnostic::new(
                    "hosted entry function main must have no parameters",
                    at(source, "first: i32, last: i32"),
                ),
                Diagnostic::new(
                    "hosted entry function main must return Unit or i32",
                    at(source, "bool"),
                ),
            ]),
        );
    }

    #[test]
    fn freestanding_does_not_restrict_valid_semantic_signatures() {
        for source in [
            "fn main() {}",
            "fn main() -> i32 { return 0; }",
            "fn main(value: i32) -> bool { return true; }",
            "struct Result { value: i32 } fn main() -> Result { return Result { value: 1 }; }",
        ] {
            assert_eq!(
                plan(source, TargetProfile::Freestanding),
                Ok(EntryPointPlan::None),
                "{source}"
            );
        }
    }

    #[test]
    fn imported_types_keep_root_signature_spans_and_identity() {
        let root = "import types;\nfn main(first: types.Value) -> types.Value { return first; }";
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", root);
        sources.add_file(
            "types.cyt",
            "pub struct Value { value: i32 } pub fn helper() {}\n",
        );
        let loaded = load_program("root.cyt", &sources).expect("module loading");
        let validated = validate_program(&loaded.program).expect("valid semantic input");
        let errors = plan_entry_point(
            &validated,
            TargetProfile::Hosted,
            &KeepSet::compute(&validated),
            &|_| unreachable!(),
        )
        .unwrap_err();
        let function = loaded
            .program
            .functions
            .iter()
            .find(|f| f.name.value == "main")
            .unwrap();
        let parameter = &function.params[0];
        assert_eq!(errors.len(), 2);
        assert_eq!(
            errors[0].span,
            Span::new(parameter.span().start, parameter.param_type.span().end)
        );
        assert_eq!(
            errors[1].span,
            function.return_type.as_ref().unwrap().span()
        );
        for error in errors {
            let rendered = crate::diagnostic::render_in(&loaded.sources, &error);
            assert!(rendered.contains("root.cyt:2:"), "{rendered}");
        }
    }

    #[test]
    fn existing_declaration_and_body_errors_prevent_the_validated_boundary() {
        for (source, message) in [
            (
                "#[export] fn main() {}",
                "exported functions cannot be the application entry `main`",
            ),
            ("fn main<T>() {}", "main"),
            ("fn main() -> Missing {}", "undefined type name `Missing`"),
            (
                "fn main() -> bool { return 1; }",
                "expected `bool`, found `i32`",
            ),
            ("fn main() {} fn main() {}", "duplicate"),
        ] {
            let program = parse(source);
            let errors = validate_program(&program).unwrap_err();
            assert!(
                errors.iter().any(|d| d.message.contains(message)),
                "{source}: {errors:?}"
            );
            assert!(
                errors
                    .iter()
                    .all(|d| !d.message.starts_with("hosted entry")),
                "{errors:?}"
            );
        }

        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import child; fn main() {} ");
        sources.add_file("child.cyt", "pub fn main() {} ");
        let loaded = load_program("root.cyt", &sources).expect("module loading");
        let errors = validate_program(&loaded.program).unwrap_err();
        assert_eq!(errors.len(), 1);
        assert_eq!(
            errors[0].message,
            "function `main` cannot be declared in a non-root module"
        );
    }

    #[test]
    fn kept_repr_c_structs_follow_declaration_order_and_skip_unused_module_structs() {
        let source = "#[repr(C)] struct ptrdiff_t { x: i32 } extern \"C\" fn offsetof() -> c_int; fn main() {}";
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            assert_eq!(
                plan(source, profile),
                Err(vec![
                    Diagnostic::new(
                        "fixed C name `ptrdiff_t` conflicts with a <stddef.h> name",
                        at(source, "ptrdiff_t"),
                    ),
                    Diagnostic::new(
                        "fixed C name `offsetof` conflicts with a <stddef.h> name",
                        at(source, "offsetof"),
                    ),
                ]),
                "{profile:?}"
            );
        }

        let mut unused_sources = InMemoryModuleSource::new();
        unused_sources.add_file(
            "root.cyt",
            "import child; extern \"C\" fn take(x: c_int) -> c_int; fn main() {}",
        );
        unused_sources.add_file("child.cyt", "#[repr(C)] pub struct ptrdiff_t { x: i32 }");
        let loaded = load_program("root.cyt", &unused_sources).unwrap();
        let validated = validate_program(&loaded.program).unwrap();
        let keep = KeepSet::compute(&validated);
        assert!(
            plan_entry_point(&validated, TargetProfile::Freestanding, &keep, &|_| {
                String::new()
            })
            .is_ok()
        );

        let mut used_sources = InMemoryModuleSource::new();
        used_sources.add_file(
            "root.cyt",
            "import child; extern \"C\" fn take(x: c_int) -> c_int; fn main() { let p = child.ptrdiff_t { x: 1 }; let _ = p.x; }",
        );
        used_sources.add_file("child.cyt", "#[repr(C)] pub struct ptrdiff_t { x: i32 }");
        let loaded = load_program("root.cyt", &used_sources).unwrap();
        let validated = validate_program(&loaded.program).unwrap();
        let keep = KeepSet::compute(&validated);
        let declaration = loaded
            .program
            .structs
            .iter()
            .find(|s| s.name.value == "ptrdiff_t")
            .unwrap();
        assert_eq!(
            plan_entry_point(&validated, TargetProfile::Freestanding, &keep, &|_| {
                String::new()
            }),
            Err(vec![Diagnostic::new(
                "fixed C name `ptrdiff_t` conflicts with a <stddef.h> name",
                declaration.name.token.span,
            )])
        );
    }
}
