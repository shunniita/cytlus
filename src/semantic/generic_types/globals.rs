use super::instances::{FrozenTypes, Instances};
use super::*;

pub(in crate::semantic) struct ResolvedFunctions {
    nullable_opaque_returns: HashMap<FunctionId, NullableOpaqueReturn>,
    pub(in crate::semantic) type_functions: traits::TypeFunctions,
    raw: RawFunctions,
    signatures: Vec<FunctionSignature>,
    merged: MergedExterns,
}

#[derive(Clone)]
pub(in crate::semantic) struct GlobalInputs {
    pub(in crate::semantic) provenance: super::instances::TypeProvenance,
    pub(in crate::semantic) globals: ResolvedGlobals,
    pub(in crate::semantic) moves: moves::MoveKinds,
    pub(in crate::semantic) declarations: DeclarationTypes,
    pub(in crate::semantic) references: references::ReferenceTable,
    pub(in crate::semantic) order: Vec<NamedTypeId>,
    pub(in crate::semantic) definitions: Vec<TypeDefinition>,
    pub(in crate::semantic) merged: MergedExterns,
}

impl GlobalInputs {
    pub(in crate::semantic) fn check_invariants(&self) {
        debug_assert_eq!(
            self.globals.structs.len(),
            self.globals.struct_origins.len()
        );
        debug_assert_eq!(self.globals.enums.len(), self.globals.enum_origins.len());
        debug_assert_eq!(
            self.globals.signatures.len(),
            self.globals.signature_spans.len()
        );
        debug_assert!(
            self.order
                .iter()
                .all(|id| self.moves.type_is_valid(&id.resolved()))
        );
        debug_assert!(self.definitions.len() >= self.order.len());
        for (index, span) in self.globals.signature_spans.iter().enumerate() {
            debug_assert_eq!(
                self.declarations.type_at(*span),
                Some(&self.globals.signatures[index].return_type)
            );
        }
        debug_assert!(self.references.parameters.len() <= self.declarations.entries.len());
        debug_assert!(
            self.globals
                .signatures
                .iter()
                .enumerate()
                .all(|(index, _)| self.merged.canonical(FunctionId(index)).0
                    < self.globals.signatures.len())
        );
    }
}

#[cfg(test)]
pub(in crate::semantic) fn collect_function_declarations(
    program: &Program,
    declarations: &TypeDeclarations<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) -> RawFunctions {
    collect_function_declarations_with_constants(
        program,
        declarations,
        &const_eval::ConstIndex::default(),
        diagnostics,
    )
}

pub(in crate::semantic) fn collect_function_declarations_with_constants(
    program: &Program,
    declarations: &TypeDeclarations<'_>,
    constants: &const_eval::ConstIndex,
    diagnostics: &mut Vec<Diagnostic>,
) -> RawFunctions {
    let named = |kind: bool| {
        declarations
            .declarations
            .iter()
            .filter(move |d| {
                matches!(d.id, NamedTypeDeclId::Struct(_)) == kind
                    && declarations.names.get(&(d.module, d.name.value.clone())) == Some(&d.id)
            })
            .map(|d| (d.module, d.name.value.as_str()))
    };
    collect_functions_with_constants(
        program,
        named(true).chain(
            declarations
                .opaque
                .names
                .keys()
                .map(|(module, name)| (*module, name.as_str())),
        ),
        named(false),
        constants,
        diagnostics,
    )
}

/// 具体化した本体の検査では、汎用関数の宣言自体の型は使いません。
/// 依存するスライスを取る関数だけは、拒否された呼び出しの実引数を見分けられるよう、スライスの位置を残します。
fn uninstantiated_signature(
    signature: &RawSignature,
    declarations: &TypeDeclarations<'_>,
) -> FunctionSignature {
    let depends = |element: &TypeSyntax| {
        let (module, parameters) = (signature.module, &signature.type_parameters);
        let position = TypePosition::SliceElement;
        declarations
            .bind(
                element,
                module,
                parameters,
                position,
                false,
                &mut Vec::new(),
            )
            .is_some_and(|ty| ty.depends_on_parameter())
    };
    let slices: Vec<_> = signature
        .params
        .iter()
        .map(|(_, syntax)| lent_slice_syntax(syntax))
        .collect();
    let keeps_slices = slices.iter().flatten().any(|(element, _)| depends(element));
    let parameter = |slice: Option<(&TypeSyntax, ReferenceAccess)>| match slice {
        Some((_, access)) if keeps_slices => ParameterType {
            ty: ResolvedType::Slice {
                element: Box::new(ResolvedType::Unknown),
                access,
            },
            passing: ParameterPassing::Reference(access),
        },
        _ => ParameterType {
            ty: ResolvedType::Unknown,
            passing: ParameterPassing::Value,
        },
    };
    FunctionSignature {
        params: slices.into_iter().map(parameter).collect(),
        return_type: ResolvedType::Unknown,
    }
}

