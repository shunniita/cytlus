use super::*;
use crate::ast::Import;
use io::{import_span, unique};
use typing::{TypingContext, TypingOwner};

const INCONSISTENT: &str = "internal error: inconsistent bundled string declarations";
const OPERATIONS: [&str; 6] = ["create", "reserve", "push", "push_char", "clear", "free"];

#[derive(Debug, Clone, PartialEq)]
pub(super) struct StringBindings {
    pub(super) module: ModuleId,
    ty: StructId,
    std: ModuleId,
    operations: [FunctionId; 6],
}

pub(super) fn invalid_bindings(program: &Program, module: ModuleId) -> Diagnostic {
    Diagnostic::new(INCONSISTENT, import_span(program, module))
}

pub(super) fn keep_only_inconsistency(diagnostics: &mut Vec<Diagnostic>) {
    if let Some(index) = diagnostics.iter().position(|d| d.message == INCONSISTENT) {
        diagnostics.swap(0, index);
        diagnostics.truncate(1);
    }
}

pub(super) fn report_internal_use(
    id: StructId,
    operation: &str,
    span: Span,
    cx: &mut TypingContext<'_>,
) -> bool {
    if !cx
        .globals
        .string
        .as_ref()
        .is_some_and(|bindings| bindings.module != cx.current_module && bindings.ty == id)
    {
        return false;
    }
    cx.report(
        format!("`string.String` {operation}; use the string operations"),
        span,
    );
    true
}

/// 読み出し計画はTask 4.1で追加する。ここでは記録済みの基底型を使い更新と参照を保護する。
pub(super) fn is_external_length(place: &Expression, cx: &TypingContext<'_>) -> bool {
    let Expression::MemberAccess { object, member, .. } = place else {
        return false;
    };
    let Some(bindings) = &cx.globals.string else {
        return false;
    };
    if bindings.module == cx.current_module || member.value != "len" {
        return false;
    }
    let TypingOwner::Body(body) = cx.owner else {
        return false;
    };
    cx.body_analyses.get(body).is_some_and(|facts| {
        facts
            .expression_types
            .iter()
            .rev()
            .any(|(span, ty)| *span == object.span() && *ty == ResolvedType::Struct(bindings.ty))
    })
}

impl StringBindings {
    pub(super) fn resolve(
        program: &Program,
        globals: &ResolvedGlobals,
        module: ModuleId,
    ) -> Option<Self> {
        let mut bindings = Self {
            module,
            ty: Self::resolve_type(program, globals, module)?,
            std: Import::resolve(&program.imports, module, "std")?,
            operations: [FunctionId(0); 6],
        };
        for (slot, operation) in OPERATIONS.into_iter().enumerate() {
            bindings.operations[slot] = bindings.resolve_operation(program, globals, operation)?;
        }
        Some(bindings)
    }

    fn resolve_type(
        program: &Program,
        globals: &ResolvedGlobals,
        module: ModuleId,
    ) -> Option<StructId> {
        let alloc = globals.alloc.as_ref()?;
        let bundled_alloc = globals.source_types.bundled_alloc?;
        if Import::resolve(&program.imports, module, "alloc") != Some(bundled_alloc) {
            return None;
        }
        let (source, definition) = unique(
            program
                .structs
                .iter()
                .enumerate()
                .filter(|(_, s)| s.module == module && s.name.value == "String"),
        )?;
        let ty = unique(globals.struct_origins.iter().enumerate().filter_map(
            |(index, origin)| {
                (origin.declaration == generic_types::NamedTypeDeclId::Struct(source)
                    && origin.arguments.is_empty())
                .then_some(StructId(index))
            },
        ))?;
        if definition.public.is_none()
            || !definition.type_parameters.is_empty()
            || definition.move_span.is_none()
            || definition.repr_c.is_some()
            || !globals.is_struct_public(ty)
            || definition.fields.len() != 2
        {
            return None;
        }
        let [block, len] = globals.structs.get(ty.0)?.fields.as_slice() else {
            return None;
        };
        (block.name == "block"
            && block.ty == ResolvedType::Struct(alloc.block)
            && len.name == "len"
            && len.ty == primitive_type("i64")?)
        .then_some(ty)
    }

