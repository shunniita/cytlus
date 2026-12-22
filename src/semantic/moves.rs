use std::collections::HashSet;

use super::{ResolvedGlobals, traits::BuiltinBound};
use crate::ast::Program;
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::{EnumSchema, FunctionId, ResolvedType, StructSchema, TypeSyntax};

mod completion;
mod flow;
pub(super) use completion::check as check_completion;
pub(super) use flow::{FlowInputs, check, check_functions, check_literal};

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct MoveCheck {
    pub(super) completed_bodies: HashSet<Span>,
    discarded_values: Vec<Span>,
    self_assignments: Vec<Span>,
    pub(super) invalid_iterator_headers: HashSet<Span>,
}

impl MoveCheck {
    pub(super) fn discards_value(&self, site: Span) -> bool {
        self.discarded_values.contains(&site)
    }

    pub(super) fn is_self_assignment(&self, site: Span) -> bool {
        self.self_assignments.contains(&site)
    }
}

#[derive(Clone, Default)]
pub(super) struct MoveKinds {
    move_structs: Vec<bool>,
    valid_structs: Vec<bool>,
    move_enums: Vec<bool>,
    valid_enums: Vec<bool>,
    enum_structs: Vec<bool>,
    opaque_structs: Vec<bool>,
    opaque_enums: Vec<bool>,
    copy_parameters: Option<HashSet<(FunctionId, usize)>>,
    definite_moves: Option<Box<MoveKinds>>,
}

impl MoveKinds {
    pub(super) fn of(program: &Program, schemas: &[StructSchema], enums: &[EnumSchema]) -> Self {
        let (move_structs, move_enums) = Self::explicit_flags(program, schemas, enums);
        Self::from_flags(move_structs, move_enums, schemas, enums, None)
    }

    fn explicit_flags(
        program: &Program,
        schemas: &[StructSchema],
        enums: &[EnumSchema],
    ) -> (Vec<bool>, Vec<bool>) {
        (
            schemas
                .iter()
                .map(|schema| {
                    program.structs.iter().any(|definition| {
                        definition.name.token.span == schema.name_span
                            && definition.move_span.is_some()
                    })
                })
                .collect(),
            enums
                .iter()
                .map(|schema| {
                    program.enums.iter().any(|definition| {
                        definition.name.token.span == schema.name_span
                            && definition.move_span.is_some()
                    })
                })
                .collect(),
        )
    }

    pub(super) fn for_declarations(
        structs: Vec<bool>,
        variants: Vec<bool>,
        schemas: &[StructSchema],
        enums: &[EnumSchema],
    ) -> Self {
        let definite = Self::from_flags(structs.clone(), variants.clone(), schemas, enums, None);
        let mut kinds = Self::from_flags(structs, variants, schemas, enums, Some(HashSet::new()));
        kinds.definite_moves = Some(Box::new(definite));
        kinds
    }

    fn from_flags(
        move_structs: Vec<bool>,
        move_enums: Vec<bool>,
        schemas: &[StructSchema],
        enums: &[EnumSchema],
        copy_parameters: Option<HashSet<(FunctionId, usize)>>,
    ) -> Self {
        let mut kinds = Self {
            move_structs,
            valid_structs: vec![false; schemas.len()],
            move_enums,
            valid_enums: vec![false; enums.len()],
            enum_structs: vec![false; schemas.len()],
            opaque_structs: vec![false; schemas.len()],
            opaque_enums: vec![false; enums.len()],
            copy_parameters,
            definite_moves: None,
        };
        kinds.propagate(schemas, enums);
        kinds
    }