fn lent_slice_syntax(syntax: &TypeSyntax) -> Option<(&TypeSyntax, ReferenceAccess)> {
    let TypeSyntax::Reference {
        referent, mut_span, ..
    } = syntax
    else {
        return None;
    };
    match referent.as_ref() {
        TypeSyntax::Slice { element, .. } if mut_span.is_some() => {
            Some((element, ReferenceAccess::Mutable))
        }
        TypeSyntax::Slice { element, .. } => Some((element, ReferenceAccess::Shared)),
        _ => None,
    }
}

pub(in crate::semantic) fn check_globals(
    program: &Program,
    declarations: &TypeDeclarations<'_>,
    instances: &Instances,
    raw: RawFunctions,
    diagnostics: &mut Vec<Diagnostic>,
) -> ResolvedFunctions {
    let kinds = moves::MoveKinds::of(program, &instances.structs, &instances.enums);
    let source_type = |syntax: &TypeSyntax| {
        instances
            .source_uses
            .type_at(syntax.span())
            .expect("all signature types must be collected")
            .clone()
    };
    let mut signatures = Vec::new();
    let mut nullable_opaque_returns = HashMap::new();
    for signature in &raw.raw_signatures {
        if instances.source_uses.concrete_check && !signature.type_parameters.is_empty() {
            signatures.push(uninstantiated_signature(signature, declarations));
            continue;
        }
        let public = signature.checks_public_types();
        let is_external_named_referent = |qualifier: Option<&str>, name: &str| {
            let module = signature.module;
            let target = qualifier.map_or(Some(module), |alias| {
                crate::ast::Import::resolve(declarations.imports, module, alias)
            });
            target.is_some_and(|target| {
                matches!(
                    declarations.opaque.resolve(target, name),
                    Some(ResolvedType::OpaqueHandle(_))
                ) || matches!(
                    declarations.names.get(&(target, name.to_owned())),
                    Some(&NamedTypeDeclId::Struct(source))
                        if program.structs[source].type_parameters.is_empty()
                            && program.structs[source].repr_c.is_some()
                )
            })
        };
        let mut params = Vec::new();
        for (index, (_, syntax)) in signature.params.iter().enumerate() {
            let (mut ty, passing) = if signature.rejected_lengths[index] {
                (ResolvedType::Unknown, ParameterPassing::Value)
            } else if signature.callback_data[index].is_some() {
                c_callbacks::state_type_syntax(syntax, diagnostics).map_or(
                    (ResolvedType::Unknown, ParameterPassing::Value),
                    |(syntax, _, passing)| (source_type(syntax), passing),
                )
            } else if signature.abi_kind == Some(FunctionAbi::External)
                && matches!(syntax, TypeSyntax::Function { .. })
            {
                (
                    c_callbacks::resolve_type(
                        syntax,
                        |syntax, _, _| source_type(syntax),
                        diagnostics,
                    ),
                    ParameterPassing::Value,
                )
            } else {
                parameter_type_syntax_with(
                    syntax,
                    signature.abi_kind,
                    is_external_named_referent,
                    diagnostics,
                )
                .map_or(
                    (ResolvedType::Unknown, ParameterPassing::Value),
                    |(syntax, _, passing)| (source_type(syntax), passing),
                )
            };
            c_callbacks::check_type(
                syntax,
                &ty,
                |syntax, ty, is_return, passing, diagnostics| {
                    let invalid_storage = kinds.check_aggregate_storage(syntax, ty, diagnostics);
                    if !invalid_storage && passing == ParameterPassing::Value {
                        validate_abi_type(
                            ty,
                            FunctionAbi::Callback,
                            if is_return {
                                SignatureSlot::Return
                            } else {
                                SignatureSlot::Parameter
                            },
                            syntax.span(),
                            abi_metadata(ty, program, declarations, instances),
                            &kinds,
                            diagnostics,
                        );
                    }
                },
                diagnostics,
            );
            closures::check_signature(
                syntax,
                &mut ty,
                &|ty| signature_copy_type(ty, instances, &kinds),
                diagnostics,
            );
            if public {
                check_public_type(
                    &ty,
                    syntax.span(),
                    signature.module,
                    declarations,
                    instances,
                    diagnostics,
                );
            }
            if let Some(abi) = signature.abi_kind
                && signature.callback_data[index].is_none()
                && !kinds.check_aggregate_storage(syntax, &ty, diagnostics)
                && !(abi == FunctionAbi::Callback && passing != ParameterPassing::Value)
            {
                validate_abi_type(
                    &ty,
                    abi,
                    SignatureSlot::of_parameter(passing),
                    syntax.span(),
                    abi_metadata(&ty, program, declarations, instances),
                    &kinds,
                    diagnostics,
                );
            }
            let parameter = ParameterType { ty, passing };
            parameter.assert_slice_passing();
            params.push(parameter);
        }
        c_callbacks::check_bindings(signature, &params, diagnostics);
        let result = signature
            .return_type
            .as_ref()
            .map_or(ResolvedType::Unit, source_type);
        let span = signature.return_type.as_ref().map(TypeSyntax::span);
        if public && let Some(span) = span {
            check_public_type(
                &result,
                span,
                signature.module,
                declarations,
                instances,
                diagnostics,
            );
        }
        if let Some(abi) = signature.abi_kind {
            let index = signatures.len();
            let span = span.unwrap_or(raw.function_name_spans[index]);
            let invalid_storage = signature
                .return_type
                .as_ref()
                .is_some_and(|syntax| kinds.check_aggregate_storage(syntax, &result, diagnostics));
            let nullable = (abi == FunctionAbi::External)
                .then(|| nullable_opaque_return(&result, declarations, instances))
                .flatten();
            if let Some(nullable) = nullable {
                nullable_opaque_returns.insert(FunctionId(index), nullable);
            } else if !invalid_storage {
                validate_abi_type(
                    &result,
                    abi,
                    SignatureSlot::Return,
                    span,
                    abi_metadata(&result, program, declarations, instances),
                    &kinds,
                    diagnostics,
                );
            }
        }
        signatures.push(FunctionSignature {
            params,
            return_type: result,
        });
    }
    let repr_c: Vec<_> = declarations
        .declarations
        .iter()
        .filter_map(|declaration| {
            let NamedTypeDeclId::Struct(source) = declaration.id else {
                return None;
            };
            if declarations
                .names
                .get(&(declaration.module, declaration.name.value.clone()))
                != Some(&declaration.id)
            {
                return None;
            }
            let definition = &program.structs[source];
            let attribute = definition.repr_c?;
            if !declaration.parameters.is_empty() {
                return None;
            }
            let NamedTypeId::Struct(id) =
                instances.singletons[declarations.declaration_index(declaration.id)]?
            else {
                unreachable!()
            };
            let mut field_names = HashSet::new();
            Some(ReprCStruct {
                module: declaration.module,
                name: &declaration.name.value,
                span: declaration.name.token.span,
                attribute,
                fields: definition
                    .fields
                    .iter()
                    .filter(|field| field_names.insert(field.name.value.as_str()))
                    .map(|field| (&field.name, &field.field_type))
                    .collect(),
                schema: &instances.structs[id.0],
            })
        })
        .collect();
    let type_names: Vec<_> = declarations
        .declarations
        .iter()
        .filter(|d| {
            matches!(d.id, NamedTypeDeclId::Struct(_))
                && d.parameters.is_empty()
                && declarations.names.get(&(d.module, d.name.value.clone())) == Some(&d.id)
        })
        .map(|d| (d.module, d.name.value.as_str()))
        .collect();
    validate_repr_c_definitions(
        program,
        &repr_c,
        &type_names,
        &|id| {
            let NamedTypeDeclId::Struct(source) = instances.struct_origins[id.0].declaration else {
                unreachable!()
            };
            instances.struct_origins[id.0].arguments.is_empty()
                && program.structs[source].repr_c.is_some()
        },
        &|ty| contains_generic(ty, instances, &mut Vec::new()),
        &kinds,
        diagnostics,
    );
    let fixed = repr_c
        .iter()
        .map(|definition| FixedDecl {
            module: definition.module,
            name: definition.name.to_owned(),
            span: definition.span,
            kind: FixedKind::ReprC,
        })
        .collect();
    let merged = validate_and_merge_fixed_names(
        program,
        &raw.rejected_function_names,
        fixed,
        &signatures,
        &raw.extern_layouts,
        diagnostics,
    );
    // 署名に誤りがあると型表を確定できない場合も、後続の重複は診断する
    let type_functions = traits::resolve_type_impls(
        program,
        &declarations.type_impl_headers,
        &declarations.names,
        |implementation| {
            instances
                .source_uses
                .type_at(implementation.self_type.span())
                .cloned()
        },
        diagnostics,
    );
    ResolvedFunctions {
        nullable_opaque_returns,
        type_functions,
        raw,
        signatures,
        merged,
    }
}