    fn resolve_operation(
        &self,
        program: &Program,
        globals: &ResolvedGlobals,
        operation: &str,
    ) -> Option<FunctionId> {
        let (index, function) = unique(program.functions.iter().enumerate().filter(|(_, f)| {
            f.module == self.module
                && f.owner == FunctionOwner::TopLevel
                && f.name.value == operation
        }))?;
        let id = FunctionId(index);
        let generic = operation != "clear";
        if function.public.is_none()
            || function.export.is_some()
            || function.callback.is_some()
            || function.type_parameters.len() != usize::from(generic)
            || globals.function_public.get(index) != Some(&true)
            || !globals.function_names.iter().any(|(_, known)| *known == id)
        {
            return None;
        }
        if generic {
            let TypeSyntax::Reference {
                mut_span: Some(_),
                referent,
                ..
            } = &function.params.first()?.param_type
            else {
                return None;
            };
            if !matches!(referent.as_ref(), TypeSyntax::Named { name, module: None, arguments, .. }
                if name == &function.type_parameters[0].value && arguments.is_empty())
            {
                return None;
            }
            let [bounds] = function.bounds.as_slice() else {
                return None;
            };
            let [bound] = bounds.as_slice() else {
                return None;
            };
            if globals.resolve_trait_ref(self.module, bound).ok()?
                != globals.alloc.as_ref()?.allocator
            {
                return None;
            }
        } else if !function.bounds.is_empty() {
            return None;
        }
        // 具体化の作業表にある汎用宣言の署名は意図的にUnknownとなる。
        // 実際の具体化署名は登録後に同じ契約で照合する。
        if globals.source_types.concrete_check && generic {
            return Some(id);
        }
        let signature = globals.signatures.get(index)?;
        let allocator = if generic {
            let parameter = &signature.params.first()?.ty;
            if !matches!(parameter, ResolvedType::Unknown)
                && *parameter
                    != (ResolvedType::OpaqueParameter {
                        declaration: id,
                        index: 0,
                    })
            {
                return None;
            }
            parameter.clone()
        } else {
            ResolvedType::Unit
        };
        (*signature == self.signature(operation, allocator, globals)?).then_some(id)
    }

    fn signature(
        &self,
        operation: &str,
        allocator: ResolvedType,
        globals: &ResolvedGlobals,
    ) -> Option<FunctionSignature> {
        let value = |ty| ParameterType {
            ty,
            passing: ParameterPassing::Value,
        };
        let mutable = |ty| ParameterType {
            ty,
            passing: ParameterPassing::Reference(ReferenceAccess::Mutable),
        };
        let string = ResolvedType::Struct(self.ty);
        let size = primitive_type("i64")?;
        let result = |ok| {
            io::result_of(globals, self.std, ok, globals.alloc.as_ref()?.error)
                .map(ResolvedType::Enum)
        };
        let (rest, return_type) = match operation {
            "create" => (vec![value(size)], result(string)?),
            "reserve" => (
                vec![mutable(string), value(size)],
                result(ResolvedType::Unit)?,
            ),
            "push" => (
                vec![mutable(string), value(ResolvedType::StrView)],
                result(ResolvedType::Unit)?,
            ),
            "push_char" => (
                vec![mutable(string), value(ResolvedType::Char)],
                result(ResolvedType::Unit)?,
            ),
            "clear" => {
                return Some(FunctionSignature {
                    params: vec![mutable(string)],
                    return_type: ResolvedType::Unit,
                });
            }
            "free" => (vec![value(string)], ResolvedType::Unit),
            _ => return None,
        };
        Some(FunctionSignature {
            params: std::iter::once(mutable(allocator)).chain(rest).collect(),
            return_type,
        })
    }