    pub(super) fn apply_copy_bounds(&mut self, program: &Program, globals: &ResolvedGlobals) {
        let Some(copy_parameters) = &mut self.copy_parameters else {
            return;
        };
        for (function, parameters) in globals.function_bounds.iter().enumerate() {
            let declaration = FunctionId(function);
            copy_parameters.extend((0..parameters.len()).filter_map(|index| {
                globals
                    .has_builtin_bound(
                        &ResolvedType::OpaqueParameter { declaration, index },
                        BuiltinBound::Copy,
                    )
                    .then_some((declaration, index))
            }));
        }
        if !copy_parameters.is_empty() {
            (self.move_structs, self.move_enums) =
                Self::explicit_flags(program, &globals.structs, &globals.enums);
            self.propagate(&globals.structs, &globals.enums);
        }
    }

    fn propagate(&mut self, schemas: &[StructSchema], enums: &[EnumSchema]) {
        loop {
            let mut changed = false;
            for (index, schema) in schemas.iter().enumerate() {
                if !self.opaque_structs[index]
                    && schema
                        .fields
                        .iter()
                        .any(|field| self.contains_opaque(&field.ty))
                {
                    self.opaque_structs[index] = true;
                    changed = true;
                }
                if !self.move_structs[index]
                    && schema
                        .fields
                        .iter()
                        .any(|field| self.contains_move(&field.ty))
                {
                    self.move_structs[index] = true;
                    changed = true;
                }
            }
            for (index, schema) in schemas.iter().enumerate() {
                if !self.enum_structs[index]
                    && schema
                        .fields
                        .iter()
                        .any(|field| self.contains_enum(&field.ty))
                {
                    self.enum_structs[index] = true;
                    changed = true;
                }
            }
            for (index, schema) in enums.iter().enumerate() {
                if !self.opaque_enums[index]
                    && schema
                        .variants
                        .iter()
                        .flat_map(|variant| &variant.payload)
                        .any(|payload| self.contains_opaque(&payload.ty))
                {
                    self.opaque_enums[index] = true;
                    changed = true;
                }
                if !self.move_enums[index]
                    && schema
                        .variants
                        .iter()
                        .flat_map(|variant| &variant.payload)
                        .any(|payload| self.contains_move(&payload.ty))
                {
                    self.move_enums[index] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    pub(super) fn contains_move(&self, ty: &ResolvedType) -> bool {
        match ty {
            ResolvedType::OpaqueHandle(_) => true,
            ResolvedType::OpaqueParameter { declaration, index } => self
                .copy_parameters
                .as_ref()
                .is_some_and(|parameters| !parameters.contains(&(*declaration, *index))),
            ResolvedType::Struct(id) => self.move_structs.get(id.0).copied().unwrap_or(false),
            ResolvedType::Enum(id) => self.move_enums.get(id.0).copied().unwrap_or(false),
            ResolvedType::Tuple(elements) => {
                elements.iter().any(|element| self.contains_move(element))
            }
            ResolvedType::Array { element, .. } => self.contains_move(element),
            _ => false,
        }
    }

    pub(super) fn contains_opaque(&self, ty: &ResolvedType) -> bool {
        match ty {
            ResolvedType::OpaqueHandle(_) => true,
            ResolvedType::Struct(id) => self.opaque_structs.get(id.0).copied().unwrap_or(false),
            ResolvedType::Enum(id) => self.opaque_enums.get(id.0).copied().unwrap_or(false),
            ResolvedType::Tuple(elements) => elements.iter().any(|ty| self.contains_opaque(ty)),
            ResolvedType::Array { element, .. } => self.contains_opaque(element),
            _ => false,
        }
    }

    pub(super) fn aggregate_element_is_forbidden(&self, ty: &ResolvedType) -> bool {
        self.definite_moves
            .as_deref()
            .unwrap_or(self)
            .contains_move(ty)
    }

    pub(super) fn contains_enum(&self, ty: &ResolvedType) -> bool {
        match ty {
            ResolvedType::Enum(_) => true,
            ResolvedType::Struct(id) => self.enum_structs.get(id.0).copied().unwrap_or(false),
            ResolvedType::Tuple(elements) => {
                elements.iter().any(|element| self.contains_enum(element))
            }
            ResolvedType::Array { element, .. } => self.contains_enum(element),
            _ => false,
        }
    }

    pub(super) fn check_aggregate_storage(
        &self,
        syntax: &TypeSyntax,
        ty: &ResolvedType,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        match (syntax, ty) {
            (TypeSyntax::Reference { referent, .. }, _) => {
                self.check_aggregate_storage(referent, ty, diagnostics)
            }
            (TypeSyntax::Tuple { elements, span }, ResolvedType::Tuple(types)) => {
                let mut invalid = false;
                for (syntax, ty) in elements.iter().zip(types) {
                    invalid |= self.check_aggregate_storage(syntax, ty, diagnostics);
                }
                if !invalid
                    && types
                        .iter()
                        .any(|ty| self.aggregate_element_is_forbidden(ty))
                {
                    diagnostics.push(Diagnostic::new(
                        "tuple element types cannot contain move types",
                        *span,
                    ));
                    invalid = true;
                }
                invalid
            }
            (TypeSyntax::Array { element, span, .. }, ResolvedType::Array { element: ty, .. })
            | (TypeSyntax::Slice { element, span }, ResolvedType::Slice { element: ty, .. }) => {
                // 入れ子の一つの禁止型には最内側の位置だけを報告する
                if self.check_aggregate_storage(element, ty, diagnostics) {
                    return true;
                }
                if self.aggregate_element_is_forbidden(ty) {
                    diagnostics.push(array_move_diagnostic(*span));
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    pub(super) fn refresh_validity(
        &mut self,
        program: &Program,
        schemas: &[StructSchema],
        enums: &[EnumSchema],
        diagnostics: &[Diagnostic],
    ) {
        let allowed: Vec<bool> = schemas
            .iter()
            .map(|schema| {
                let Some(definition) = program
                    .structs
                    .iter()
                    .find(|definition| definition.name.token.span == schema.name_span)
                else {
                    return false;
                };
                let start = [definition.move_span, definition.repr_c]
                    .into_iter()
                    .flatten()
                    .map(|span| span.start)
                    .fold(definition.token.span.start, usize::min);
                let end = definition
                    .fields
                    .iter()
                    .map(|field| field.field_type.span().end)
                    .max()
                    .unwrap_or(schema.name_span.end);
                !diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.span.start >= start && diagnostic.span.start < end)
            })
            .collect();
        let allowed_enums: Vec<bool> = enums
            .iter()
            .map(|schema| {
                let Some(definition) = program
                    .enums
                    .iter()
                    .find(|definition| definition.name.token.span == schema.name_span)
                else {
                    return false;
                };
                let start = definition
                    .move_span
                    .map_or(definition.token.span.start, |span| span.start);
                !diagnostics.iter().any(|diagnostic| {
                    diagnostic.span.start >= start && diagnostic.span.start < definition.close.end
                })
            })
            .collect();
        self.refresh_validity_with_allowed(schemas, enums, &allowed, &allowed_enums);
    }

    pub(super) fn refresh_validity_with_allowed(
        &mut self,
        schemas: &[StructSchema],
        enums: &[EnumSchema],
        allowed: &[bool],
        allowed_enums: &[bool],
    ) {
        assert_eq!(schemas.len(), allowed.len());
        assert_eq!(enums.len(), allowed_enums.len());
        self.valid_structs.fill(false);
        self.valid_enums.fill(false);
        // 完全な葉から確定するので、循環は有効にならず、無効な型の利用側にも伝播する
        loop {
            let mut changed = false;
            for (index, schema) in schemas.iter().enumerate() {
                if allowed[index]
                    && !self.valid_structs[index]
                    && schema.fields.iter().all(|field| {
                        !self.contains_opaque(&field.ty) && self.type_is_valid(&field.ty)
                    })
                {
                    self.valid_structs[index] = true;
                    changed = true;
                }
            }
            for (index, schema) in enums.iter().enumerate() {
                if allowed_enums[index]
                    && !self.valid_enums[index]
                    && schema
                        .variants
                        .iter()
                        .flat_map(|variant| &variant.payload)
                        .all(|payload| self.type_is_valid(&payload.ty))
                {
                    self.valid_enums[index] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    pub(super) fn type_is_valid(&self, ty: &ResolvedType) -> bool {
        match ty {
            ResolvedType::Unknown => false,
            ResolvedType::Tuple(elements) => elements
                .iter()
                .all(|ty| !self.aggregate_element_is_forbidden(ty) && self.type_is_valid(ty)),
            ResolvedType::Struct(id) => self.valid_structs.get(id.0).copied().unwrap_or(false),
            ResolvedType::Enum(id) => self.valid_enums.get(id.0).copied().unwrap_or(false),
            ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
                !self.aggregate_element_is_forbidden(element) && self.type_is_valid(element)
            }
            _ => true,
        }
    }
}

pub(super) fn array_move_diagnostic(span: Span) -> Diagnostic {
    Diagnostic::new("array element types cannot contain move types", span)
}

pub(super) fn opaque_field_diagnostic(span: Span) -> Diagnostic {
    Diagnostic::new("struct fields cannot contain opaque handle values", span)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::types::StructId;

    #[test]
    fn enum_array_local_annotations_and_inferred_aliases_preserve_copy_move_rules() {
        for attribute in ["", "#[move] "] {
            let source = format!(
                "{attribute}enum E {{ Empty }} fn use_arrays(value: E) {{ let xs: [E; 1] = [value]; let ys = xs; }}"
            );
            let mut parser = Parser::new(Lexer::new(source.clone()));
            let program = parser.parse_program();
            assert!(parser.diagnostics.is_empty());
            let mut diagnostics = Vec::new();
            let mut declarations = super::super::DeclarationTypes::default();
            let raw = super::super::collect_globals(&program, &mut diagnostics);
            let (globals, mut kinds) =
                super::super::resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
            assert!(diagnostics.is_empty());
            kinds.refresh_validity(&program, &globals.structs, &globals.enums, &diagnostics);
            super::super::analyze_bodies(
                &program,
                &globals,
                &kinds,
                &mut declarations,
                &mut super::super::references::ReferenceTable::default(),
                &mut diagnostics,
            );
            let ys = source.find("ys =").unwrap();
            let inferred = declarations
                .entries
                .iter()
                .find(|(span, _)| span.start == ys)
                .unwrap();
            assert_eq!(
                inferred.1,
                ResolvedType::Array {
                    element: Box::new(ResolvedType::Enum(crate::types::EnumId(0))),
                    length: 1
                }
            );
            assert_eq!(kinds.type_is_valid(&inferred.1), attribute.is_empty());
            assert_eq!(
                diagnostics.len(),
                usize::from(!attribute.is_empty()),
                "{diagnostics:?}"
            );
            if !attribute.is_empty() {
                assert_eq!(
                    diagnostics[0].message,
                    "array element types cannot contain move types"
                );
            }
        }
    }

    #[test]
    fn enum_move_and_validity_propagate_across_every_payload_and_struct_in_both_orders() {
        let declarations = [
            "struct Outer { value: E }",
            "enum E { Empty, Value(Inner) }",
            "struct Inner { value: M }",
            "#[move] enum M { Empty }",
            "enum Copy { Empty, Value(i32) }",
        ];
        for source in [
            declarations.join(" "),
            declarations.into_iter().rev().collect::<Vec<_>>().join(" "),
        ] {
            let mut parser = Parser::new(Lexer::new(source));
            let program = parser.parse_program();
            assert!(parser.diagnostics.is_empty());
            let mut diagnostics = Vec::new();
            let raw = super::super::collect_globals(&program, &mut diagnostics);
            let (globals, mut kinds) = super::super::resolve_globals(
                &program,
                &raw,
                &mut super::super::DeclarationTypes::default(),
                &mut diagnostics,
            );
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            kinds.refresh_validity(&program, &globals.structs, &globals.enums, &diagnostics);
            for (index, schema) in globals.enums.iter().enumerate() {
                let ty = ResolvedType::Enum(crate::types::EnumId(index));
                assert_eq!(kinds.contains_move(&ty), schema.name != "Copy");
                assert!(kinds.type_is_valid(&ty));
                assert!(kinds.contains_enum(&ty));
                let array = ResolvedType::Array {
                    element: Box::new(ty),
                    length: 1,
                };
                assert_eq!(kinds.type_is_valid(&array), schema.name == "Copy");
            }
            for index in 0..globals.structs.len() {
                let ty = ResolvedType::Struct(StructId(index));
                assert!(kinds.contains_move(&ty));
                assert!(kinds.contains_enum(&ty));
                assert!(kinds.type_is_valid(&ty));
            }
        }
    }

    #[test]
    fn invalid_enum_cycles_unknown_payloads_and_duplicates_do_not_become_valid() {
        let source = "#[move] enum Bad { Value(Missing) } enum User { Value(Bad) } enum Cycle { Empty, Value(S) } struct S { value: Cycle } enum Duplicate { A, A } enum Good { Empty }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let mut diagnostics = Vec::new();
        let raw = super::super::collect_globals(&program, &mut diagnostics);
        let (globals, mut kinds) = super::super::resolve_globals(
            &program,
            &raw,
            &mut super::super::DeclarationTypes::default(),
            &mut diagnostics,
        );
        diagnostics
            .extend(crate::struct_graph::build(&globals.structs, &globals.enums).unwrap_err());
        kinds.refresh_validity(&program, &globals.structs, &globals.enums, &diagnostics);
        for (index, schema) in globals.enums.iter().enumerate() {
            assert_eq!(
                kinds.type_is_valid(&ResolvedType::Enum(crate::types::EnumId(index))),
                schema.name == "Good",
                "{}",
                schema.name
            );
        }
        assert!(!kinds.type_is_valid(&ResolvedType::Struct(StructId(0))));
        assert!(kinds.contains_move(&ResolvedType::Enum(crate::types::EnumId(1))));
    }

    #[test]
    fn incomplete_and_cyclic_types_are_not_eligible_even_when_they_are_move_types() {
        let source = "#[move] struct Bad { value: Missing }\nstruct User { value: Bad }\n#[move] struct Cycle { value: Cycle }\nstruct Healthy { value: i32 }\nstruct Invalid { value: i32, value: i32 }\nstruct InvalidUser { value: Invalid }\n#[move] struct Handle {}\nstruct Array { values: [Handle; 1] }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let mut diagnostics = Vec::new();
        let raw = super::super::collect_globals(&program, &mut diagnostics);
        let (globals, mut kinds) = super::super::resolve_globals(
            &program,
            &raw,
            &mut super::super::DeclarationTypes::default(),
            &mut diagnostics,
        );
        kinds.refresh_validity(&program, &globals.structs, &globals.enums, &diagnostics);
        for (index, schema) in globals.structs.iter().enumerate() {
            assert_eq!(
                kinds.type_is_valid(&ResolvedType::Struct(StructId(index))),
                matches!(schema.name.as_str(), "Healthy" | "Handle"),
                "{}",
                schema.name
            );
        }
        assert!(kinds.contains_move(&ResolvedType::Struct(StructId(1))));
        assert!(kinds.contains_move(&ResolvedType::Struct(StructId(2))));
        assert!(!kinds.type_is_valid(&ResolvedType::Unknown));
        assert!(!kinds.type_is_valid(&ResolvedType::Struct(StructId(1000))));
    }
}
