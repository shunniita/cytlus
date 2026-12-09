use super::generic_types::NamedTypeDeclId;
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NameRules {
    Concrete,
    Generic,
}

#[derive(Debug, PartialEq)]
pub(super) enum NameStatus {
    Accepted,
    Duplicate,
    Rejected,
    ConstantConflict,
}

pub(super) struct TypeName {
    pub(super) status: NameStatus,
    pub(super) diagnostics: Vec<Diagnostic>,
}

pub(super) struct TypeNames {
    pub(super) opaque: OpaqueNames,
    pub(super) names: HashMap<(ModuleId, String), NamedTypeDeclId>,
    pub(super) structs: Vec<TypeName>,
    pub(super) enums: Vec<TypeName>,
}

pub(super) fn parameter_index(
    parameters: &[Identifier],
    qualifier: Option<&str>,
    name: &str,
) -> Option<usize> {
    if qualifier.is_some() {
        return None;
    }
    parameters
        .iter()
        .position(|parameter| parameter.value == name)
}

impl TypeNames {
    pub(super) fn collect(
        program: &Program,
        constants: &const_eval::ConstIndex,
        rules: NameRules,
    ) -> Self {
        let imports: HashSet<_> = program
            .imports
            .iter()
            .map(|i| (i.module, i.name.value.as_str()))
            .collect();
        let accepted_imports: HashSet<_> = program
            .imports
            .iter()
            .filter(|i| !constants.rejects(i.name.token.span))
            .map(|i| (i.module, i.name.value.as_str()))
            .collect();
        let mut names = HashMap::new();
        let mut seen = HashSet::new();
        let mut record = |id: NamedTypeDeclId, module, name: &Identifier| {
            if constants.rejects(name.token.span) {
                return TypeName {
                    status: NameStatus::ConstantConflict,
                    diagnostics: Vec::new(),
                };
            }
            let kind = id.kind();
            let key = (module, name.value.clone());
            let unique = seen.insert((key.clone(), kind));
            let previous = names.get(&key).copied();
            let import_names = if rules == NameRules::Concrete && kind == "enum" {
                &imports
            } else {
                &accepted_imports
            };
            let mut diagnostics = Vec::new();
            let status = check_name(
                name,
                kind,
                unique,
                name.value == crate::parser::IMPLICIT_STD_MODULE
                    || import_names.contains(&(module, name.value.as_str())),
                previous,
                rules,
                &mut diagnostics,
            );
            if status == NameStatus::Accepted {
                names.insert(key, id);
            }
            TypeName {
                status,
                diagnostics,
            }
        };
        let structs = program
            .structs
            .iter()
            .enumerate()
            .map(|(index, d)| record(NamedTypeDeclId::Struct(index), d.module, &d.name))
            .collect();
        let enums = program
            .enums
            .iter()
            .enumerate()
            .map(|(index, d)| record(NamedTypeDeclId::Enum(index), d.module, &d.name))
            .collect();
        let opaque = OpaqueNames::collect(program, constants, &names);
        Self {
            opaque,
            names,
            structs,
            enums,
        }
    }
}