    pub(super) fn valid_instance(
        &self,
        key: &generic_types::InstanceKey,
        signature: &FunctionSignature,
        globals: &ResolvedGlobals,
    ) -> bool {
        let Some(operation) = self
            .operations
            .iter()
            .zip(OPERATIONS)
            .find_map(|(&id, name)| (id == key.declaration).then_some(name))
        else {
            return true;
        };
        let [allocator] = key.arguments.as_slice() else {
            return false;
        };
        self.signature(operation, allocator.clone(), globals)
            .as_ref()
            == Some(signature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TargetProfile;
    use crate::modules::{InMemoryModuleSource, resolve_with_test_string};

    fn with_globals(
        profile: TargetProfile,
        check: impl FnOnce(&Program, &ResolvedGlobals, &[NamedTypeId]),
    ) {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            "import string; import alloc; import std;
            struct StringInner { text: string.String, id: i64 }
            struct StringOuter { value: StringInner }
            fn exercise(a: &mut alloc.Fixed) -> std.Result<Unit, alloc.Error> {
                let mut s = string.create(&mut a, 1)?;
                string.reserve(&mut a, &mut s, 2)?;
                string.push(&mut a, &mut s, \"a\")?;
                string.push_char(&mut a, &mut s, 'b')?;
                string.clear(&mut s);
                string.free(&mut a, s);
                return std.Result::<Unit, alloc.Error>::Ok(());
            }
            fn main() {}",
        );
        let (mut loaded, std) = resolve_with_test_string(
            "main.cyt",
            &sources,
            profile,
            include_str!("../stdlib/string.cyt"),
        )
        .unwrap();
        let (checked, formats) = std
            .map(|std| crate::attach_helpers(&mut loaded, std))
            .unzip();
        let facts = const_eval::prepare_with_alloc(&loaded.program, loaded.bundled_alloc_module);
        assert!(facts.diagnostics.is_empty(), "{:?}", facts.diagnostics);
        let (_, inputs, diagnostics, _) = generic_types::type_declaration_bodies(
            &loaded.program,
            checked,
            &facts.facts,
            iterator_for::Checking::new(Some(&loaded.sources), None, formats.as_ref()),
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        check(&loaded.program, &inputs.globals, &inputs.order);
    }

    #[test]
    fn resolved_declarations_reject_schema_signature_and_origin_corruption() {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            with_globals(profile, |program, globals, _| {
                let bindings = globals.string.as_ref().unwrap();
                assert_eq!(
                    StringBindings::resolve(program, globals, bindings.module).as_ref(),
                    Some(bindings)
                );
                let mut wrong = globals.clone();
                wrong.structs[bindings.ty.0].fields[1].ty = primitive_type("i32").unwrap();
                assert!(StringBindings::resolve(program, &wrong, bindings.module).is_none());
                let mut wrong = globals.clone();
                wrong.struct_origins[bindings.ty.0]
                    .arguments
                    .push(ResolvedType::Unit);
                assert!(StringBindings::resolve(program, &wrong, bindings.module).is_none());
                for id in bindings.operations {
                    let mut wrong = globals.clone();
                    wrong.signatures[id.0].return_type = primitive_type("i32").unwrap();
                    assert!(StringBindings::resolve(program, &wrong, bindings.module).is_none());
                }
            });
        }
    }

    #[test]
    fn concrete_operation_signatures_are_checked_against_declaration_origins() {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            with_globals(profile, |_, globals, _| {
                let bindings = globals.string.as_ref().unwrap();
                let mut checked = HashSet::new();
                for call in globals.source_types.calls.values() {
                    if !bindings.operations.contains(&call.target) {
                        continue;
                    }
                    let key = generic_types::InstanceKey {
                        declaration: call.target,
                        arguments: call.type_arguments.clone(),
                    };
                    assert!(bindings.valid_instance(&key, &call.signature, globals));
                    checked.insert(call.target);
                    let mut wrong = call.signature.clone();
                    wrong.params[0].passing = ParameterPassing::Value;
                    assert!(!bindings.valid_instance(&key, &wrong, globals));
                    let mut wrong = call.signature.clone();
                    wrong.return_type = primitive_type("i32").unwrap();
                    assert!(!bindings.valid_instance(&key, &wrong, globals));
                    let mut wrong = key;
                    wrong.arguments.clear();
                    assert!(!bindings.valid_instance(&wrong, &call.signature, globals));
                }
                assert_eq!(
                    checked.len(),
                    5,
                    "all generic public operations must have concrete calls"
                );
            });
        }
    }

    #[test]
    fn actual_string_size_and_move_rules_propagate_through_nested_types() {
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            with_globals(profile, |program, globals, order| {
                let moves = moves::MoveKinds::of(program, &globals.structs, &globals.enums);
                let (sizes, violations) = measure_named_sizes(globals, order);
                assert!(violations.is_empty());
                let ty = ResolvedType::Struct(globals.string.as_ref().unwrap().ty);
                assert_eq!(object_size_lower_bound(&ty, &sizes), 26);
                assert!(moves.contains_move(&ty));
                for name in ["StringInner", "StringOuter"] {
                    let id = StructId(
                        globals
                            .structs
                            .iter()
                            .position(|schema| schema.name == name)
                            .unwrap(),
                    );
                    let nested = ResolvedType::Struct(id);
                    assert_eq!(object_size_lower_bound(&nested, &sizes), 34);
                    assert!(moves.contains_move(&nested));
                }
                let pair = ResolvedType::Tuple(vec![ty.clone(), primitive_type("i64").unwrap()]);
                assert_eq!(object_size_lower_bound(&pair, &sizes), 34);
                assert!(moves.contains_move(&pair));
                let array = ResolvedType::Array {
                    element: Box::new(pair),
                    length: 3,
                };
                assert_eq!(object_size_lower_bound(&array, &sizes), 102);
                assert!(moves.aggregate_element_is_forbidden(&array));
                let oversized = ResolvedType::Array {
                    element: Box::new(ty),
                    length: OBJECT_SIZE_LIMIT / 26 + 1,
                };
                assert!(aggregate_size_exceeds_limit(&oversized, &sizes));
            });
        }
    }
}