fn signature_copy_type(ty: &ResolvedType, instances: &Instances, kinds: &moves::MoveKinds) -> bool {
    fn check(
        ty: &ResolvedType,
        instances: &Instances,
        kinds: &moves::MoveKinds,
        seen: &mut HashSet<NamedTypeId>,
    ) -> bool {
        if kinds.contains_move(ty) {
            return false;
        }
        let id = match ty {
            ResolvedType::Struct(id) => NamedTypeId::Struct(*id),
            ResolvedType::Enum(id) => NamedTypeId::Enum(*id),
            ResolvedType::Tuple(elements) => {
                return elements.iter().all(|ty| check(ty, instances, kinds, seen));
            }
            ResolvedType::Array { element, .. } => return check(element, instances, kinds, seen),
            ResolvedType::OpaqueParameter { .. }
            | ResolvedType::Function { .. }
            | ResolvedType::Slice { .. } => return false,
            _ => return true,
        };
        if !seen.insert(id) {
            return true;
        }
        if !origin(instances, id)
            .arguments
            .iter()
            .all(|ty| check(ty, instances, kinds, seen))
        {
            return false;
        }
        match id {
            NamedTypeId::Struct(id) => instances.structs[id.0]
                .fields
                .iter()
                .all(|field| check(&field.ty, instances, kinds, seen)),
            NamedTypeId::Enum(id) => instances.enums[id.0]
                .variants
                .iter()
                .flat_map(|variant| &variant.payload)
                .all(|field| check(&field.ty, instances, kinds, seen)),
        }
    }
    check(ty, instances, kinds, &mut HashSet::new())
}

