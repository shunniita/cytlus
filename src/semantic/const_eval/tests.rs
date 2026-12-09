use super::index::{ConstId, ConstLookup, ConstTarget};
use super::*;
use crate::{
    ast::ModuleId,
    lexer::Lexer,
    modules::{InMemoryModuleSource, load_for_compilation},
    parser::Parser,
    types::FunctionId,
};

fn parse(source: &str) -> Program {
    let mut parser = Parser::new(Lexer::new(source.to_owned()));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    program
}

#[test]
fn preparation_preserves_original_sparse_function_ids_and_first_valid_declarations() {
    let program = parse(
        "fn regular() {} const fn value(n: u64) -> u64 { return n; } const fn value() -> bool { return true; } fn generic<T>(n: T) -> T { return n; } const fn flag() -> bool { return true; } extern \"C\" fn external(n: i32);",
    );
    let preparation = prepare(&program);
    let index = &preparation.facts.index;
    assert_eq!(index.signatures.len(), 6);
    assert_eq!(
        index.lookup(ModuleId(0), None, "value"),
        ConstLookup::Found(ConstTarget::Function(FunctionId(1)))
    );
    assert_eq!(
        index.lookup(ModuleId(0), None, "flag"),
        ConstLookup::Found(ConstTarget::Function(FunctionId(4)))
    );
    assert_eq!(
        index.signatures[1].return_type,
        ResolvedType::Int {
            width: crate::types::IntWidth::W64,
            signed: false
        }
    );
    assert_eq!(index.signatures[4].return_type, ResolvedType::Bool);
    for position in [0, 2, 3, 5] {
        assert_eq!(
            index.signatures[position].return_type,
            ResolvedType::Unknown
        );
    }
    assert_eq!(preparation.diagnostics.len(), 1);
    assert_eq!(
        preparation.diagnostics[0].message,
        "duplicate function declaration `value`"
    );
}

#[test]
fn lookup_uses_definition_modules_forward_declarations_and_public_import_boundaries() {
    let mut sources = InMemoryModuleSource::new();
    sources.add_file(
        "main.cyt",
        "import left; import right; const ROOT: i32 = left.exported();",
    );
    sources.add_file("left.cyt", "pub const fn exported() -> i32 { return helper(); } const fn helper() -> i32 { return HIDDEN; } const HIDDEN: i32 = 2; pub const SHARED: i32 = 3;");
    sources.add_file(
        "right.cyt",
        "const HIDDEN: bool = true; const fn helper() -> bool { return HIDDEN; }",
    );
    let (loaded, _) = load_for_compilation("main.cyt", &sources).unwrap();
    let preparation = prepare(&loaded.program);
    assert!(
        preparation.diagnostics.is_empty(),
        "{:?}",
        preparation.diagnostics
    );
    let index = &preparation.facts.index;
    let left = loaded
        .program
        .imports
        .iter()
        .find(|i| i.name.value == "left")
        .unwrap()
        .target_module;
    let right = loaded
        .program
        .imports
        .iter()
        .find(|i| i.name.value == "right")
        .unwrap()
        .target_module;
    let left_hidden = index.lookup(left, None, "HIDDEN");
    let right_hidden = index.lookup(right, None, "HIDDEN");
    assert_ne!(left_hidden, right_hidden);
    assert!(matches!(
        left_hidden,
        ConstLookup::Found(ConstTarget::Constant(_))
    ));
    assert!(matches!(
        index.lookup(left, None, "helper"),
        ConstLookup::Found(ConstTarget::Function(_))
    ));
    assert!(matches!(
        index.lookup(ModuleId(0), Some("left"), "exported"),
        ConstLookup::Found(ConstTarget::Function(_))
    ));
    assert!(matches!(
        index.lookup(ModuleId(0), Some("left"), "SHARED"),
        ConstLookup::Found(ConstTarget::Constant(_))
    ));
    assert_eq!(
        index.lookup(ModuleId(0), Some("left"), "helper"),
        ConstLookup::Private
    );
    assert_eq!(
        index.lookup(ModuleId(0), Some("left"), "HIDDEN"),
        ConstLookup::Private
    );
    assert_eq!(
        index.lookup(ModuleId(0), None, "HIDDEN"),
        ConstLookup::Missing
    );
    assert_eq!(
        index.lookup(ModuleId(0), Some("missing"), "SHARED"),
        ConstLookup::MissingImport
    );
    assert_eq!(
        index.lookup(left, Some("right"), "HIDDEN"),
        ConstLookup::MissingImport
    );
    for (id, definition) in index.constants.iter().enumerate() {
        assert_eq!(
            index.lookup(definition.module, None, &definition.name),
            ConstLookup::Found(ConstTarget::Constant(ConstId(id)))
        );
        let source = &loaded.program.const_syntax.as_ref().unwrap().constants[definition.source];
        assert_eq!(definition.span, source.name.token.span);
        assert_eq!(definition.public, source.public.is_some());
        assert!(definition.ty.is_some());
    }
}

#[test]
fn invalid_declarations_remain_rejected_and_do_not_gain_a_scalar_signature() {
    let program = parse(
        "const WRONG: f32 = 1.0; const fn bad(n: i32, n: i32) -> i32 { return n; } const fn bad_type(n: &i32) -> i32 { return 1; }",
    );
    let preparation = prepare(&program);
    let index = &preparation.facts.index;
    for name in ["WRONG", "bad", "bad_type"] {
        assert_eq!(index.lookup(ModuleId(0), None, name), ConstLookup::Rejected);
    }
    assert!(
        index
            .signatures
            .iter()
            .all(|s| s.return_type == ResolvedType::Unknown)
    );
    assert_eq!(index.constants[0].ty, None);
}

#[test]
fn legacy_syntax_has_an_empty_preparation_without_declaration_validation() {
    let program = parse("fn same() {} fn same() {} struct Same {} struct Same {}");
    assert!(program.const_syntax.is_none());
    let preparation = prepare(&program);
    assert!(preparation.diagnostics.is_empty());
    assert!(preparation.facts.index.signatures.is_empty());
    assert!(preparation.facts.index.constants.is_empty());
}
