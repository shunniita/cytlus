use super::*;

mod functions;
pub(super) use functions::type_declaration_bodies;
mod globals;
pub(crate) use functions::has_generic_calls;
pub(super) use functions::{
    GenericCall, GenericCallTarget, InstanceKey, TypeArgumentState, check_declaration_bodies,
    check_function_parameters, check_instances_with_context,
    suppress_aggregate_size_diagnostics_on_other_errors,
};
#[cfg(test)]
pub(super) use functions::{
    InstanceAnalysis, check_function_bodies, check_function_bodies_with_constants, check_instances,
    check_instances_with_constants,
};
#[cfg(test)]
pub(super) use globals::collect_function_declarations;
mod growth;
mod instances;
mod uses;
use functions::FunctionTypeScope;
pub(super) use globals::{
    GlobalInputs, check_globals, collect_function_declarations_with_constants, finish_globals,
};
use growth::ExpansionGrowth;
pub(super) use instances::{ConcreteOrigin, SourceTypeUses, TypeError, freeze, instantiate};
pub(super) use uses::requires_instantiation;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum NamedTypeDeclId {
    Struct(usize),
    Enum(usize),
}

impl NamedTypeDeclId {
    pub(in crate::semantic) fn kind(self) -> &'static str {
        match self {
            Self::Struct(_) => "struct",
            Self::Enum(_) => "enum",
        }
    }

    pub(super) fn source_id(self, program: &Program) -> crate::ast::SourceDeclarationId {
        let (module, name) = match self {
            Self::Struct(index) => (program.structs[index].module, &program.structs[index].name),
            Self::Enum(index) => (program.enums[index].module, &program.enums[index].name),
        };
        crate::ast::SourceDeclarationId {
            module,
            name_span: name.token.span,
        }
    }

    pub(super) fn type_parameters(self, program: &Program) -> &[Identifier] {
        match self {
            Self::Struct(index) => &program.structs[index].type_parameters,
            Self::Enum(index) => &program.enums[index].type_parameters,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum SymbolicType {
    Function {
        parameters: Vec<SymbolicType>,
        return_type: Box<SymbolicType>,
    },
    Slice {
        element: Box<SymbolicType>,
        access: ReferenceAccess,
        span: Span,
    },
    Tuple {
        elements: Vec<SymbolicType>,
        span: Span,
    },
    Parameter(usize),
    Primitive(ResolvedType),
    Apply {
        declaration: NamedTypeDeclId,
        arguments: Vec<SymbolicType>,
        span: Span,
    },
    Array {
        element: Box<SymbolicType>,
        length: u64,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::semantic) struct InferredTypeArguments(Vec<SymbolicType>);

impl InferredTypeArguments {
    pub(in crate::semantic) fn from_resolved(
        arguments: &[ResolvedType],
        globals: &ResolvedGlobals,
        callee: Span,
    ) -> Self {
        Self(
            arguments
                .iter()
                .map(|ty| symbolic_from_resolved(ty, globals, callee))
                .collect(),
        )
    }
}

fn symbolic_from_resolved(
    ty: &ResolvedType,
    globals: &ResolvedGlobals,
    span: Span,
) -> SymbolicType {
    let convert = |ty: &ResolvedType| symbolic_from_resolved(ty, globals, span);
    // 具体化の番号は Builder ごとに異なるので、宣言と型引数から引き直せる形にする。
    let apply = |origin: &ConcreteOrigin| SymbolicType::Apply {
        declaration: origin.declaration,
        arguments: origin.arguments.iter().map(convert).collect(),
        span,
    };
    match ty {
        ResolvedType::Struct(id) => apply(&globals.struct_origins[id.0]),
        ResolvedType::Enum(id) => apply(&globals.enum_origins[id.0]),
        ResolvedType::OpaqueParameter { index, .. } => SymbolicType::Parameter(*index),
        ResolvedType::Array { element, length } => SymbolicType::Array {
            element: Box::new(convert(element)),
            length: *length,
            span,
        },
        ResolvedType::Slice { element, access } => SymbolicType::Slice {
            element: Box::new(convert(element)),
            access: *access,
            span,
        },
        ResolvedType::Tuple(elements) => SymbolicType::Tuple {
            elements: elements.iter().map(convert).collect(),
            span,
        },
        ResolvedType::Function {
            parameters,
            return_type,
        } => SymbolicType::Function {
            parameters: parameters.iter().map(convert).collect(),
            return_type: Box::new(convert(return_type)),
        },
        ResolvedType::CCallback {
            parameters,
            return_type,
        } => SymbolicType::Function {
            parameters: parameters.iter().map(|p| convert(&p.ty)).collect(),
            return_type: Box::new(convert(return_type)),
        },
        _ => SymbolicType::Primitive(ty.clone()),
    }
}

impl SymbolicType {
    fn depends_on_parameter(&self) -> bool {
        match self {
            Self::Tuple { elements, .. } => elements.iter().any(Self::depends_on_parameter),
            Self::Function {
                parameters,
                return_type,
            } => {
                parameters.iter().any(Self::depends_on_parameter)
                    || return_type.depends_on_parameter()
            }
            Self::Parameter(_) => true,
            Self::Primitive(_) => false,
            Self::Apply { arguments, .. } => arguments.iter().any(Self::depends_on_parameter),
            Self::Array { element, .. } | Self::Slice { element, .. } => {
                element.depends_on_parameter()
            }
        }
    }

    fn is_well_formed(&self, declarations: &TypeDeclarations<'_>, arity: usize) -> bool {
        match self {
            Self::Slice { element, .. } => element.is_well_formed(declarations, arity),
            Self::Tuple { elements, span } => {
                elements.len() >= 2
                    && span.start <= span.end
                    && elements
                        .iter()
                        .all(|ty| ty.is_well_formed(declarations, arity))
            }
            Self::Function {
                parameters,
                return_type,
            } => parameters
                .iter()
                .chain(std::iter::once(&**return_type))
                .all(|ty| !ty.depends_on_parameter() && ty.is_well_formed(declarations, arity)),
            Self::Parameter(index) => *index < arity,
            Self::Primitive(ty) => matches!(
                ty,
                ResolvedType::OpaqueHandle(_)
                    | ResolvedType::Int { .. }
                    | ResolvedType::Float(_)
                    | ResolvedType::Bool
                    | ResolvedType::Char
                    | ResolvedType::Str
                    | ResolvedType::Unit
            ),
            Self::Apply {
                declaration,
                arguments,
                span,
            } => {
                arguments.len() == declarations.declaration(*declaration).parameters.len()
                    && span.start <= span.end
                    && arguments
                        .iter()
                        .all(|argument| argument.is_well_formed(declarations, arity))
            }
            Self::Array {
                element,
                length,
                span,
            } => {
                *length != 0
                    && span.start <= span.end
                    && element.is_well_formed(declarations, arity)
            }
        }
    }
}

struct NamedTypeUse<'a> {
    name: &'a str,
    module: Option<&'a str>,
    arguments: &'a [TypeSyntax],
    span: Span,
}

#[derive(Debug)]
pub(super) struct SymbolicUse {
    pub(super) ty: SymbolicType,
    pub(super) span: Span,
    pub(super) position: TypePosition,
}

#[derive(Debug)]
pub(super) struct TypeDeclaration<'a> {
    pub(super) id: NamedTypeDeclId,
    pub(super) name: &'a Identifier,
    pub(super) module: ModuleId,
    pub(super) parameters: &'a [Identifier],
    pub(super) public: bool,
    pub(super) types: Option<Vec<SymbolicType>>,
    syntax: Vec<(&'a TypeSyntax, TypePosition)>,
}

#[derive(Debug)]
pub(super) struct TypeDeclarations<'a> {
    opaque: type_names::OpaqueNames,
    type_impl_headers: traits::TypeImplHeaders,
    constants: std::sync::Arc<const_eval::ConstFacts>,
    pub(super) array_lengths: std::sync::Arc<const_eval::ArrayLengths>,
    pub(super) declarations: Vec<TypeDeclaration<'a>>,
    pub(super) closed_uses: Vec<SymbolicUse>,
    struct_count: usize,
    names: HashMap<(ModuleId, String), NamedTypeDeclId>,
    rejected: HashSet<(ModuleId, String)>,
    imports: &'a [crate::ast::Import],
    expansion: ExpansionGrowth,
}

#[cfg(test)]
pub(super) fn collect<'a>(
    program: &'a Program,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeDeclarations<'a> {
    collect_with_constants(
        program,
        &const_eval::ConstIndex::for_program(program),
        Default::default(),
        diagnostics,
    )
}

pub(super) fn collect_prepared<'a>(
    program: &'a Program,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeDeclarations<'a> {
    let mut declarations = collect_with_constants(
        program,
        &facts.index,
        facts.array_lengths.clone(),
        diagnostics,
    );
    declarations.constants = facts.clone();
    declarations
}

pub(super) fn collect_with_constants<'a>(
    program: &'a Program,
    constants: &const_eval::ConstIndex,
    array_lengths: std::sync::Arc<const_eval::ArrayLengths>,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeDeclarations<'a> {
    use super::type_names::{NameRules, NameStatus, TypeNames};

    let TypeNames {
        opaque,
        names,
        structs,
        enums,
    } = TypeNames::collect(program, constants, NameRules::Generic);
    diagnostics.extend(opaque.diagnostics.clone());
    let mut result = TypeDeclarations {
        opaque,
        type_impl_headers: constants.type_impl_headers.clone(),
        constants: Default::default(),
        array_lengths,
        declarations: program
            .structs
            .iter()
            .enumerate()
            .map(|(index, definition)| TypeDeclaration {
                id: NamedTypeDeclId::Struct(index),
                name: &definition.name,
                module: definition.module,
                parameters: &definition.type_parameters,
                public: definition.public.is_some(),
                types: None,
                syntax: definition
                    .fields
                    .iter()
                    .map(|field| (&field.field_type, TypePosition::StructField))
                    .collect(),
            })
            .chain(program.enums.iter().enumerate().map(|(index, definition)| {
                TypeDeclaration {
                    id: NamedTypeDeclId::Enum(index),
                    name: &definition.name,
                    module: definition.module,
                    parameters: &definition.type_parameters,
                    public: definition.public.is_some(),
                    types: None,
                    syntax: definition
                        .variants
                        .iter()
                        .flat_map(|variant| {
                            variant
                                .payload
                                .iter()
                                .map(|syntax| (syntax, TypePosition::EnumPayload))
                        })
                        .collect(),
                }
            }))
            .collect(),
        closed_uses: Vec::new(),
        struct_count: program.structs.len(),
        names,
        rejected: HashSet::new(),
        imports: &program.imports,
        expansion: ExpansionGrowth::default(),
    };
    let mut allowed = Vec::new();
    for (declaration, name) in result
        .declarations
        .iter()
        .zip(structs.into_iter().chain(enums))
    {
        diagnostics.extend(name.diagnostics);
        let valid = name.status == NameStatus::Accepted;
        if !valid {
            result
                .rejected
                .insert((declaration.module, declaration.name.value.clone()));
        }
        allowed.push(valid);
    }
    for (index, name_allowed) in allowed.into_iter().enumerate() {
        let declaration = &result.declarations[index];
        let before = diagnostics.len();
        check_parameters(declaration, diagnostics);
        match declaration.id {
            NamedTypeDeclId::Struct(source) => {
                let definition = &program.structs[source];
                let (fields, duplicates) = collect_unique_fields(definition, diagnostics);
                // 重複があると構造体全体の具体化が止まり、各名前の先頭の宣言も ABI 検査に届かない。
                if definition.repr_c.is_some() && !duplicates.is_empty() {
                    for (_, syntax) in &fields {
                        validate_unindexed_repr_c_unit(syntax, diagnostics);
                    }
                }
                if !declaration.parameters.is_empty()
                    && let Some(span) = definition.repr_c
                {
                    diagnostics.push(Diagnostic::new(
                        "generic structs cannot have `#[repr(C)]`",
                        span,
                    ));
                }
            }
            NamedTypeDeclId::Enum(source) => {
                let mut seen = HashSet::new();
                for variant in &program.enums[source].variants {
                    let unique = seen.insert(variant.name.value.as_str());
                    tagged_unions::validate_variant_name(&variant.name, unique, diagnostics);
                }
            }
        }
        let bound: Vec<_> = declaration
            .syntax
            .iter()
            .map(|(syntax, position)| {
                result.bind(
                    syntax,
                    declaration.module,
                    declaration.parameters,
                    *position,
                    declaration.public && declaration.module != ModuleId(0),
                    diagnostics,
                )
            })
            .collect();
        if name_allowed && before == diagnostics.len() {
            let types: Option<Vec<_>> = bound.into_iter().collect();
            if let Some(types) = &types {
                for ((syntax, position), ty) in declaration.syntax.iter().zip(types) {
                    collect_closed_uses(syntax, ty, *position, &mut result.closed_uses);
                }
            }
            result.declarations[index].types = types;
        }
    }
    result.expansion = ExpansionGrowth::build(&result);
    result
}