fn origin(instances: &Instances, id: NamedTypeId) -> &ConcreteOrigin {
    match id {
        NamedTypeId::Struct(id) => &instances.struct_origins[id.0],
        NamedTypeId::Enum(id) => &instances.enum_origins[id.0],
    }
}

fn check_public_type(
    ty: &ResolvedType,
    span: Span,
    module: ModuleId,
    declarations: &TypeDeclarations<'_>,
    instances: &Instances,
    diagnostics: &mut Vec<Diagnostic>,
) {
    fn private_type(
        ty: &ResolvedType,
        module: ModuleId,
        declarations: &TypeDeclarations<'_>,
        instances: &Instances,
        seen: &mut Vec<NamedTypeId>,
    ) -> Option<NamedTypeDeclId> {
        let id = match ty {
            ResolvedType::Struct(id) => NamedTypeId::Struct(*id),
            ResolvedType::Enum(id) => NamedTypeId::Enum(*id),
            ResolvedType::CCallback {
                parameters,
                return_type,
            } => {
                return parameters
                    .iter()
                    .map(|p| &p.ty)
                    .chain(std::iter::once(&**return_type))
                    .find_map(|ty| private_type(ty, module, declarations, instances, seen));
            }
            ResolvedType::Function {
                parameters,
                return_type,
            } => {
                return parameters
                    .iter()
                    .chain(std::iter::once(&**return_type))
                    .find_map(|ty| private_type(ty, module, declarations, instances, seen));
            }
            ResolvedType::Tuple(elements) => {
                return elements.iter().find_map(|element| {
                    private_type(element, module, declarations, instances, seen)
                });
            }
            ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
                return private_type(element, module, declarations, instances, seen);
            }
            _ => return None,
        };
        if seen.contains(&id) {
            return None;
        }
        seen.push(id);
        let origin = origin(instances, id);
        let declaration = declarations.declaration(origin.declaration);
        if declaration.module == module && !declaration.public {
            return Some(declaration.id);
        }
        origin
            .arguments
            .iter()
            .find_map(|ty| private_type(ty, module, declarations, instances, seen))
    }
    if let Some(id) = private_type(ty, module, declarations, instances, &mut Vec::new()) {
        let declaration = declarations.declaration(id);
        diagnostics.push(Diagnostic::new(
            format!(
                "{} `{}` is not public and cannot be used in a public declaration",
                id.kind(),
                declaration.name.value
            ),
            span,
        ));
    }
}

fn contains_generic(ty: &ResolvedType, instances: &Instances, seen: &mut Vec<NamedTypeId>) -> bool {
    let id = match ty {
        ResolvedType::Struct(id) => NamedTypeId::Struct(*id),
        ResolvedType::Enum(id) => NamedTypeId::Enum(*id),
        ResolvedType::Tuple(elements) => {
            return elements
                .iter()
                .any(|element| contains_generic(element, instances, seen));
        }
        ResolvedType::Array { element, .. } => return contains_generic(element, instances, seen),
        _ => return false,
    };
    if seen.contains(&id) {
        return false;
    }
    seen.push(id);
    if !origin(instances, id).arguments.is_empty() {
        return true;
    }
    match id {
        NamedTypeId::Struct(id) => instances.structs[id.0]
            .fields
            .iter()
            .any(|field| contains_generic(&field.ty, instances, seen)),
        NamedTypeId::Enum(id) => instances.enums[id.0]
            .variants
            .iter()
            .flat_map(|variant| &variant.payload)
            .any(|payload| contains_generic(&payload.ty, instances, seen)),
    }
}

fn nullable_opaque_return(
    ty: &ResolvedType,
    declarations: &TypeDeclarations<'_>,
    instances: &Instances,
) -> Option<NullableOpaqueReturn> {
    let ResolvedType::Enum(option) = ty else {
        return None;
    };
    let origin = instances.enum_origins.get(option.0)?;
    let declaration = declarations.declaration(origin.declaration);
    if Some(declaration.module) != instances.standard_module || declaration.name.value != "Option" {
        return None;
    }
    let [ResolvedType::OpaqueHandle(handle)] = origin.arguments.as_slice() else {
        return None;
    };
    Some(NullableOpaqueReturn {
        option: *option,
        handle: *handle,
    })
}