fn check_name(
    name: &Identifier,
    kind: &str,
    unique: bool,
    conflicts_with_import: bool,
    previous: Option<NamedTypeDeclId>,
    rules: NameRules,
    diagnostics: &mut Vec<Diagnostic>,
) -> NameStatus {
    let other_kind = previous.map(NamedTypeDeclId::kind).filter(|&k| k != kind);
    let mut allowed = validate_type_declaration_name_with_conflict(
        name,
        kind,
        rules == NameRules::Concrete && other_kind.is_some(),
        unique,
        diagnostics,
    );
    if rules == NameRules::Generic && !unique {
        report_duplicate(diagnostics, kind, &name.value, name.token.span);
    }
    if conflicts_with_import {
        diagnostics.push(Diagnostic::new(
            format!(
                "{kind} name `{}` conflicts with imported module `{}`",
                name.value, name.value
            ),
            name.token.span,
        ));
        allowed = false;
    }
    if rules == NameRules::Concrete && !unique {
        report_duplicate(diagnostics, kind, &name.value, name.token.span);
    }
    if rules == NameRules::Generic
        && let Some(other_kind) = other_kind
    {
        diagnostics.push(Diagnostic::new(
            format!(
                "{kind} name `{}` conflicts with {other_kind} name `{}`",
                name.value, name.value
            ),
            name.token.span,
        ));
        allowed = false;
    }
    match (allowed, unique) {
        (true, true) => NameStatus::Accepted,
        (true, false) => NameStatus::Duplicate,
        (false, _) => NameStatus::Rejected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer::Lexer, parser::Parser};

    #[test]
    fn only_admitted_declarations_contribute_type_names() {
        for (suffix, rules) in [
            ("", NameRules::Concrete),
            ("struct Template<T> {}", NameRules::Generic),
        ] {
            let source = format!(
                "const P: i32 = 1; struct P {{}} impl P {{ fn f(p: Self) {{}} }}
                 enum Chosen {{ Variant }} struct Chosen {{}} struct Chosen {{}} {suffix}"
            );
            let mut parser = Parser::new(Lexer::new(source));
            let program = parser.parse_program();
            assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);

            let mut conflicts = Vec::new();
            let constants =
                const_eval::ConstIndex::collect_name_conflicts(&program, &mut conflicts);
            let names = TypeNames::collect(&program, &constants, rules);
            assert!(!names.names.contains_key(&(ModuleId(0), "P".to_owned())));
            assert_eq!(
                names.names[&(ModuleId(0), "Chosen".to_owned())],
                NamedTypeDeclId::Struct(1)
            );
            assert_eq!(names.structs[0].status, NameStatus::ConstantConflict);
            assert!(names.structs[0].diagnostics.is_empty());
            assert_eq!(names.enums[0].status, NameStatus::Rejected);
            assert_eq!(names.structs[2].status, NameStatus::Duplicate);
            assert!(
                !constants
                    .type_impl_headers
                    .ignores(program.impls[0].self_type.span())
            );

            let actual = analyze_for_compilation(&program, None).err().unwrap();
            let expected = [
                (
                    "struct name `P` conflicts with constant name `P`",
                    program.structs[0].name.token.span,
                ),
                (
                    "enum name `Chosen` conflicts with struct name `Chosen`",
                    program.enums[0].name.token.span,
                ),
                (
                    "duplicate struct declaration `Chosen`",
                    program.structs[2].name.token.span,
                ),
            ];
            assert_eq!(
                actual
                    .iter()
                    .map(|d| (d.message.as_str(), d.span))
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct OpaqueNames {
    pub(super) names: HashMap<(ModuleId, String), crate::types::OpaqueTypeId>,
    pub(super) rejected: HashSet<(ModuleId, String)>,
    pub(super) diagnostics: Vec<Diagnostic>,
}

impl OpaqueNames {
    pub(super) fn resolve(&self, module: ModuleId, name: &str) -> Option<ResolvedType> {
        let key = (module, name.to_owned());
        self.names
            .get(&key)
            .map(|id| ResolvedType::OpaqueHandle(*id))
            .or_else(|| {
                self.rejected
                    .contains(&key)
                    .then_some(ResolvedType::Unknown)
            })
    }
    fn collect(
        program: &Program,
        constants: &const_eval::ConstIndex,
        types: &HashMap<(ModuleId, String), NamedTypeDeclId>,
    ) -> Self {
        let mut result = Self::default();
        let mut tags = HashMap::new();
        for declaration in &program.extern_types {
            let name = &declaration.name;
            let key = (declaration.module, name.value.clone());
            let before = result.diagnostics.len();
            let unique = !result.names.contains_key(&key) && !result.rejected.contains(&key);
            let repr_collision = program
                .structs
                .iter()
                .any(|d| d.repr_c.is_some() && d.name.value == name.value);
            check_name(
                name,
                "opaque type",
                unique,
                name.value == crate::parser::IMPLICIT_STD_MODULE
                    || program
                        .imports
                        .iter()
                        .filter(|i| !constants.rejects(i.name.token.span))
                        .any(|i| i.module == declaration.module && i.name.value == name.value),
                types.get(&key).copied().filter(|_| !repr_collision),
                NameRules::Generic,
                &mut result.diagnostics,
            );
            if before == result.diagnostics.len()
                && (!is_portable_c_spelling(&name.value)
                    || is_remapped(&name.value, NamePosition::FileScope))
            {
                result.diagnostics.push(Diagnostic::new("opaque type names must be unreserved ASCII C symbols, starting with a letter and at most 31 characters", name.token.span));
            }
            if program
                .functions
                .iter()
                .filter(|f| f.owner == FunctionOwner::TopLevel)
                .any(|f| f.module == declaration.module && f.name.value == name.value)
                || program
                    .extern_functions
                    .iter()
                    .any(|f| f.module == declaration.module && f.name.value == name.value)
            {
                result.diagnostics.push(Diagnostic::new(
                    format!(
                        "opaque type name `{}` conflicts with a function of the same name",
                        name.value
                    ),
                    name.token.span,
                ));
            }
            if repr_collision {
                result.diagnostics.push(Diagnostic::new(format!("opaque type tag `{}` conflicts with a `#[repr(C)]` struct of the same name", name.value), name.token.span));
            }
            if constants
                .constants
                .iter()
                .any(|d| d.module == declaration.module && d.name == name.value)
                || program
                    .traits
                    .iter()
                    .any(|d| d.module == declaration.module && d.name.value == name.value)
            {
                result.diagnostics.push(Diagnostic::new(
                    format!(
                        "opaque type name `{}` conflicts with another declaration",
                        name.value
                    ),
                    name.token.span,
                ));
            }
            if before != result.diagnostics.len() || constants.rejects(name.token.span) {
                if !types.contains_key(&key) {
                    result.rejected.insert(key);
                }
            } else {
                let next = crate::types::OpaqueTypeId(tags.len());
                let id = *tags.entry(name.value.clone()).or_insert(next);
                result.names.insert(key, id);
            }
        }
        result
    }
}