fn check_parameters(declaration: &TypeDeclaration<'_>, diagnostics: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for parameter in declaration.parameters {
        let unique = seen.insert(parameter.value.as_str());
        validate_type_declaration_name(
            parameter,
            "type parameter",
            &HashSet::new(),
            unique,
            diagnostics,
        );
        if !unique {
            report_duplicate(
                diagnostics,
                "type parameter",
                &parameter.value,
                parameter.token.span,
            );
        }
        if parameter.value == declaration.name.value {
            diagnostics.push(Diagnostic::new(
                format!(
                    "type parameter `{}` conflicts with its template name",
                    parameter.value
                ),
                parameter.token.span,
            ));
        }
    }
}

impl TypeDeclarations<'_> {
    pub(super) fn check_expansion_request(
        &self,
        declaration: NamedTypeDeclId,
        span: Span,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        if !self.expansion.rejects(declaration) {
            return true;
        }
        diagnostics.push(Diagnostic::new(
            format!(
                "unbounded generic type expansion for `{}`",
                self.declaration(declaration).name.value
            ),
            span,
        ));
        false
    }

    pub(super) fn declaration(&self, id: NamedTypeDeclId) -> &TypeDeclaration<'_> {
        &self.declarations[self.declaration_index(id)]
    }

    fn declaration_index(&self, id: NamedTypeDeclId) -> usize {
        match id {
            NamedTypeDeclId::Struct(index) => index,
            NamedTypeDeclId::Enum(index) => self.struct_count + index,
        }
    }

    pub(super) fn bind(
        &self,
        syntax: &TypeSyntax,
        module: ModuleId,
        parameters: &[Identifier],
        position: TypePosition,
        check_public: bool,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<SymbolicType> {
        if self.type_impl_headers.ignores(syntax.span()) {
            return None;
        }
        if !tuple_position_allowed(position, syntax, diagnostics) {
            return None;
        }
        match syntax {
            TypeSyntax::Function {
                parameters: syntax_params,
                return_type,
                span,
            } => {
                if !closures::position_allowed(position, *span, diagnostics) {
                    return None;
                }
                let mut invalid = false;
                let mut bind = |syntax: &TypeSyntax, position| {
                    let ty = self.bind(
                        syntax,
                        module,
                        parameters,
                        position,
                        check_public,
                        diagnostics,
                    );
                    if ty.as_ref().is_some_and(SymbolicType::depends_on_parameter) {
                        diagnostics.push(Diagnostic::new(
                            "function signature types cannot depend on type parameters",
                            syntax.span(),
                        ));
                        invalid = true;
                    }
                    ty
                };
                let bound: Option<Vec<_>> = syntax_params
                    .iter()
                    .map(|syntax| bind(syntax, TypePosition::ClosureParameter))
                    .collect();
                let result = bind(return_type, TypePosition::ClosureReturn);
                if invalid {
                    return None;
                }
                Some(SymbolicType::Function {
                    parameters: bound?,
                    return_type: Box::new(result?),
                })
            }
            TypeSyntax::Slice { element, span } => {
                let TypePosition::SliceTarget(access) = position else {
                    diagnostics.push(Diagnostic::new(
                        "slice types are only allowed as shared function parameter referents",
                        *span,
                    ));
                    return None;
                };
                let element = self.bind(
                    element,
                    module,
                    parameters,
                    TypePosition::SliceElement,
                    check_public,
                    diagnostics,
                )?;
                Some(SymbolicType::Slice {
                    element: Box::new(element),
                    access,
                    span: *span,
                })
            }
            TypeSyntax::Tuple { elements, span } => {
                let types: Option<Vec<_>> = elements
                    .iter()
                    .map(|element| {
                        self.bind(
                            element,
                            module,
                            parameters,
                            TypePosition::TupleElement,
                            check_public,
                            diagnostics,
                        )
                    })
                    .collect();
                let types = types?;
                if types.iter().any(SymbolicType::depends_on_parameter) {
                    diagnostics.push(Diagnostic::new(
                        "tuple types with generic parameters are not supported",
                        *span,
                    ));
                    return None;
                }
                Some(SymbolicType::Tuple {
                    elements: types,
                    span: *span,
                })
            }
            TypeSyntax::Reference { amp_span, .. } => {
                diagnostics.push(Diagnostic::new(
                    if matches!(
                        position,
                        TypePosition::ReferenceTarget | TypePosition::ExternReferenceTarget
                    ) {
                        "references to references are not allowed"
                    } else {
                        "reference types are only allowed as function parameter types"
                    },
                    *amp_span,
                ));
                None
            }
            TypeSyntax::Array {
                element,
                length,
                span,
            } => {
                let element = self.bind(
                    element,
                    module,
                    parameters,
                    position.array_element(),
                    check_public,
                    diagnostics,
                );
                let evaluated = self
                    .array_lengths
                    .get(&(length.span().start, length.span().end))
                    .copied()
                    .flatten();
                let length = const_eval::array_length(*length, evaluated, diagnostics)?;
                element.map(|element| SymbolicType::Array {
                    element: Box::new(element),
                    length,
                    span: *span,
                })
            }
            TypeSyntax::Named {
                name,
                module: qualifier,
                arguments,
                span,
            } => self.bind_named(
                NamedTypeUse {
                    name,
                    module: qualifier.as_deref(),
                    arguments,
                    span: *span,
                },
                module,
                parameters,
                position,
                check_public,
                diagnostics,
            ),
        }
    }

    fn bind_named(
        &self,
        NamedTypeUse {
            name,
            module: qualifier,
            arguments,
            span,
        }: NamedTypeUse<'_>,
        module: ModuleId,
        parameters: &[Identifier],
        position: TypePosition,
        check_public: bool,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<SymbolicType> {
        let bound: Vec<_> = arguments
            .iter()
            .map(|argument| {
                self.bind(
                    argument,
                    module,
                    parameters,
                    TypePosition::TypeArgument,
                    check_public,
                    diagnostics,
                )
            })
            .collect();
        if let Some(index) = type_names::parameter_index(parameters, qualifier, name) {
            if !arguments.is_empty() {
                diagnostics.push(Diagnostic::new(
                    format!("type parameter `{name}` does not accept type arguments"),
                    span,
                ));
                return None;
            }
            return Some(SymbolicType::Parameter(index));
        }
        if qualifier.is_none() {
            if let Some(ty) = primitive_type(name) {
                if ty == ResolvedType::StrView && !position.allows_strview() {
                    diagnostics.push(Diagnostic::new(
                        "`strview` is only allowed as a function parameter type",
                        span,
                    ));
                    return None;
                }
                if let ResolvedType::CInt(kind) = ty
                    && !position.allows_c_int(kind)
                {
                    diagnostics.push(c_int_position_diagnostic(name, span));
                    return None;
                }
                return check_arity(name, 0, arguments.len(), span, diagnostics)
                    .then_some(SymbolicType::Primitive(ty));
            }
            if name == "Unit" && position.allows_unit() {
                return check_arity(name, 0, arguments.len(), span, diagnostics)
                    .then_some(SymbolicType::Primitive(ResolvedType::Unit));
            }
            if name == "Unit" || name == "void" {
                let message = if name == "Unit" {
                    "`Unit` is not allowed in this type position"
                } else {
                    "`void` is not a Cytlus type name"
                };
                diagnostics.push(Diagnostic::new(message, span));
                return None;
            }
        }
        let target = if let Some(qualifier) = qualifier {
            let Some(target) = crate::ast::Import::resolve(self.imports, module, qualifier) else {
                diagnostics.push(Diagnostic::new(
                    format!("unknown module `{qualifier}`"),
                    Span::new(span.start, span.start + qualifier.len()),
                ));
                return None;
            };
            target
        } else {
            module
        };
        if let Some(ty) = self.opaque.resolve(target, name) {
            if ty.contains_unknown() {
                return None;
            }
            return check_arity(name, 0, arguments.len(), span, diagnostics)
                .then_some(SymbolicType::Primitive(ty));
        }
        let key = (target, name.to_owned());
        let Some(id) = self.names.get(&key).copied() else {
            if !self.rejected.contains(&key) {
                diagnostics.push(Diagnostic::new(
                    format!("undefined type name `{name}`"),
                    span,
                ));
            }
            return None;
        };
        let declaration = self.declaration(id);
        if let Some(qualifier) = qualifier
            && !declaration.public
        {
            diagnostics.push(Diagnostic::new(
                format!(
                    "{} `{name}` is not public in module `{}`",
                    id.kind(),
                    qualifier
                ),
                span,
            ));
            return None;
        }
        if check_public && declaration.module == module && !declaration.public {
            diagnostics.push(Diagnostic::new(
                format!(
                    "{} `{name}` is not public and cannot be used in a public declaration",
                    id.kind()
                ),
                span,
            ));
        }
        if !check_arity(
            name,
            declaration.parameters.len(),
            arguments.len(),
            span,
            diagnostics,
        ) {
            return None;
        }
        let arguments = bound.into_iter().collect::<Option<Vec<_>>>()?;
        Some(SymbolicType::Apply {
            declaration: id,
            arguments,
            span,
        })
    }

    /// 型引数付きの列挙型を、型引数なしで書いた名前が指す宣言です。
    ///
    /// 解決できない名前と公開されていない名前は含めず、`bind` の診断に任せます。
    fn omitted_enum(&self, syntax: &TypeSyntax, module: ModuleId) -> Option<NamedTypeDeclId> {
        let TypeSyntax::Named {
            name,
            module: qualifier,
            arguments,
            ..
        } = syntax
        else {
            return None;
        };
        let target = match qualifier {
            Some(qualifier) => crate::ast::Import::resolve(self.imports, module, qualifier)?,
            None => module,
        };
        let id = *self.names.get(&(target, name.clone()))?;
        let declaration = self.declaration(id);
        (arguments.is_empty()
            && matches!(id, NamedTypeDeclId::Enum(_))
            && !declaration.parameters.is_empty()
            && (qualifier.is_none() || declaration.public))
            .then_some(id)
    }

    pub(super) fn check_invariants(&self) {
        for declaration in &self.declarations {
            if let Some(types) = &declaration.types {
                debug_assert_eq!(types.len(), declaration.syntax.len());
                debug_assert!(
                    types
                        .iter()
                        .all(|ty| ty.is_well_formed(self, declaration.parameters.len()))
                );
            }
        }
        for seed in &self.closed_uses {
            debug_assert!(!seed.ty.depends_on_parameter() && seed.ty.is_well_formed(self, 0));
            debug_assert!(seed.span.start <= seed.span.end);
            debug_assert!(seed.position.is_closed_use_root());
        }
    }
}

fn check_inferred_type_argument(
    ty: &SymbolicType,
    position: TypePosition,
    callee: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    match ty {
        SymbolicType::Primitive(ResolvedType::CInt(kind)) if !position.allows_c_int(*kind) => {
            diagnostics.push(c_int_position_diagnostic(kind.cytlus_name(), callee));
            false
        }
        SymbolicType::Function { .. } => closures::position_allowed(position, callee, diagnostics),
        // tuple_position_allowed は配列をたどっても元の型引数の位置で判定する。
        SymbolicType::Tuple { .. } => {
            diagnostics.push(Diagnostic::new(
                "tuple types are only supported in ordinary value declarations",
                callee,
            ));
            false
        }
        SymbolicType::Slice { .. } => {
            diagnostics.push(Diagnostic::new(
                "slice types are only allowed as shared function parameter referents",
                callee,
            ));
            false
        }
        SymbolicType::Array { element, .. } => {
            check_inferred_type_argument(element, position.array_element(), callee, diagnostics)
        }
        SymbolicType::Apply { arguments, .. } => {
            let mut valid = true;
            for argument in arguments {
                valid &= check_inferred_type_argument(
                    argument,
                    TypePosition::TypeArgument,
                    callee,
                    diagnostics,
                );
            }
            valid
        }
        SymbolicType::Parameter(_) | SymbolicType::Primitive(_) => true,
    }
}

fn check_arity(
    name: &str,
    expected: usize,
    actual: usize,
    span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    if expected == actual {
        return true;
    }
    diagnostics.push(Diagnostic::new(
        format!(
            "expected {expected} type argument{} for `{name}`, found {actual}",
            if expected == 1 { "" } else { "s" }
        ),
        span,
    ));
    false
}

fn collect_closed_uses(
    syntax: &TypeSyntax,
    ty: &SymbolicType,
    position: TypePosition,
    output: &mut Vec<SymbolicUse>,
) {
    if !ty.depends_on_parameter() {
        output.push(SymbolicUse {
            ty: ty.clone(),
            span: syntax.span(),
            position,
        });
        return;
    }
    match (syntax, ty) {
        (TypeSyntax::Named { arguments: raw, .. }, SymbolicType::Apply { arguments, .. }) => {
            for (syntax, ty) in raw.iter().zip(arguments) {
                collect_closed_uses(syntax, ty, TypePosition::TypeArgument, output);
            }
        }
        (TypeSyntax::Tuple { elements: raw, .. }, SymbolicType::Tuple { elements, .. }) => {
            for (syntax, ty) in raw.iter().zip(elements) {
                collect_closed_uses(syntax, ty, TypePosition::TupleElement, output);
            }
        }
        (TypeSyntax::Array { element: raw, .. }, SymbolicType::Array { element, .. }) => {
            collect_closed_uses(raw, element, TypePosition::ArrayElement, output)
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::modules::{InMemoryModuleSource, load_program};
    use crate::parser::Parser;

    fn parse(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    #[test]
    fn inferred_arguments_preserve_origins_and_replace_nested_spans() {
        let program = parse(concat!(
            "struct Box<T> { value: T } enum Maybe<T> { None, Some(T) } ",
            "fn f<T, U>(x: Maybe<Box<[U; 2]>>) {}",
        ));
        let (_, inputs, diagnostics, _) =
            type_declaration_bodies(&program, None, &Default::default(), Default::default());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let globals = &inputs.globals;
        let ty = &globals.signatures[0].params[0].ty;
        let span = Span::new(100, 102);
        let inferred =
            InferredTypeArguments::from_resolved(std::slice::from_ref(ty), globals, span);
        assert_eq!(
            inferred.0,
            [SymbolicType::Apply {
                declaration: NamedTypeDeclId::Enum(0),
                arguments: vec![SymbolicType::Apply {
                    declaration: NamedTypeDeclId::Struct(0),
                    arguments: vec![SymbolicType::Array {
                        element: Box::new(SymbolicType::Parameter(1)),
                        length: 2,
                        span,
                    }],
                    span,
                }],
                span,
            }]
        );
    }

    #[test]
    fn parameters_shadow_types_and_bind_nested_fields_and_payloads() {
        let program = parse(concat!(
            "struct T {} struct Wrap<U> {} ",
            "struct Pair<T, U> { first: T, nested: Wrap<[U; 2]>, fixed: Wrap<i32> } ",
            "enum Maybe<T> { None, Some(T, [i32; 1]) }",
        ));
        let mut diagnostics = Vec::new();
        let declarations = collect(&program, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        declarations.check_invariants();
        let pair = declarations.declaration(NamedTypeDeclId::Struct(2));
        let types = pair.types.as_ref().unwrap();
        assert_eq!(types[0], SymbolicType::Parameter(0));
        let SymbolicType::Apply {
            declaration,
            arguments,
            ..
        } = &types[1]
        else {
            panic!("expected Wrap");
        };
        assert_eq!(*declaration, NamedTypeDeclId::Struct(1));
        assert!(
            matches!(&arguments[0], SymbolicType::Array { element, length: 2, .. } if **element == SymbolicType::Parameter(1))
        );
        let payloads = declarations
            .declaration(NamedTypeDeclId::Enum(0))
            .types
            .as_ref()
            .unwrap();
        assert_eq!(payloads.len(), 2);
        assert_eq!(payloads[0], SymbolicType::Parameter(0));
        assert!(matches!(
            &payloads[1],
            SymbolicType::Array { length: 1, .. }
        ));
    }

    #[test]
    fn fixed_names_and_argument_names_use_their_own_modules() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import models; struct Value {} fn take(p: models.Pair<Value>) {}",
        );
        sources.add_file(
            "models.cyt",
            "pub struct Value {} pub struct Pair<T> { fixed: Value, supplied: T }",
        );
        let loaded = load_program("root.cyt", &sources).unwrap();
        let mut diagnostics = Vec::new();
        let declarations = collect(&loaded.program, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let find = |name: &str, root: bool| {
            declarations
                .declarations
                .iter()
                .find(|d| d.name.value == name && (d.module == ModuleId(0)) == root)
                .unwrap()
        };
        let root_value = find("Value", true).id;
        let model_value = find("Value", false).id;
        assert_ne!(root_value, model_value);
        let pair = find("Pair", false);
        assert!(
            matches!(&pair.types.as_ref().unwrap()[0], SymbolicType::Apply { declaration, .. } if *declaration == model_value)
        );
        assert_eq!(pair.types.as_ref().unwrap()[1], SymbolicType::Parameter(0));
        let parameter = &loaded.program.functions[0].params[0].param_type;
        let usage = declarations
            .bind(
                parameter,
                ModuleId(0),
                &[],
                TypePosition::Parameter,
                false,
                &mut diagnostics,
            )
            .unwrap();
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let SymbolicType::Apply {
            declaration,
            arguments,
            ..
        } = usage
        else {
            panic!("expected Pair usage");
        };
        assert_eq!(declaration, pair.id);
        assert!(
            matches!(&arguments[0], SymbolicType::Apply { declaration, arguments, .. } if *declaration == root_value && arguments.is_empty())
        );
    }

    #[test]
    fn closed_seeds_keep_whole_arrays_spans_and_argument_positions() {
        let source = concat!(
            "#[move] struct Owned {} struct Container<A, B> { first: A, second: B } ",
            "struct G<T> { xs: [Owned; 1], nested: Container<T, [Owned; 2]> }",
        );
        let program = parse(source);
        let mut diagnostics = Vec::new();
        let declarations = collect(&program, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        declarations.check_invariants();
        assert_eq!(declarations.closed_uses.len(), 2);
        for (seed, text, position, length) in [
            (
                &declarations.closed_uses[0],
                "[Owned; 1]",
                TypePosition::StructField,
                1,
            ),
            (
                &declarations.closed_uses[1],
                "[Owned; 2]",
                TypePosition::TypeArgument,
                2,
            ),
        ] {
            assert_eq!(&source[seed.span.start..seed.span.end], text);
            assert_eq!(seed.position, position);
            assert!(
                matches!(&seed.ty, SymbolicType::Array { length: n, element, .. } if *n == length && matches!(&**element, SymbolicType::Apply { declaration: NamedTypeDeclId::Struct(0), .. }))
            );
        }
    }
}