fn abi_metadata<'a>(
    ty: &ResolvedType,
    program: &Program,
    declarations: &'a TypeDeclarations<'_>,
    instances: &Instances,
) -> AbiTypeMetadata<'a> {
    let ty = abi_named_type(ty);
    let (name, repr_c) = if let ResolvedType::Struct(id) = ty {
        let declaration = declarations.declaration(instances.struct_origins[id.0].declaration);
        let NamedTypeDeclId::Struct(source) = declaration.id else {
            unreachable!()
        };
        (
            Some(declaration.name.value.as_str()),
            declaration.parameters.is_empty() && program.structs[source].repr_c.is_some(),
        )
    } else {
        (None, false)
    };
    AbiTypeMetadata {
        name,
        repr_c,
        generic: contains_generic(ty, instances, &mut Vec::new()),
    }
}

pub(in crate::semantic) fn finish_globals(
    program: &Program,
    declarations: &TypeDeclarations<'_>,
    frozen: FrozenTypes,
    mut functions: ResolvedFunctions,
    diagnostics: &mut Vec<Diagnostic>,
) -> GlobalInputs {
    let declaration_check = frozen.source_uses.concrete_check
        || !frozen.source_uses.parameters.is_empty()
        || !frozen.source_uses.calls.is_empty();
    if declaration_check {
        for signature in &mut functions.signatures {
            for parameter in &mut signature.params {
                let position_only = matches!(&parameter.ty, ResolvedType::Slice { element, .. }
                    if **element == ResolvedType::Unknown);
                if !position_only && !frozen.moves.type_is_valid(&parameter.ty) {
                    parameter.ty = ResolvedType::Unknown;
                }
            }
            if !frozen.moves.type_is_valid(&signature.return_type) {
                signature.return_type = ResolvedType::Unknown;
            }
        }
    }
    let names = |origins: &[ConcreteOrigin]| {
        origins
            .iter()
            .map(|origin| {
                let declaration = declarations.declaration(origin.declaration);
                (
                    (declaration.module, declaration.name.value.clone()),
                    declaration.public,
                )
            })
            .collect::<Vec<_>>()
    };
    let struct_metadata = names(&frozen.struct_origins);
    let enum_metadata = names(&frozen.enum_origins);
    let mut declaration_types = DeclarationTypes {
        aggregate_uses: frozen.aggregate_uses,
        ..DeclarationTypes::default()
    };
    let mut references = references::ReferenceTable::default();
    for (index, (raw, signature)) in functions
        .raw
        .raw_signatures
        .iter()
        .zip(&functions.signatures)
        .enumerate()
    {
        for ((pattern, _), parameter) in raw.params.iter().zip(&signature.params) {
            if let Some(name) = pattern.binding_name() {
                declaration_types.register(name.token.span, parameter.ty.clone());
                references
                    .parameters
                    .push((name.token.span, parameter.passing));
            }
        }
        declaration_types.register(
            functions.raw.function_name_spans[index],
            signature.return_type.clone(),
        );
    }
    let mut globals = ResolvedGlobals {
        string: None,
        array: None,
        io: None,
        alloc: None,
        callback_functions: crate::semantic::c_callbacks::definition_ids(
            &functions.raw.raw_signatures,
        ),
        extern_layouts: functions.raw.extern_layouts,
        nullable_opaque_returns: functions.nullable_opaque_returns,
        opaque: declarations.opaque.clone(),
        type_impl_headers: declarations.type_impl_headers.clone(),
        traits: traits::TraitTable::new(functions.raw.trait_names),
        function_bounds: Vec::new(),
        invalid_function_bounds: HashSet::new(),
        has_prior_diagnostics: false,
        constants: declarations.constants.clone(),
        array_lengths: declarations.array_lengths.clone(),
        type_declarations: declarations
            .declarations
            .iter()
            .filter(|declaration| {
                declarations
                    .names
                    .get(&(declaration.module, declaration.name.value.clone()))
                    == Some(&declaration.id)
            })
            .map(|declaration| TypeDeclarationInfo {
                id: declaration.id,
                module: declaration.module,
                name: declaration.name.value.clone(),
                public: declaration.public,
                type_parameters: declaration.parameters.len(),
                variants: match declaration.id {
                    NamedTypeDeclId::Struct(_) => Vec::new(),
                    NamedTypeDeclId::Enum(index) => program.enums[index]
                        .variants
                        .iter()
                        .map(|variant| (variant.name.value.clone(), variant.payload.len()))
                        .collect(),
                },
            })
            .collect(),
        struct_origins: frozen.struct_origins,
        enum_origins: frozen.enum_origins,
        source_types: frozen.source_uses,
        structs: frozen.structs,
        enums: frozen.enums,
        struct_names: struct_metadata
            .iter()
            .enumerate()
            .map(|(index, (name, _))| (name.clone(), StructId(index)))
            .collect(),
        enum_names: enum_metadata
            .iter()
            .enumerate()
            .map(|(index, (name, _))| (name.clone(), EnumId(index)))
            .collect(),
        struct_public: struct_metadata.iter().map(|(_, public)| *public).collect(),
        enum_public: enum_metadata.iter().map(|(_, public)| *public).collect(),
        rejected_struct_names: Vec::new(),
        rejected_enum_names: Vec::new(),
        function_names: functions.raw.function_names,
        signature_spans: functions.raw.function_name_spans,
        function_public: functions
            .raw
            .raw_signatures
            .iter()
            .map(|raw| raw.is_public)
            .collect(),
        signatures: functions.signatures,
        rejected_function_names: functions.raw.rejected_function_names,
        imports: program.imports.clone(),
    };
    globals.traits.type_functions = functions.type_functions;
    globals.resolve_traits(program, &frozen.moves, diagnostics);
    globals.resolve_function_bounds(program, diagnostics);
    let mut moves = frozen.moves;
    moves.apply_copy_bounds(program, &globals);
    let mut provenance = frozen.provenance;
    for (id, error) in owned_array::violations(&globals, &moves) {
        provenance.record_error(NamedTypeId::Struct(id), error);
    }
    let result = GlobalInputs {
        provenance,
        globals,
        moves,
        order: frozen.order,
        definitions: frozen.definitions,
        declarations: declaration_types,
        references,
        merged: functions.merged,
    };
    if !declaration_check {
        result.check_invariants();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::modules::{InMemoryModuleSource, load_program};
    use crate::parser::Parser;

    fn globals(program: &Program) -> (Option<GlobalInputs>, Vec<Diagnostic>) {
        let mut diagnostics = Vec::new();
        let declarations = super::super::collect(program, &mut diagnostics);
        let functions = collect_function_declarations(program, &declarations, &mut diagnostics);
        let instances = instantiate(program, &declarations, &mut diagnostics);
        let functions = check_globals(
            program,
            &declarations,
            &instances,
            functions,
            &mut diagnostics,
        );
        let frozen = freeze(program, instances, &mut diagnostics);
        let inputs = frozen.map(|frozen| {
            finish_globals(program, &declarations, frozen, functions, &mut diagnostics)
        });
        (inputs, diagnostics)
    }

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    #[test]
    fn slice_signatures_resolve_concrete_named_array_and_tuple_elements() {
        let program = parse(
            "struct Box<T> { value: T } fn f(a: &[Box<i32>], b: &[[str; 2]], c: &[(i32, bool)]) {}",
        );
        let (inputs, diagnostics) = globals(&program);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let inputs = inputs.unwrap();
        let parameters = &inputs.globals.signatures[0].params;
        assert!(
            parameters
                .iter()
                .all(|p| p.passing == ParameterPassing::Reference(ReferenceAccess::Shared))
        );
        let ResolvedType::Slice { element, .. } = &parameters[0].ty else {
            panic!("{parameters:?}")
        };
        let ResolvedType::Struct(id) = &**element else {
            panic!("{element:?}")
        };
        assert_eq!(
            inputs.globals.structs[id.0].fields[0].ty,
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: true
            }
        );
        assert_eq!(
            parameters[1].ty,
            ResolvedType::Slice {
                element: Box::new(ResolvedType::Array {
                    element: Box::new(ResolvedType::Str),
                    length: 2
                }),
                access: crate::types::ReferenceAccess::Shared
            }
        );
        assert!(
            matches!(&parameters[2].ty, ResolvedType::Slice { element, .. } if matches!(&**element, ResolvedType::Tuple(elements) if elements.len() == 2))
        );
    }

    #[test]
    fn missing_collected_source_types_cannot_fall_back_to_declaration_ids() {
        let source =
            "struct Box<T> { value:T } fn f() { let x: Box<i32> = Box::<i32> { value: 1 }; }";
        let program = parse(source);
        for needle in ["Box<i32>", "Box::<i32> { value: 1 }"] {
            let (inputs, diagnostics) = globals(&program);
            assert!(diagnostics.is_empty());
            let mut inputs = inputs.unwrap();
            let start = source.find(needle).unwrap();
            let span = Span::new(start, start + needle.len());
            let count = inputs.globals.source_types.entries.len();
            inputs
                .globals
                .source_types
                .entries
                .retain(|(site, _)| *site != span);
            assert_eq!(inputs.globals.source_types.entries.len(), count - 1);
            let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                analyze_bodies(
                    &program,
                    &inputs.globals,
                    &inputs.moves,
                    &mut inputs.declarations,
                    &mut inputs.references,
                    &mut Vec::new(),
                );
            }))
            .expect_err("missing collected type must stop semantic analysis");
            let message = failure
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| failure.downcast_ref::<&str>().copied())
                .unwrap();
            assert!(
                message.contains("static type use was not collected"),
                "{message}"
            );
        }
    }

    #[test]
    fn signatures_and_reference_registries_use_concrete_schemas_with_shifted_source_ids() {
        let program = parse(concat!(
            "struct Generic<T> { value:T } #[repr(C)] struct C { x:i32 } ",
            "enum Maybe<T> { None, Some(T) } enum Plain { Only } ",
            "fn normal(p:Generic<i32>,q:&mut Generic<bool>)->Maybe<bool>{} ",
            "extern \"C\" fn external(c:C)->C;",
        ));
        let (inputs, diagnostics) = globals(&program);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let inputs = inputs.unwrap();
        let global = &inputs.globals;
        assert_eq!(global.structs[0].name, "C");
        assert_eq!(
            global.struct_origins[0].declaration,
            NamedTypeDeclId::Struct(1)
        );
        let signature = &global.signatures[0];
        assert_ne!(signature.params[0].ty, signature.params[1].ty);
        assert_eq!(
            signature.params[1].passing,
            ParameterPassing::Reference(ReferenceAccess::Mutable)
        );
        let ResolvedType::Enum(id) = signature.return_type else {
            panic!("expected a concrete enum")
        };
        assert_eq!(
            global.enums[id.0].variants[1].payload[0].ty,
            ResolvedType::Bool
        );
        assert_eq!(
            global.signatures[1].params[0].ty,
            ResolvedType::Struct(StructId(0))
        );
        assert_eq!(
            global.signatures[1].return_type,
            ResolvedType::Struct(StructId(0))
        );
        for (index, parameter) in program.functions[0].params.iter().enumerate() {
            let span = parameter.binding_name().unwrap().token.span;
            assert_eq!(
                inputs.declarations.type_at(span),
                Some(&signature.params[index].ty)
            );
            assert_eq!(
                inputs.references.parameters[index],
                (span, signature.params[index].passing)
            );
        }
        assert!(
            inputs
                .declarations
                .type_at(program.structs[0].fields[0].name.token.span)
                .is_none()
        );
        assert!(
            inputs
                .declarations
                .type_at(program.structs[1].fields[0].name.token.span)
                .is_none()
        );
        let mut diagnostics = Vec::new();
        let resolved = resolve_type(
            &program.functions[0].params[0].param_type,
            TypePosition::Parameter,
            ModuleId(0),
            global,
            &mut diagnostics,
        );
        assert_eq!(resolved, signature.params[0].ty);
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn bodies_record_concrete_fields_payloads_and_literal_contexts_once() {
        let source = concat!(
            "struct Box<T>{value:T} enum Maybe<T>{None,Some(T)} ",
            "fn f(){ let tiny_box=Box::<i8>{value:127};let bool_box=Box::<bool>{value:true};",
            "let opt1=Maybe::<i8>::Some(tiny_box.value);let opt2=Maybe::<bool>::Some(bool_box.value);",
            "let yes=match(opt2){Maybe::Some(payload_b)=>payload_b,Maybe::None()=>false};",
            "let small=match(opt1){Maybe::Some(payload_i)=>payload_i,Maybe::None()=>0i8};}",
        );
        let program = parse(source);
        let (inputs, mut diagnostics) = globals(&program);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let mut inputs = inputs.unwrap();
        let bodies = analyze_bodies(
            &program,
            &inputs.globals,
            &inputs.moves,
            &mut inputs.declarations,
            &mut inputs.references,
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(bodies.used_types.len(), program.functions.len());
        let span = |fragment: &str| {
            let start = source.find(fragment).unwrap();
            Span::new(start, start + fragment.len())
        };
        let i8_type = ResolvedType::Int {
            width: IntWidth::W8,
            signed: true,
        };
        assert_eq!(bodies.literals.type_at(span("127")), Some(&i8_type));
        for (name, ty) in [
            ("payload_b", ResolvedType::Bool),
            ("payload_i", i8_type.clone()),
            ("yes", ResolvedType::Bool),
            ("small", i8_type),
        ] {
            assert_eq!(inputs.declarations.type_at(span(name)), Some(&ty), "{name}");
        }
        let first = bodies
            .constructors
            .constructor_at(span("Maybe::<i8>::Some(tiny_box.value)"))
            .unwrap();
        let second = bodies
            .constructors
            .constructor_at(span("Maybe::<bool>::Some(bool_box.value)"))
            .unwrap();
        assert_ne!(first.enum_id, second.enum_id);
        assert_ne!(
            inputs.declarations.type_at(span("tiny_box")),
            inputs.declarations.type_at(span("bool_box"))
        );
    }

    #[test]
    fn generic_type_display_qualifies_nested_arguments_by_module() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import a; import b; fn f(p:a.Box<b.Value>,q:[b.Box<a.Value>;2]){}",
        );
        sources.add_file("a.cyt", "pub struct Box<T>{value:T} pub struct Value{}");
        sources.add_file("b.cyt", "pub struct Box<T>{value:T} pub struct Value{}");
        let loaded = load_program("root.cyt", &sources).unwrap();
        let (inputs, diagnostics) = globals(&loaded.program);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let inputs = inputs.unwrap();
        let parameters = &inputs.globals.signatures[0].params;
        assert_eq!(
            typing::display_type(&parameters[0].ty, &inputs.globals),
            "a.Box<b.Value>"
        );
        assert_eq!(
            typing::display_type(&parameters[1].ty, &inputs.globals),
            "[b.Box<a.Value>; 2]"
        );
    }

    #[test]
    fn function_errors_are_collected_once_and_later_signatures_are_still_checked() {
        let program = parse(
            "struct Clash<T>{} fn Clash() {} fn later(p:Missing) {} extern \"C\" fn bad(p:Clash<i32>);",
        );
        let (inputs, diagnostics) = globals(&program);
        assert!(inputs.is_none());
        for expected in [
            "function name `Clash` conflicts with struct name `Clash`",
            "undefined type name `Missing`",
            "generic types cannot be used in external function types at the external C boundary",
        ] {
            assert_eq!(
                diagnostics.iter().filter(|d| d.message == expected).count(),
                1,
                "{diagnostics:?}"
            );
        }
    }

    #[test]
    fn private_types_in_root_public_signatures_keep_the_existing_exemption() {
        let program =
            parse("struct Secret{} struct Ph<T>{} pub fn expose(p:Ph<Secret>)->Ph<Secret>{}");
        let (inputs, diagnostics) = globals(&program);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(inputs.is_some());
    }

    #[test]
    fn fixed_extern_merging_keeps_program_function_ids_across_modules() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import a; import b; struct G<T>{} fn root(){}");
        sources.add_file("a.cyt", "extern \"C\" fn same(p:i32)->i32;");
        sources.add_file("b.cyt", "extern \"C\" fn same(p:i32)->i32;");
        let loaded = load_program("root.cyt", &sources).unwrap();
        let (inputs, diagnostics) = globals(&loaded.program);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let inputs = inputs.unwrap();
        assert_eq!(inputs.globals.signatures.len(), 3);
        assert_eq!(inputs.merged.canonical(FunctionId(2)), FunctionId(1));
        assert_eq!(
            inputs
                .globals
                .function_names
                .iter()
                .map(|(_, id)| *id)
                .collect::<Vec<_>>(),
            [FunctionId(0), FunctionId(1), FunctionId(2)]
        );
    }

    #[test]
    fn namespace_rejected_repr_declarations_do_not_add_fixed_name_conflicts() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import a; import b; struct G<T>{}");
        sources.add_file("a.cyt", "struct C{} #[repr(C)] struct C { value:i32 }");
        sources.add_file("b.cyt", "#[repr(C)] pub struct C { value:i32 }");
        let loaded = load_program("root.cyt", &sources).unwrap();
        let (inputs, diagnostics) = globals(&loaded.program);
        assert!(inputs.is_none());
        assert!(
            !diagnostics.iter().any(|d| d
                .message
                .contains("conflicts with an earlier `#[repr(C)]` struct")),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn duplicate_repr_fields_keep_only_the_first_field_name_check() {
        let program = parse("struct G<T>{} #[repr(C)] struct C { _x:i32, _x:i32 }");
        let (inputs, diagnostics) = globals(&program);
        assert!(inputs.is_none());
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.message.contains("field name `_x`"))
                .count(),
            1,
            "{diagnostics:?}"
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| d.message.contains("duplicate field"))
        );
    }

    #[test]
    fn fixed_repr_names_still_conflict_with_exports_across_modules() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import a; import b; struct G<T>{}");
        sources.add_file("a.cyt", "#[repr(C)] pub struct Clash { value:i32 }");
        sources.add_file("b.cyt", "#[export] fn Clash() {}");
        let loaded = load_program("root.cyt", &sources).unwrap();
        let (inputs, diagnostics) = globals(&loaded.program);
        assert!(inputs.is_none());
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "exported function `Clash` conflicts with a `#[repr(C)]` struct of the same name"
        );
    }

    #[test]
    fn private_and_abi_errors_continue_alongside_independent_type_failures() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import a;");
        sources.add_file(
            "a.cyt",
            concat!(
                "#[move] struct Owned{} struct Secret{} pub struct Ph<T>{} ",
                "pub fn expose(p:Ph<Secret>){} extern \"C\" fn bad(p:Ph<i32>); ",
                "fn later(p:[Owned;1]){}",
            ),
        );
        let loaded = load_program("root.cyt", &sources).unwrap();
        let (inputs, diagnostics) = globals(&loaded.program);
        assert!(inputs.is_none());
        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
        for expected in [
            "struct `Secret` is not public",
            "generic types cannot be used",
            "array element types cannot contain move types",
        ] {
            assert!(
                diagnostics.iter().any(|d| d.message.starts_with(expected)),
                "{diagnostics:?}"
            );
        }
    }
}
