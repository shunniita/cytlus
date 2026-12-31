use super::*;
use crate::types::{ResolvedPayload, ResolvedVariant, VariantId};

mod provenance;
pub(in crate::semantic) use provenance::TypeError;
pub(super) use provenance::{TypeOwner, TypeProvenance};
mod validation;
pub(super) use validation::freeze_for_function_check;
pub(in crate::semantic) use validation::{FrozenTypes, freeze};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(in crate::semantic) struct ConcreteOrigin {
    pub(in crate::semantic) declaration: NamedTypeDeclId,
    pub(in crate::semantic) arguments: Vec<ResolvedType>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InstanceState {
    Expanding,
    Ready,
    Failed,
}

#[derive(Debug, Clone)]
struct InstanceEntry {
    origin: ConcreteOrigin,
    id: NamedTypeId,
    state: InstanceState,
}

#[derive(Debug, Clone)]
pub(super) struct ClosedTypeUse {
    pub(super) ty: ResolvedType,
    pub(super) span: Span,
    pub(super) position: TypePosition,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(in crate::semantic) struct SourceTypeUses {
    pub(in crate::semantic) bundled_io: Option<ModuleId>,
    pub(in crate::semantic) bundled_alloc: Option<ModuleId>,
    pub(in crate::semantic) bundled_string: Option<ModuleId>,
    pub(in crate::semantic) bundled_array: Option<ModuleId>,
    pub(in crate::semantic) formats: Option<crate::io_format::SharedFormats>,
    pub(in crate::semantic) entries: Vec<(Span, ResolvedType)>,
    /// 型引数を省略した構築子が指す宣言。型は期待型から決まるので `entries` には入らない。
    pub(in crate::semantic) omitted_enums: HashMap<Span, NamedTypeDeclId>,
    /// 型宣言に書かれた、型仮引数によらない型。汎用宣言は具体化されなくても含む。
    pub(in crate::semantic) declared: Vec<(Span, ResolvedType)>,
    /// `Copy` がないまま `array` の要素になり、診断済みの型仮引数。
    pub(in crate::semantic) reported_elements: HashSet<ResolvedType>,
    complete: bool,
    pub(in crate::semantic) parameters: Vec<Vec<Identifier>>,
    pub(in crate::semantic) body_ranges: Vec<(Span, FunctionId)>,
    pub(in crate::semantic) invalid_match_scrutinees: HashSet<Span>,
    pub(in crate::semantic) invalid_match_patterns: HashSet<Span>,
    pub(in crate::semantic) invalid_match_guards: HashSet<Span>,
    pub(in crate::semantic) calls: HashMap<Span, GenericCall>,
    pub(in crate::semantic) active: Option<FunctionId>,
    pub(in crate::semantic) instance_types:
        std::collections::BTreeMap<FunctionId, Vec<(Span, ResolvedType)>>,
    pub(super) instance_calls: std::collections::BTreeMap<FunctionId, HashMap<Span, GenericCall>>,
    pub(in crate::semantic) probing_calls: bool,
    pub(in crate::semantic) concrete_check: bool,
    pub(in crate::semantic) argument_sizes: Option<super::functions::FunctionSizeLimits>,
    /// `array.fixed` の領域の大きさの検査に使う。`argument_sizes` は具体化では空でなければならず、
    /// 値があると汎用呼び出しの検査経路が変わるので、共有しない。
    pub(in crate::semantic) fixed_element_sizes: Option<super::functions::FunctionSizeLimits>,
}

impl SourceTypeUses {
    pub(in crate::semantic) fn invalid_match_pattern_at(&self, span: Span) -> bool {
        self.active.is_some() && self.invalid_match_patterns.contains(&span)
    }

    pub(in crate::semantic) fn invalid_match_guard_at(&self, span: Span) -> bool {
        self.active.is_some() && self.invalid_match_guards.contains(&span)
    }

    pub(super) fn set_function_scopes(&mut self, program: &Program, raw: &RawFunctions) {
        self.parameters = raw
            .raw_signatures
            .iter()
            .map(|signature| signature.type_parameters.clone())
            .collect();
        self.body_ranges = program
            .functions
            .iter()
            .enumerate()
            .map(|(index, definition)| {
                (
                    Span::new(definition.body.token.span.start, definition.body.close.end),
                    FunctionId(index),
                )
            })
            .collect();
    }

    pub(in crate::semantic) fn checked_type_at(&self, span: Span) -> Option<&ResolvedType> {
        let ty = self.type_at(span);
        assert!(
            !self.complete || ty.is_some(),
            "static type use was not collected at {span:?}"
        );
        ty
    }

    pub(in crate::semantic) fn type_at(&self, span: Span) -> Option<&ResolvedType> {
        let entries = match self.active {
            Some(id) => self.instance_types.get(&id)?,
            None => &self.entries,
        };
        entries
            .iter()
            .find(|(site, _)| *site == span)
            .map(|(_, ty)| ty)
    }

    pub(super) fn record(&mut self, span: Span, ty: ResolvedType) {
        if let Some(previous) = self.type_at(span) {
            assert_eq!(
                *previous, ty,
                "a source type use cannot change its concrete type"
            );
        } else {
            match self.active {
                Some(id) => self.instance_types.entry(id).or_default().push((span, ty)),
                None => self.entries.push((span, ty)),
            }
        }
    }

    pub(in crate::semantic) fn call_at(&self, span: Span) -> Option<&GenericCall> {
        self.active_calls()?.get(&span)
    }

    pub(super) fn active_calls(&self) -> Option<&HashMap<Span, GenericCall>> {
        match self.active {
            Some(id) => self.instance_calls.get(&id),
            None => Some(&self.calls),
        }
    }

    pub(super) fn active_calls_mut(&mut self) -> &mut HashMap<Span, GenericCall> {
        match self.active {
            Some(id) => self.instance_calls.entry(id).or_default(),
            None => &mut self.calls,
        }
    }

    pub(super) fn all_calls_mut(&mut self) -> Vec<&mut GenericCall> {
        let mut calls: Vec<_> = self.calls.values_mut().collect();
        for sites in self.instance_calls.values_mut() {
            calls.extend(sites.values_mut());
        }
        calls.sort_by_key(|call| (call.explicit_span.start, call.explicit_span.end));
        calls
    }

    pub(super) fn types_mut(&mut self) -> impl Iterator<Item = &mut (Span, ResolvedType)> {
        self.entries
            .iter_mut()
            .chain(&mut self.declared)
            .chain(self.instance_types.values_mut().flatten())
    }
}

#[derive(Debug, Default, Clone)]
pub(in crate::semantic) struct Instances {
    pub(in crate::semantic) standard_module: Option<ModuleId>,
    pub(super) structs: Vec<StructSchema>,
    pub(super) enums: Vec<EnumSchema>,
    pub(super) struct_origins: Vec<ConcreteOrigin>,
    pub(super) enum_origins: Vec<ConcreteOrigin>,
    pub(super) singletons: Vec<Option<NamedTypeId>>,
    pub(in crate::semantic) source_uses: SourceTypeUses,
    pub(super) closed_uses: Vec<ClosedTypeUse>,
    aggregate_uses: Vec<(Span, ResolvedType)>,
    pub(super) provenance: TypeProvenance,
    entries: Vec<InstanceEntry>,
    by_key: HashMap<ConcreteOrigin, usize>,
}

impl Instances {
    pub(in crate::semantic) fn check_invariants(&self) {
        debug_assert_eq!(self.structs.len(), self.struct_origins.len());
        debug_assert_eq!(self.enums.len(), self.enum_origins.len());
        debug_assert_eq!(self.entries.len(), self.by_key.len());
        for (index, entry) in self.entries.iter().enumerate() {
            let stored = match entry.id {
                NamedTypeId::Struct(id) => &self.struct_origins[id.0],
                NamedTypeId::Enum(id) => &self.enum_origins[id.0],
            };
            debug_assert_eq!(&entry.origin, stored);
            debug_assert_eq!(self.by_key.get(&entry.origin), Some(&index));
            debug_assert_ne!(entry.state, InstanceState::Expanding);
        }
        for id in self.singletons.iter().flatten() {
            let origin = match id {
                NamedTypeId::Struct(id) => &self.struct_origins[id.0],
                NamedTypeId::Enum(id) => &self.enum_origins[id.0],
            };
            debug_assert!(origin.arguments.is_empty());
        }
        for usage in &self.closed_uses {
            debug_assert!(usage.span.start <= usage.span.end);
            debug_assert!(usage.position.is_closed_use_root());
        }
    }

    fn settle_failures(&mut self) {
        let mut failed: HashSet<_> = self
            .entries
            .iter()
            .filter(|entry| entry.state == InstanceState::Failed)
            .map(|entry| entry.id)
            .collect();
        loop {
            let mut changed = false;
            for entry in &mut self.entries {
                if entry.state != InstanceState::Ready {
                    continue;
                }
                let arguments_failed = entry
                    .origin
                    .arguments
                    .iter()
                    .any(|ty| depends_on_failed(ty, &failed));
                let storage_failed = match entry.id {
                    NamedTypeId::Struct(id) => self.structs[id.0]
                        .fields
                        .iter()
                        .any(|field| depends_on_failed(&field.ty, &failed)),
                    NamedTypeId::Enum(id) => self.enums[id.0]
                        .variants
                        .iter()
                        .flat_map(|variant| &variant.payload)
                        .any(|payload| depends_on_failed(&payload.ty, &failed)),
                };
                if arguments_failed || storage_failed {
                    entry.state = InstanceState::Failed;
                    failed.insert(entry.id);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for (_, ty) in &mut self.source_uses.entries {
            if depends_on_failed(ty, &failed) {
                *ty = ResolvedType::Unknown;
            }
        }
        for usage in &mut self.closed_uses {
            if depends_on_failed(&usage.ty, &failed) {
                usage.ty = ResolvedType::Unknown;
            }
        }
    }
}

fn depends_on_failed(ty: &ResolvedType, failed: &HashSet<NamedTypeId>) -> bool {
    match ty {
        ResolvedType::Struct(id) => failed.contains(&NamedTypeId::Struct(*id)),
        ResolvedType::Enum(id) => failed.contains(&NamedTypeId::Enum(*id)),
        ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
            depends_on_failed(element, failed)
        }
        ResolvedType::Tuple(elements) => elements
            .iter()
            .any(|element| depends_on_failed(element, failed)),
        ResolvedType::Unknown => true,
        _ => false,
    }
}

#[derive(Clone)]
pub(super) struct SubstitutedSignature {
    pub(super) signature: FunctionSignature,
    pub(super) invalid_position: bool,
    pub(super) aggregates: Vec<(Span, ResolvedType)>,
}

pub(super) struct SignatureUse {
    pub(super) site: Span,
    pub(super) invalid_position: bool,
    pub(super) aggregates: Vec<(Span, ResolvedType)>,
}

#[derive(Clone)]
pub(super) struct Builder<'d, 'p> {
    program: &'p Program,
    declarations: &'d TypeDeclarations<'p>,
    pub(super) bound_globals: Option<ResolvedGlobals>,
    pub(super) output: Instances,
    pub(super) function_signatures: HashMap<super::functions::InstanceKey, SubstitutedSignature>,
    #[cfg(test)]
    pub(super) signature_builds: usize,
    #[cfg(test)]
    pub(super) signature_reuses: usize,
}

pub(in crate::semantic) fn instantiate<'p>(
    program: &'p Program,
    declarations: &TypeDeclarations<'p>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Instances {
    let mut builder = Builder::new(program, declarations, diagnostics);
    super::uses::collect(program, &mut builder, diagnostics);
    builder.finish()
}

impl<'d, 'p> Builder<'d, 'p> {
    pub(super) fn ignores_type(&self, span: Span) -> bool {
        self.declarations.type_impl_headers.ignores(span)
    }

    pub(super) fn new(
        program: &'p Program,
        declarations: &'d TypeDeclarations<'p>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Self {
        let mut builder = Builder {
            program,
            declarations,
            bound_globals: None,
            function_signatures: HashMap::new(),
            #[cfg(test)]
            signature_builds: 0,
            #[cfg(test)]
            signature_reuses: 0,
            output: Instances {
                singletons: vec![None; declarations.declarations.len()],
                ..Instances::default()
            },
        };
        for declaration in &declarations.declarations {
            if declaration.parameters.is_empty() {
                let origin = ConcreteOrigin {
                    declaration: declaration.id,
                    arguments: Vec::new(),
                };
                let id = builder.reserve_schema(&origin);
                builder.output.singletons[declarations.declaration_index(declaration.id)] =
                    Some(id);
            }
        }
        for declaration in &declarations.declarations {
            if declaration.parameters.is_empty() {
                builder.request(
                    declaration.id,
                    Vec::new(),
                    declaration.name.token.span,
                    diagnostics,
                );
            }
        }
        for usage in &declarations.closed_uses {
            let ty = builder.resolve_symbolic(&usage.ty, &[], diagnostics);
            let declared = &mut builder.output.source_uses.declared;
            declared.push((usage.span, ty.clone()));
            builder.output.closed_uses.push(ClosedTypeUse {
                ty,
                span: usage.span,
                position: usage.position,
            });
        }
        builder
    }

    pub(super) fn finish(mut self) -> Instances {
        self.output.settle_failures();
        self.output.check_invariants();
        self.output
    }

    pub(super) fn named_type_parts(
        &self,
        id: NamedTypeId,
    ) -> Option<(&str, ModuleId, &[ResolvedType])> {
        let origin = match id {
            NamedTypeId::Struct(id) => self.output.struct_origins.get(id.0),
            NamedTypeId::Enum(id) => self.output.enum_origins.get(id.0),
        }?;
        let declaration = self.declarations.declaration(origin.declaration);
        Some((
            &declaration.name.value,
            declaration.module,
            &origin.arguments,
        ))
    }

    fn reserve_schema(&mut self, origin: &ConcreteOrigin) -> NamedTypeId {
        let declaration = self.declarations.declaration(origin.declaration);
        match origin.declaration {
            NamedTypeDeclId::Struct(_) => {
                let id = StructId(self.output.structs.len());
                self.output.structs.push(StructSchema {
                    name: declaration.name.value.clone(),
                    name_span: declaration.name.token.span,
                    fields: Vec::new(),
                });
                self.output.struct_origins.push(origin.clone());
                NamedTypeId::Struct(id)
            }
            NamedTypeDeclId::Enum(_) => {
                let id = EnumId(self.output.enums.len());
                self.output.enums.push(EnumSchema {
                    name: declaration.name.value.clone(),
                    name_span: declaration.name.token.span,
                    variants: Vec::new(),
                });
                self.output.enum_origins.push(origin.clone());
                NamedTypeId::Enum(id)
            }
        }
    }

    fn request(
        &mut self,
        declaration: NamedTypeDeclId,
        arguments: Vec<ResolvedType>,
        span: Span,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> ResolvedType {
        let origin = ConcreteOrigin {
            declaration,
            arguments,
        };
        if let Some(index) = self.output.by_key.get(&origin) {
            let entry = &self.output.entries[*index];
            self.output.provenance.record_request(entry.id);
            return if entry.state == InstanceState::Failed {
                ResolvedType::Unknown
            } else {
                entry.id.resolved()
            };
        }
        let environment = self.declarations;
        let definition = environment.declaration(declaration);
        debug_assert_eq!(definition.parameters.len(), origin.arguments.len());
        debug_assert!(!origin.arguments.contains(&ResolvedType::Unknown));
        let id = self.output.singletons[environment.declaration_index(declaration)]
            .unwrap_or_else(|| self.reserve_schema(&origin));
        self.output.provenance.record_request(id);
        let scope = self
            .output
            .provenance
            .active
            .as_ref()
            .map(|_| TypeOwner::Named(id));
        let previous = std::mem::replace(&mut self.output.provenance.active, scope);
        let start = diagnostics.len();
        let index = self.output.entries.len();
        self.output.by_key.insert(origin.clone(), index);
        self.output.entries.push(InstanceEntry {
            origin: origin.clone(),
            id,
            state: InstanceState::Expanding,
        });
        let valid = environment.check_expansion_request(declaration, span, diagnostics);
        let complete = if valid && let Some(types) = &definition.types {
            let concrete: Vec<_> = types
                .iter()
                .map(|ty| self.resolve_symbolic(ty, &origin.arguments, diagnostics))
                .collect();
            let complete = !concrete.contains(&ResolvedType::Unknown);
            self.fill_schema(declaration, id, concrete);
            complete
        } else {
            false
        };
        self.output.provenance.capture(diagnostics, start);
        self.output.provenance.active = previous;
        self.output.entries[index].state = if complete {
            InstanceState::Ready
        } else {
            InstanceState::Failed
        };
        if complete {
            id.resolved()
        } else {
            ResolvedType::Unknown
        }
    }

    fn fill_schema(
        &mut self,
        declaration: NamedTypeDeclId,
        id: NamedTypeId,
        concrete: Vec<ResolvedType>,
    ) {
        match (declaration, id) {
            (NamedTypeDeclId::Struct(source), NamedTypeId::Struct(id)) => {
                let fields = &self.program.structs[source].fields;
                assert_eq!(fields.len(), concrete.len());
                self.output.structs[id.0].fields = fields
                    .iter()
                    .zip(concrete)
                    .map(|(field, ty)| ResolvedStructField {
                        name: field.name.value.clone(),
                        name_span: field.name.token.span,
                        ty,
                    })
                    .collect();
            }
            (NamedTypeDeclId::Enum(source), NamedTypeId::Enum(id)) => {
                let mut types = concrete.into_iter();
                self.output.enums[id.0].variants = self.program.enums[source]
                    .variants
                    .iter()
                    .enumerate()
                    .map(|(index, variant)| ResolvedVariant {
                        id: VariantId(index),
                        name: variant.name.value.clone(),
                        name_span: variant.name.token.span,
                        payload: variant
                            .payload
                            .iter()
                            .map(|syntax| ResolvedPayload {
                                ty: types
                                    .next()
                                    .expect("every symbolic payload must have a concrete result"),
                                span: syntax.span(),
                            })
                            .collect(),
                    })
                    .collect();
                assert!(types.next().is_none());
            }
            _ => unreachable!("a concrete type must keep its declaration kind"),
        }
    }

    pub(super) fn resolve_symbolic(
        &mut self,
        ty: &SymbolicType,
        arguments: &[ResolvedType],
        diagnostics: &mut Vec<Diagnostic>,
    ) -> ResolvedType {
        self.resolve_symbolic_use(ty, arguments, None, diagnostics)
    }

    fn resolve_symbolic_use(
        &mut self,
        ty: &SymbolicType,
        arguments: &[ResolvedType],
        mut signature: Option<&mut SignatureUse>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> ResolvedType {
        match ty {
            SymbolicType::Function {
                parameters,
                return_type,
            } => {
                let parameters: Vec<_> = parameters
                    .iter()
                    .map(|ty| {
                        self.resolve_symbolic_use(
                            ty,
                            arguments,
                            signature.as_deref_mut(),
                            diagnostics,
                        )
                    })
                    .collect();
                let return_type =
                    self.resolve_symbolic_use(return_type, arguments, signature, diagnostics);
                if parameters.iter().any(ResolvedType::contains_unknown)
                    || return_type.contains_unknown()
                {
                    return ResolvedType::Unknown;
                }
                ResolvedType::Function {
                    parameters,
                    return_type: Box::new(return_type),
                }
            }
            SymbolicType::Slice {
                element,
                access,
                span,
            } => {
                let element = self.resolve_symbolic_use(
                    element,
                    arguments,
                    signature.as_deref_mut(),
                    diagnostics,
                );
                if element.contains_unknown() {
                    return ResolvedType::Unknown;
                }
                let ty = ResolvedType::Slice {
                    element: Box::new(element),
                    access: *access,
                };
                if let Some(signature) = signature {
                    signature.aggregates.push((*span, ty.clone()));
                } else {
                    self.record_aggregate_use(*span, ty.clone());
                }
                ty
            }
            SymbolicType::Tuple { elements, span } => {
                let elements: Vec<_> = elements
                    .iter()
                    .map(|element| {
                        self.resolve_symbolic_use(
                            element,
                            arguments,
                            signature.as_deref_mut(),
                            diagnostics,
                        )
                    })
                    .collect();
                if elements.iter().any(ResolvedType::contains_unknown) {
                    return ResolvedType::Unknown;
                }
                let ty = ResolvedType::Tuple(elements);
                if let Some(signature) = signature {
                    signature.aggregates.push((*span, ty.clone()));
                } else {
                    self.record_aggregate_use(*span, ty.clone());
                }
                ty
            }
            SymbolicType::Parameter(index) => arguments[*index].clone(),
            SymbolicType::Primitive(ty) => ty.clone(),
            SymbolicType::Array {
                element,
                length,
                span,
            } => {
                let element = self.resolve_symbolic_use(
                    element,
                    arguments,
                    signature.as_deref_mut(),
                    diagnostics,
                );
                if element == ResolvedType::Unknown {
                    ResolvedType::Unknown
                } else {
                    let ty = ResolvedType::Array {
                        element: Box::new(element),
                        length: *length,
                    };
                    if let Some(signature) = signature {
                        signature.aggregates.push((*span, ty.clone()));
                    } else {
                        self.record_aggregate_use(*span, ty.clone());
                    }
                    ty
                }
            }
            SymbolicType::Apply {
                declaration,
                arguments: symbolic,
                span,
            } => {
                let concrete: Vec<_> = symbolic
                    .iter()
                    .map(|ty| {
                        self.resolve_symbolic_use(
                            ty,
                            arguments,
                            signature.as_deref_mut(),
                            diagnostics,
                        )
                    })
                    .collect();
                if concrete.contains(&ResolvedType::Unknown) {
                    return ResolvedType::Unknown;
                }
                let site = if self.output.source_uses.concrete_check {
                    *span
                } else {
                    signature.map_or(*span, |signature| signature.site)
                };
                self.request(*declaration, concrete, site, diagnostics)
            }
        }
    }

    pub(super) fn record_aggregate_use(&mut self, site: Span, ty: ResolvedType) {
        let usage = (site, ty);
        if self.output.provenance.record_aggregate(&usage) {
            return;
        }
        if !self.output.aggregate_uses.contains(&usage) {
            self.output.aggregate_uses.push(usage);
        }
    }

    pub(super) fn scoped_type(
        &mut self,
        syntax: &TypeSyntax,
        position: TypePosition,
        scope: &FunctionTypeScope<'_>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let ty = self.resolve_source(syntax, position, scope, &scope.arguments(), diagnostics);
        self.output.source_uses.record(syntax.span(), ty);
    }

    pub(super) fn resolve_source(
        &mut self,
        syntax: &TypeSyntax,
        position: TypePosition,
        scope: &FunctionTypeScope<'_>,
        arguments: &[ResolvedType],
        diagnostics: &mut Vec<Diagnostic>,
    ) -> ResolvedType {
        let symbolic = self.declarations.bind(
            syntax,
            scope.module,
            scope.parameters,
            position,
            false,
            diagnostics,
        );
        symbolic.map_or(ResolvedType::Unknown, |ty| {
            self.resolve_symbolic(&ty, arguments, diagnostics)
        })
    }

    pub(super) fn substituted_type(
        &mut self,
        syntax: &TypeSyntax,
        position: TypePosition,
        scope: &FunctionTypeScope<'_>,
        arguments: &[ResolvedType],
        use_site: &mut SignatureUse,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> ResolvedType {
        let Some(symbolic) = self.declarations.bind(
            syntax,
            scope.module,
            scope.parameters,
            position,
            false,
            &mut Vec::new(),
        ) else {
            return ResolvedType::Unknown;
        };
        let ty = self.resolve_symbolic_use(&symbolic, arguments, Some(use_site), diagnostics);
        let unit_parameter = matches!(symbolic, SymbolicType::Parameter(_))
            && ty == ResolvedType::Unit
            && !position.allows_unit();
        let unit_slice =
            matches!(&ty, ResolvedType::Slice { element, .. } if **element == ResolvedType::Unit);
        if unit_parameter || unit_slice {
            use_site.invalid_position = true;
        }
        ty
    }

    pub(super) fn source_struct(
        &mut self,
        named: NamedTypeUse<'_>,
        site: Span,
        scope: &FunctionTypeScope<'_>,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        if self.reject_opaque_constructor(&named, scope, diagnostics) {
            self.output.source_uses.record(site, ResolvedType::Unknown);
            return;
        }
        let symbolic = self.declarations.bind_named(
            named,
            scope.module,
            scope.parameters,
            TypePosition::ConstructorPath,
            false,
            diagnostics,
        );
        let ty = symbolic.map_or(ResolvedType::Unknown, |ty| {
            self.resolve_symbolic(&ty, &scope.arguments(), diagnostics)
        });
        self.output.source_uses.record(site, ty);
    }

    /// 型引数を省略した構築子なら、指している宣言だけを記録します。
    pub(super) fn record_omitted_enum(
        &mut self,
        syntax: &TypeSyntax,
        scope: &FunctionTypeScope<'_>,
    ) -> bool {
        let omitted = self.declarations.omitted_enum(syntax, scope.module);
        if let Some(id) = omitted {
            let omitted_enums = &mut self.output.source_uses.omitted_enums;
            omitted_enums.insert(syntax.span(), id);
        }
        omitted.is_some()
    }

    pub(super) fn reject_opaque_constructor(
        &self,
        named: &NamedTypeUse<'_>,
        scope: &FunctionTypeScope<'_>,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> bool {
        if type_names::parameter_index(scope.parameters, named.module, named.name).is_some() {
            diagnostics.push(Diagnostic::new(
                format!("cannot construct opaque type parameter `{}`", named.name),
                Span::new(named.span.start, named.span.start + named.name.len()),
            ));
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::modules::{InMemoryModuleSource, load_program};
    use crate::parser::Parser;

    fn build(source: &str) -> (Program, Instances, Vec<Diagnostic>) {
        let mut parser = Parser::new(Lexer::new(source.into()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let mut diagnostics = Vec::new();
        let declarations = super::super::collect(&program, &mut diagnostics);
        let instances = instantiate(&program, &declarations, &mut diagnostics);
        (program, instances, diagnostics)
    }

    #[test]
    fn a_late_failure_invalidates_reserved_dependencies_and_phantom_arguments() {
        let source = concat!(
            "struct A<T> { next: B<T>, bad: G<T> } ",
            "struct B<T> { link: Ph<A<T>> } struct Ph<T> {} ",
            "struct G<T> { grow: G<[T; 1]> } struct H<T> { value: T } ",
            "fn f(a: A<i32>, b: B<i32>, good: H<bool>) {}",
        );
        let (program, instances, diagnostics) = build(source);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        for parameter in &program.functions[0].params[..2] {
            assert_eq!(
                instances.source_uses.type_at(parameter.param_type.span()),
                Some(&ResolvedType::Unknown)
            );
        }
        assert!(matches!(
            instances
                .source_uses
                .type_at(program.functions[0].params[2].param_type.span()),
            Some(ResolvedType::Struct(_))
        ));
    }

    #[test]
    fn singleton_prefixes_and_concrete_members_keep_separate_identities() {
        let (program, instances, diagnostics) = build(concat!(
            "struct Pair<T> { value: T } struct A {} struct B {} ",
            "enum Maybe<T> { None, Some(T) } enum Fixed { Only } ",
            "fn f(a: Pair<i32>, b: Maybe<bool>, c: Pair<i32>, d: Pair<bool>) {}",
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            instances
                .structs
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["A", "B", "Pair", "Pair"]
        );
        assert_eq!(
            instances
                .enums
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["Fixed", "Maybe"]
        );
        assert_eq!(
            instances.singletons,
            [
                None,
                Some(NamedTypeId::Struct(StructId(0))),
                Some(NamedTypeId::Struct(StructId(1))),
                None,
                Some(NamedTypeId::Enum(EnumId(0)))
            ]
        );
        let parameters = &program.functions[0].params;
        let at = |index: usize| {
            instances
                .source_uses
                .type_at(parameters[index].param_type.span())
                .unwrap()
        };
        assert_eq!(at(0), &ResolvedType::Struct(StructId(2)));
        assert_eq!(at(0), at(2));
        assert_eq!(at(1), &ResolvedType::Enum(EnumId(1)));
        assert_eq!(at(3), &ResolvedType::Struct(StructId(3)));
        assert_eq!(
            instances.structs[2].fields[0].name_span,
            instances.structs[3].fields[0].name_span
        );
        assert_eq!(
            instances.structs[2].fields[0].ty,
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: true
            }
        );
        assert_eq!(instances.structs[3].fields[0].ty, ResolvedType::Bool);
        let variants = &instances.enums[1].variants;
        assert_eq!(variants[0].id, VariantId(0));
        assert_eq!(variants[1].id, VariantId(1));
        assert_eq!(variants[1].payload[0].ty, ResolvedType::Bool);
        assert!(
            instances
                .source_uses
                .type_at(program.structs[0].fields[0].field_type.span())
                .is_none()
        );
    }

    #[test]
    fn phantom_ordered_and_array_arguments_are_part_of_the_key() {
        let (program, instances, diagnostics) = build(concat!(
            "struct Token<T> {} struct Pair<A, B> { first: A, second: B } ",
            "fn f(a: Token<i32>, b: Token<bool>, c: Pair<i32, bool>, ",
            "d: Pair<bool, i32>, e: Token<[i32; 1]>, f: Token<[i32; 2]>) {}",
        ));
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(instances.structs.len(), 6);
        for (index, parameter) in program.functions[0].params.iter().enumerate() {
            assert_eq!(
                instances.source_uses.type_at(parameter.param_type.span()),
                Some(&ResolvedType::Struct(StructId(index)))
            );
        }
        assert!(instances.structs[0].fields.is_empty() && instances.structs[1].fields.is_empty());
        assert_eq!(
            instances.structs[2].fields[0].ty,
            instances.structs[3].fields[1].ty
        );
        assert_eq!(instances.structs[2].fields[1].ty, ResolvedType::Bool);
        assert_eq!(instances.structs[3].fields[0].ty, ResolvedType::Bool);
        assert!(matches!(
            instances.struct_origins[4].arguments[0],
            ResolvedType::Array { length: 1, .. }
        ));
        assert!(matches!(
            instances.struct_origins[5].arguments[0],
            ResolvedType::Array { length: 2, .. }
        ));
    }

    #[test]
    fn finite_keys_converge_without_rejecting_same_key_recursion() {
        for (definitions, root, count) in [
            ("struct H<T> { value: T }", "H<H<i32>>", 2),
            (
                "struct A<T> { value: B<A<i32>> } struct B<U> {}",
                "A<bool>",
                3,
            ),
            ("struct A<T> { value: B<A<T>> } struct B<U> {}", "A<i32>", 2),
            (
                "struct P<T, U> { value: Ph<P<U, T>> } struct Ph<V> {}",
                "P<i32, bool>",
                4,
            ),
            ("struct P<T, U> { value: P<U, i32> }", "P<i32, bool>", 3),
            ("struct A<T> { value: A<T> }", "A<i32>", 1),
            (
                "struct G<T> { value: G<[T; 1]> } struct H<T> {}",
                "H<i32>",
                1,
            ),
        ] {
            let (_, instances, diagnostics) = build(&format!("{definitions} fn f(p: {root}) {{}}"));
            assert!(diagnostics.is_empty(), "{root}: {diagnostics:?}");
            assert_eq!(instances.structs.len(), count, "{root}");
            assert!(
                instances
                    .entries
                    .iter()
                    .all(|entry| entry.state == InstanceState::Ready)
            );
        }
    }

    #[test]
    fn failed_keys_are_not_reexpanded_and_independent_seeds_continue() {
        let (program, instances, diagnostics) = build(concat!(
            "struct G<T> { value: G<[T; 1]> } struct H<T> { value: T } ",
            "fn f(a: G<i32>, b: G<i32>, c: G<bool>, good: H<i32>) {}",
        ));
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(
            instances
                .entries
                .iter()
                .filter(|entry| entry.state == InstanceState::Failed)
                .count(),
            2
        );
        for parameter in &program.functions[0].params[..3] {
            assert_eq!(
                instances.source_uses.type_at(parameter.param_type.span()),
                Some(&ResolvedType::Unknown)
            );
        }
        assert_eq!(
            instances.structs[2].fields[0].ty,
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: true
            }
        );
    }

    #[test]
    fn concrete_fixed_and_supplied_names_resolve_in_their_own_modules() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import models; struct Value {} fn f(p: models.Pair<Value>) {}",
        );
        sources.add_file(
            "models.cyt",
            "pub struct Value {} pub struct Pair<T> { fixed: Value, supplied: T }",
        );
        let loaded = load_program("root.cyt", &sources).unwrap();
        let mut diagnostics = Vec::new();
        let declarations = super::super::collect(&loaded.program, &mut diagnostics);
        let instances = instantiate(&loaded.program, &declarations, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let pair = instances
            .structs
            .iter()
            .find(|schema| schema.name == "Pair")
            .unwrap();
        let expected = |root: bool| {
            let declaration = declarations
                .declarations
                .iter()
                .find(|d| d.name.value == "Value" && (d.module == ModuleId(0)) == root)
                .unwrap();
            instances.singletons[declarations.declaration_index(declaration.id)]
                .unwrap()
                .resolved()
        };
        assert_eq!(pair.fields[0].ty, expected(false));
        assert_eq!(pair.fields[1].ty, expected(true));
        assert_ne!(pair.fields[0].ty, pair.fields[1].ty);
    }

    #[test]
    fn unused_closed_arrays_keep_concrete_results_and_validation_positions() {
        let source = concat!(
            "#[move] struct Owned {} struct Container<A, B> { first: A, second: B } ",
            "struct G<T> { xs: [Owned; 1], nested: Container<T, [Owned; 2]> }",
        );
        let (_, instances, diagnostics) = build(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(instances.structs.len(), 1);
        assert_eq!(instances.closed_uses.len(), 2);
        for (usage, text, position, length) in [
            (
                &instances.closed_uses[0],
                "[Owned; 1]",
                TypePosition::StructField,
                1,
            ),
            (
                &instances.closed_uses[1],
                "[Owned; 2]",
                TypePosition::TypeArgument,
                2,
            ),
        ] {
            assert_eq!(&source[usage.span.start..usage.span.end], text);
            assert_eq!(usage.position, position);
            assert!(
                matches!(&usage.ty, ResolvedType::Array { length: n, element } if *n == length && **element == ResolvedType::Struct(StructId(0)))
            );
            assert!(instances.source_uses.type_at(usage.span).is_none());
        }
    }

    #[test]
    fn all_body_contexts_are_collected_in_the_existing_traversal_order() {
        let source = concat!(
            "struct Token<T> { ready: bool } enum Maybe<T> { None, Some(T) } ",
            "fn f() -> i32 { for (let a: Token<i8> = Token::<i8> { ready: false }; ",
            "Token::<i16> { ready: false }.ready; consume(Token::<i32> { ready: false })) ",
            "{ let b: Token<i64> = Token::<i64> { ready: false }; } ",
            "defer { let c: Token<u8> = Token::<u8> { ready: false }; } ",
            "while false { let c: Token<u16> = Token::<u16> { ready: false }; } ",
            "if false { let c: Token<u32> = Token::<u32> { ready: false }; } else { let c: Token<u64> = Token::<u64> { ready: false }; }; ",
            "match (Maybe::<bool>::Some(true)) { Maybe::Some(x) => { let c: Token<f32> = Token::<f32> { ready: false }; }, Maybe::None() => {} } ",
            "let d = match (Maybe::<i32>::None()) { Maybe::Some(x) => Token::<f64> { ready: false }, Maybe::None() => Token::<f64> { ready: false } }; ",
            "let n = 1 as i64; false && Token::<str> { ready: false }.ready; return 0; ",
            "let e: [Token<bool>; 1] = [Token::<bool> { ready: false }]; } ",
            "fn consume(t: Token<i32>) {} fn unit() -> Unit {}",
        );
        let (program, instances, diagnostics) = build(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let expected = [
            "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f32", "f64", "str", "bool",
        ];
        assert_eq!(instances.struct_origins.len(), expected.len());
        for (origin, name) in instances.struct_origins.iter().zip(expected) {
            assert_eq!(origin.arguments, [primitive_type(name).unwrap()]);
        }
        let result = program.functions[2].return_type.as_ref().unwrap();
        assert_eq!(
            instances.source_uses.type_at(result.span()),
            Some(&ResolvedType::Unit)
        );
        assert!(
            instances
                .source_uses
                .entries
                .iter()
                .any(|(span, ty)| &source[span.start..span.end] == "i64"
                    && ty == &primitive_type("i64").unwrap())
        );
        assert!(
            instances
                .source_uses
                .entries
                .iter()
                .any(
                    |(span, ty)| &source[span.start..span.end] == "[Token<bool>; 1]"
                        && matches!(ty, ResolvedType::Array { length: 1, .. })
                )
        );
    }
}
