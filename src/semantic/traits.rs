use super::generic_types::NamedTypeDeclId;
use super::*;
use crate::ast::{FunctionDef, ImplId, SourceDeclarationId, TraitDef, TraitRef, TraitSignature};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct TraitId(pub(super) usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BuiltinBound {
    Copy,
    Eq,
    Ord,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    Float,
}

impl BuiltinBound {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Copy => "Copy",
            Self::Eq => "Eq",
            Self::Ord => "Ord",
            Self::Add => "Add",
            Self::Sub => "Sub",
            Self::Mul => "Mul",
            Self::Div => "Div",
            Self::Rem => "Rem",
            Self::Neg => "Neg",
            Self::Float => "Float",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Bound {
    Trait(TraitId),
    Builtin(BuiltinBound),
}

impl Bound {
    pub(super) fn is_guaranteed_by(self, bounds: &[Self]) -> bool {
        bounds.contains(&self)
            || (self == Self::Builtin(BuiltinBound::Eq)
                && bounds.contains(&Self::Builtin(BuiltinBound::Ord)))
    }
}

pub(super) type TraitNames = HashMap<(ModuleId, String), TraitId>;

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TypeFunctions {
    pub(super) by_type: HashMap<ResolvedType, HashMap<String, FunctionId>>,
    pub(super) by_source: HashMap<SourceDeclarationId, (FunctionId, NamedTypeId)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TraitTable {
    traits: Vec<ResolvedTrait>,
    by_name: TraitNames,
    impls: HashMap<(TraitId, ResolvedType), ImplEntry>,
    pub(super) type_functions: TypeFunctions,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TypeImplHeaders {
    invalid: Vec<Span>,
    ignored_types: HashSet<Span>,
}

impl TypeImplHeaders {
    pub(super) fn collect(program: &Program) -> Self {
        let mut headers = Self::default();
        if program
            .impls
            .iter()
            .all(|definition| definition.trait_ref.is_some())
        {
            return headers;
        }
        let mut declarations = HashMap::new();
        for (module, name, parameters) in program
            .structs
            .iter()
            .map(|d| (d.module, &d.name, &d.type_parameters))
            .chain(
                program
                    .enums
                    .iter()
                    .map(|d| (d.module, &d.name, &d.type_parameters)),
            )
        {
            let first = declarations
                .entry((module, name.value.as_str()))
                .or_insert((name.token.span.start, parameters.is_empty()));
            if name.token.span.start < first.0 {
                *first = (name.token.span.start, parameters.is_empty());
            }
        }
        for definition in &program.impls {
            if definition.trait_ref.is_some() {
                continue;
            }
            if matches!(&definition.self_type, TypeSyntax::Named { name, module: None, arguments, .. }
                if arguments.is_empty() && declarations.get(&(definition.module, name.as_str())).is_some_and(|(_, concrete)| *concrete))
            {
                continue;
            }
            let span = definition.self_type.span();
            headers.invalid.push(span);
            headers.ignored_types.insert(span);
            headers.ignored_types.extend(&definition.self_type_uses);
        }
        headers
    }

    pub(super) fn ignores(&self, span: Span) -> bool {
        self.ignored_types.contains(&span)
    }

    pub(super) fn report_invalid(&self, diagnostics: &mut Vec<Diagnostic>) {
        diagnostics.extend(self.invalid.iter().map(|&span| {
            Diagnostic::new(
                "type impl requires a non-generic struct or enum declared in the same module",
                span,
            )
        }));
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ResolvedTrait {
    name: String,
    module: ModuleId,
    public: bool,
    signatures: Vec<ResolvedSignature>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ResolvedSignature {
    name: String,
    params: Vec<SelfOrType>,
    ret: SelfOrType,
}

pub(super) struct TraitMethod<'a> {
    pub(super) trait_id: TraitId,
    pub(super) module: ModuleId,
    pub(super) signature: &'a ResolvedSignature,
}

impl ResolvedSignature {
    pub(super) fn substitute(&self, ty: &ResolvedType) -> FunctionSignature {
        FunctionSignature {
            params: self
                .params
                .iter()
                .map(|param| param.substitute(ty))
                .collect(),
            return_type: self.ret.substitute(ty).ty,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum SelfOrType {
    Self_,
    RefSelf { mutable: bool },
    Type(ParameterType),
    Unit,
}

impl SelfOrType {
    fn substitute(&self, ty: &ResolvedType) -> ParameterType {
        match self {
            Self::Self_ => ParameterType {
                ty: ty.clone(),
                passing: ParameterPassing::Value,
            },
            Self::RefSelf { mutable } => ParameterType {
                ty: ty.clone(),
                passing: ParameterPassing::Reference(if *mutable {
                    ReferenceAccess::Mutable
                } else {
                    ReferenceAccess::Shared
                }),
            },
            Self::Type(parameter) => parameter.clone(),
            Self::Unit => ParameterType {
                ty: ResolvedType::Unit,
                passing: ParameterPassing::Value,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct ImplEntry {
    pub(super) impl_id: ImplId,
    pub(super) functions: HashMap<String, FunctionId>,
}

impl TraitTable {
    pub(super) fn new(by_name: TraitNames) -> Self {
        Self {
            by_name,
            ..Self::default()
        }
    }

    pub(super) fn print_trait(
        &self,
        module: ModuleId,
        stream: EnumId,
        result: EnumId,
    ) -> Option<TraitId> {
        let id = self.named(module, "Print")?;
        let definition = &self.traits[id.0];
        let [signature] = definition.signatures.as_slice() else {
            return None;
        };
        let value = |id| {
            SelfOrType::Type(ParameterType {
                ty: ResolvedType::Enum(id),
                passing: ParameterPassing::Value,
            })
        };
        (definition.public
            && definition.module == module
            && signature.name == "write"
            && signature.params == [SelfOrType::RefSelf { mutable: false }, value(stream)]
            && signature.ret == value(result))
        .then_some(id)
    }

    /// `expected` は `Self` を `receiver` に置き換えたシグネチャです。
    pub(super) fn allocator_trait(
        &self,
        module: ModuleId,
        receiver: &ResolvedType,
        expected: &[(&str, FunctionSignature)],
    ) -> Option<TraitId> {
        let id = self.named(module, "Allocator")?;
        let definition = &self.traits[id.0];
        (definition.public
            && definition.signatures.len() == expected.len()
            && definition
                .signatures
                .iter()
                .zip(expected)
                .all(|(declared, (name, expected))| {
                    declared.name == *name
                        && declared.params.first() == Some(&SelfOrType::RefSelf { mutable: true })
                        && declared
                            .params
                            .iter()
                            .map(|p| p.substitute(receiver))
                            .eq(expected.params.iter().cloned())
                        && declared.ret.substitute(receiver).ty == expected.return_type
                }))
        .then_some(id)
    }

    pub(super) fn lookup(&self, id: TraitId, ty: &ResolvedType) -> Option<&ImplEntry> {
        self.impls.get(&(id, ty.clone()))
    }

    pub(super) fn named(&self, module: ModuleId, name: &str) -> Option<TraitId> {
        self.by_name.get(&(module, name.to_owned())).copied()
    }

    pub(super) fn signature(&self, id: TraitId, name: &str) -> Option<&ResolvedSignature> {
        self.traits[id.0]
            .signatures
            .iter()
            .find(|sig| sig.name == name)
    }

    pub(super) fn name(&self, id: TraitId) -> &str {
        &self.traits[id.0].name
    }
}

pub(super) struct TypeImplFunctions {
    targets: Vec<Option<NamedTypeDeclId>>,
    registrations: HashMap<SourceDeclarationId, FunctionId>,
}

impl TypeImplFunctions {
    pub(super) fn collect(
        program: &Program,
        headers: &TypeImplHeaders,
        type_names: &HashMap<(ModuleId, String), NamedTypeDeclId>,
    ) -> Self {
        let targets: Vec<_> = program
            .impls
            .iter()
            .map(|implementation| {
                if implementation.trait_ref.is_some()
                    || headers.ignores(implementation.self_type.span())
                {
                    return None;
                }
                let TypeSyntax::Named { name, .. } = &implementation.self_type else {
                    unreachable!("eligible type impl headers name their type");
                };
                type_names
                    .get(&(implementation.module, name.clone()))
                    .copied()
                    .filter(|id| id.type_parameters(program).is_empty())
            })
            .collect();
        let mut names = HashSet::new();
        let mut registrations = HashMap::new();
        for (index, function) in program.functions.iter().enumerate() {
            if let FunctionOwner::Impl(id) = function.owner
                && let Some(target) = targets[id.0]
                && names.insert((target.source_id(program), function.name.value.as_str()))
            {
                registrations.insert(function_source_id(function), FunctionId(index));
            }
        }
        Self {
            targets,
            registrations,
        }
    }

    pub(super) fn registration(&self, source: SourceDeclarationId) -> Option<FunctionId> {
        self.registrations.get(&source).copied()
    }

    pub(super) fn registered_members<'a>(
        &'a self,
        program: &'a Program,
    ) -> impl Iterator<Item = (NamedTypeDeclId, &'a str, SourceDeclarationId)> {
        self.registrations.iter().map(|(&source, &id)| {
            let function = &program.functions[id.0];
            let FunctionOwner::Impl(owner) = function.owner else {
                unreachable!("only type impl members are registered");
            };
            (
                self.targets[owner.0].expect("registered type impl target"),
                function.name.value.as_str(),
                source,
            )
        })
    }
}

fn function_source_id(function: &FunctionDef) -> SourceDeclarationId {
    SourceDeclarationId {
        module: function.module,
        name_span: function.name.token.span,
    }
}

#[derive(PartialEq, Eq)]
pub(super) enum TypeFunctionReceiver {
    Receiver,
    Receiverless,
    Unknown,
}

impl TypeFunctionReceiver {
    pub(super) fn classify(ty: &ResolvedType, signature: &FunctionSignature) -> Self {
        match signature.params.first() {
            Some(parameter) if parameter.ty == *ty => Self::Receiver,
            Some(parameter) if parameter.ty.contains_unknown() => Self::Unknown,
            _ => Self::Receiverless,
        }
    }
}

pub(super) fn resolve_type_impls(
    program: &Program,
    headers: &TypeImplHeaders,
    type_names: &HashMap<(ModuleId, String), NamedTypeDeclId>,
    mut type_of: impl FnMut(&crate::ast::ImplDef) -> Option<ResolvedType>,
    diagnostics: &mut Vec<Diagnostic>,
) -> TypeFunctions {
    let mut table = TypeFunctions::default();
    if program
        .impls
        .iter()
        .all(|implementation| implementation.trait_ref.is_some())
    {
        return table;
    }
    headers.report_invalid(diagnostics);
    let functions = TypeImplFunctions::collect(program, headers, type_names);
    for function in &program.functions {
        let FunctionOwner::Impl(id) = function.owner else {
            continue;
        };
        let implementation = &program.impls[id.0];
        let Some(declaration) = functions.targets[id.0] else {
            continue;
        };
        let name = &function.name;
        if let NamedTypeDeclId::Enum(index) = declaration {
            let definition = &program.enums[index];
            if definition
                .variants
                .iter()
                .any(|variant| variant.name.value == name.value)
            {
                diagnostics.push(Diagnostic::new(
                    format!(
                        "type function `{}` conflicts with variant of enum `{}`",
                        name.value, definition.name.value,
                    ),
                    name.token.span,
                ));
            }
        }
        let ty = match type_of(implementation) {
            Some(ResolvedType::Struct(id)) => NamedTypeId::Struct(id),
            Some(ResolvedType::Enum(id)) => NamedTypeId::Enum(id),
            _ => continue,
        };
        let source = function_source_id(function);
        if let Some(target) = functions.registration(source) {
            table
                .by_type
                .entry(ty.resolved())
                .or_default()
                .insert(name.value.clone(), target);
            table.by_source.insert(source, (target, ty));
        } else {
            diagnostics.push(Diagnostic::new(
                format!("duplicate type function `{}`", name.value),
                name.token.span,
            ));
        }
    }
    table
}

pub(super) fn collect_names(
    program: &Program,
    module_imports: &std::collections::BTreeMap<ModuleId, HashSet<&str>>,
    diagnostics: &mut Vec<Diagnostic>,
) -> TraitNames {
    if program.traits.is_empty() {
        return TraitNames::new();
    }
    let mut occupied: HashSet<_> = program
        .structs
        .iter()
        .map(|d| (d.module, d.name.value.as_str()))
        .chain(
            program
                .enums
                .iter()
                .map(|d| (d.module, d.name.value.as_str())),
        )
        .chain(
            program
                .functions
                .iter()
                .filter(|f| f.owner == FunctionOwner::TopLevel)
                .map(|d| (d.module, d.name.value.as_str())),
        )
        .chain(
            program
                .extern_functions
                .iter()
                .map(|d| (d.module, d.name.value.as_str())),
        )
        .collect();
    let mut by_name = TraitNames::new();
    for (index, definition) in program.traits.iter().enumerate() {
        let name = &definition.name;
        if occupied.insert((definition.module, name.value.as_str())) {
            validate_type_declaration_name(name, "trait", &HashSet::new(), true, diagnostics);
        } else {
            report_duplicate(diagnostics, "trait", &name.value, name.token.span);
        }
        if name.value == crate::parser::IMPLICIT_STD_MODULE
            || module_imports
                .get(&definition.module)
                .is_some_and(|imports| imports.contains(name.value.as_str()))
        {
            diagnostics.push(Diagnostic::new(
                format!(
                    "trait name `{}` conflicts with imported module `{}`",
                    name.value, name.value
                ),
                name.token.span,
            ));
        }
        by_name
            .entry((definition.module, name.value.clone()))
            .or_insert(TraitId(index));
    }
    by_name
}

impl ResolvedGlobals {
    pub(super) fn trait_methods(
        &self,
        module: ModuleId,
        ty: &ResolvedType,
        name: &str,
    ) -> Option<Vec<TraitMethod<'_>>> {
        let bounds = match ty {
            ResolvedType::OpaqueParameter { declaration, index } => {
                Some(self.bounds_of(*declaration, *index)?)
            }
            _ => None,
        };
        let mut methods = Vec::new();
        for (index, definition) in self.traits.traits.iter().enumerate() {
            if definition.module != module
                && !(definition.public
                    && self.imports.iter().any(|import| {
                        import.module == module && import.target_module == definition.module
                    }))
            {
                continue;
            }
            let trait_id = TraitId(index);
            let Some(signature) = self.traits.signature(trait_id, name) else {
                continue;
            };
            if !matches!(
                signature.params.first(),
                Some(SelfOrType::Self_ | SelfOrType::RefSelf { .. })
            ) {
                continue;
            }
            if bounds.map_or_else(
                || self.traits.lookup(trait_id, ty).is_some(),
                |bounds| bounds.contains(&Bound::Trait(trait_id)),
            ) {
                methods.push(TraitMethod {
                    trait_id,
                    module: definition.module,
                    signature,
                });
            }
        }
        Some(methods)
    }

    pub(super) fn first_missing_bound<'a>(
        &self,
        target: FunctionId,
        type_arguments: &'a [ResolvedType],
        moves: Option<&moves::MoveKinds>,
        check: impl Fn(usize, &ResolvedType) -> bool,
    ) -> Option<(&'a ResolvedType, Bound)> {
        for (parameter, ty) in type_arguments.iter().enumerate() {
            let Some(bounds) = self.bounds_of(target, parameter) else {
                continue;
            };
            if bounds.is_empty() || ty.contains_unknown() || !check(parameter, ty) {
                continue;
            }
            if let Some(missing) = bounds.iter().copied().find(|bound| match bound {
                Bound::Trait(id) => self.traits.lookup(*id, ty).is_none(),
                Bound::Builtin(bound) => {
                    moves.is_some_and(|moves| !bound.accepts_concrete(ty, moves))
                }
            }) {
                return Some((ty, missing));
            }
        }
        None
    }

    pub(super) fn concrete_bound_failure(&self, ty: &str, missing: Bound) -> String {
        match missing {
            Bound::Trait(id) => format!("`{ty}` does not implement `{}`", self.traits.name(id)),
            Bound::Builtin(bound) => {
                format!("`{ty}` does not satisfy built-in bound `{}`", bound.name())
            }
        }
    }

    pub(super) fn resolve_traits(
        &mut self,
        program: &Program,
        move_kinds: &moves::MoveKinds,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        self.traits.traits = program
            .traits
            .iter()
            .map(|definition| resolve_trait(definition, self, move_kinds, diagnostics))
            .collect();
        if let Some(module) = self.source_types.bundled_io {
            self.io = io::IoBindings::resolve(
                program,
                self,
                module,
                self.source_types.formats.as_deref(),
            );
            if self.io.is_none() {
                diagnostics.push(io::invalid_bindings(program, module));
            }
        }
        if let Some(module) = self.source_types.bundled_alloc {
            self.alloc = allocator::AllocBindings::resolve(program, self, module);
            if self.alloc.is_none() {
                diagnostics.push(allocator::invalid_bindings(program, module));
            }
        }
        if let Some(module) = self.source_types.bundled_string {
            self.string = owned_string::StringBindings::resolve(program, self, module);
            if self.string.is_none() {
                diagnostics.push(owned_string::invalid_bindings(program, module));
            }
        }
        if let Some(module) = self.source_types.bundled_array {
            self.array = owned_array::ArrayBindings::resolve(program, self, module);
            if self.array.is_none() {
                diagnostics.push(owned_array::invalid_bindings(program, module));
            }
        }
        self.traits.impls = resolve_impls(program, self, move_kinds, diagnostics);
    }

    pub(super) fn resolve_trait_ref(
        &self,
        module: ModuleId,
        reference: &TraitRef,
    ) -> Result<TraitId, Diagnostic> {
        self.resolve_trait_ref_with_visibility(module, reference, false)
    }

    fn resolve_trait_ref_with_visibility(
        &self,
        module: ModuleId,
        reference: &TraitRef,
        public_declaration: bool,
    ) -> Result<TraitId, Diagnostic> {
        let target = if let Some(qualifier) = &reference.module {
            self.resolve_import(module, &qualifier.value)
                .ok_or_else(|| {
                    Diagnostic::new(
                        format!("unknown module `{}`", qualifier.value),
                        qualifier.token.span,
                    )
                })?
        } else {
            module
        };
        let name = &reference.name.value;
        let Some(id) = self.traits.named(target, name) else {
            let exists = self.lookup_named_type(target, name) != GlobalLookup::Missing
                || self.lookup_module_function(target, name) != GlobalLookup::Missing
                || (reference.module.is_none() && primitive_type(name).is_some())
                || self
                    .type_declarations
                    .iter()
                    .any(|d| d.module == target && d.name == *name)
                || self
                    .constants
                    .index
                    .constants
                    .iter()
                    .any(|d| d.module == target && d.name == *name);
            let message = if exists {
                format!("`{name}` is not a trait")
            } else {
                format!("undefined trait `{name}`")
            };
            return Err(Diagnostic::new(message, reference.span));
        };
        if !self.traits.traits[id.0].public {
            let message = if public_declaration {
                Some(format!(
                    "trait `{name}` is not public and cannot be used in a public declaration"
                ))
            } else {
                reference.module.as_ref().map(|qualifier| {
                    format!(
                        "trait `{name}` is not public in module `{}`",
                        qualifier.value
                    )
                })
            };
            if let Some(message) = message {
                return Err(Diagnostic::new(message, reference.span));
            }
        }
        Ok(id)
    }

    pub(super) fn resolve_function_bounds(
        &mut self,
        program: &Program,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let mut invalid = HashSet::new();
        self.function_bounds = program
            .functions
            .iter()
            .enumerate()
            .map(|(function, definition)| {
                definition
                    .bounds
                    .iter()
                    .enumerate()
                    .map(|(parameter, bounds)| {
                        let mut resolved = Vec::new();
                        for bound in bounds {
                            match self.resolve_function_bound(definition, bound) {
                                Ok(id) if resolved.contains(&id) => {
                                    let kind = match id {
                                        Bound::Trait(_) => "trait bound",
                                        Bound::Builtin(_) => "built-in bound",
                                    };
                                    let name = &bound.name.value;
                                    diagnostics.push(Diagnostic::new(
                                        format!("duplicate {kind} `{name}`"),
                                        bound.span,
                                    ));
                                }
                                Ok(id) => resolved.push(id),
                                Err(error) => {
                                    diagnostics.push(error);
                                    invalid.insert((FunctionId(function), parameter));
                                }
                            }
                        }
                        resolved
                    })
                    .collect()
            })
            .collect();
        self.invalid_function_bounds = invalid;
    }

    fn resolve_function_bound(
        &self,
        definition: &crate::ast::FunctionDef,
        reference: &TraitRef,
    ) -> Result<Bound, Diagnostic> {
        if let Some(builtin) = self.unshadowed_builtin_bound(definition.module, reference) {
            Ok(Bound::Builtin(builtin))
        } else {
            self.resolve_trait_ref_with_visibility(
                definition.module,
                reference,
                definition.public.is_some(),
            )
            .map(Bound::Trait)
        }
    }

    pub(super) fn unshadowed_builtin_bound(
        &self,
        module: ModuleId,
        reference: &TraitRef,
    ) -> Option<BuiltinBound> {
        if reference.module.is_some() {
            return None;
        }
        let name = reference.name.value.as_str();
        let bound = match name {
            "Copy" => BuiltinBound::Copy,
            "Eq" => BuiltinBound::Eq,
            "Ord" => BuiltinBound::Ord,
            "Add" => BuiltinBound::Add,
            "Sub" => BuiltinBound::Sub,
            "Mul" => BuiltinBound::Mul,
            "Div" => BuiltinBound::Div,
            "Rem" => BuiltinBound::Rem,
            "Neg" => BuiltinBound::Neg,
            "Float" => BuiltinBound::Float,
            _ => return None,
        };
        self.traits.named(module, name).is_none().then_some(bound)
    }

    pub(super) fn checks_builtin_call_bounds(
        &self,
        caller: Option<FunctionId>,
        target: FunctionId,
    ) -> bool {
        self.has_builtin_bounds(target) || caller.is_some_and(|id| self.has_builtin_bounds(id))
    }

    pub(super) fn has_builtin_bounds(&self, function: FunctionId) -> bool {
        self.has_builtin_bound_matching(function, |_| true)
    }

    pub(super) fn has_arithmetic_bounds(&self, function: FunctionId) -> bool {
        self.has_builtin_bound_matching(function, |bound| {
            matches!(
                bound,
                BuiltinBound::Add
                    | BuiltinBound::Sub
                    | BuiltinBound::Mul
                    | BuiltinBound::Div
                    | BuiltinBound::Rem
                    | BuiltinBound::Neg
            )
        })
    }

    fn has_builtin_bound_matching(
        &self,
        function: FunctionId,
        matches_bound: impl Fn(BuiltinBound) -> bool,
    ) -> bool {
        self.function_bounds
            .get(function.0)
            .is_some_and(|parameters| {
                (0..parameters.len())
                    .filter_map(|parameter| self.bounds_of(function, parameter))
                    .flatten()
                    .any(|bound| matches!(bound, Bound::Builtin(bound) if matches_bound(*bound)))
            })
    }

    pub(super) fn has_builtin_bound(&self, ty: &ResolvedType, bound: BuiltinBound) -> bool {
        let ResolvedType::OpaqueParameter { declaration, index } = ty else {
            return false;
        };
        self.bounds_of(*declaration, *index)
            .is_some_and(|bounds| bounds.contains(&Bound::Builtin(bound)))
    }
}

pub(super) enum SignatureType<'a> {
    Self_,
    RefSelf { mutable: bool },
    Concrete(&'a TypeSyntax, TypePosition, ParameterPassing),
    InvalidSelf,
}

pub(super) fn signature_type(syntax: &TypeSyntax, position: TypePosition) -> SignatureType<'_> {
    if is_self(syntax) {
        return SignatureType::Self_;
    }
    if position == TypePosition::Parameter
        && let TypeSyntax::Reference {
            referent, mut_span, ..
        } = syntax
        && is_self(referent)
    {
        return SignatureType::RefSelf {
            mutable: mut_span.is_some(),
        };
    }
    if contains_self(syntax) {
        return SignatureType::InvalidSelf;
    }
    if position == TypePosition::Parameter {
        let (syntax, position, passing) = parameter_type_syntax(syntax, None, &mut Vec::new())
            .expect("trait parameters have no external ABI");
        SignatureType::Concrete(syntax, position, passing)
    } else {
        SignatureType::Concrete(syntax, position, ParameterPassing::Value)
    }
}

fn is_self(syntax: &TypeSyntax) -> bool {
    matches!(syntax, TypeSyntax::Named { name, module: None, arguments, .. }
        if name == "Self" && arguments.is_empty())
}

fn contains_self(syntax: &TypeSyntax) -> bool {
    match syntax {
        TypeSyntax::Named {
            name,
            module,
            arguments,
            ..
        } => (module.is_none() && name == "Self") || arguments.iter().any(contains_self),
        TypeSyntax::Array { element, .. }
        | TypeSyntax::Slice { element, .. }
        | TypeSyntax::Reference {
            referent: element, ..
        } => contains_self(element),
        TypeSyntax::Tuple { elements, .. } => elements.iter().any(contains_self),
        TypeSyntax::Function {
            parameters,
            return_type,
            ..
        } => parameters.iter().any(contains_self) || contains_self(return_type),
    }
}

fn resolve_trait(
    definition: &TraitDef,
    globals: &ResolvedGlobals,
    move_kinds: &moves::MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) -> ResolvedTrait {
    let mut names = HashSet::new();
    let signatures = definition
        .signatures
        .iter()
        .filter_map(|signature| {
            let name = &signature.name;
            if !names.insert(&name.value) {
                report_duplicate(diagnostics, "trait signature", &name.value, name.token.span);
                return None;
            }
            validate_declaration_name(name, "function", &HashSet::new(), true, diagnostics);
            check_parameter_names(signature, diagnostics);
            let mut resolve = |syntax, position| {
                resolve_signature_type(
                    syntax,
                    position,
                    definition,
                    globals,
                    move_kinds,
                    diagnostics,
                )
            };
            let params = signature
                .params
                .iter()
                .map(|p| resolve(&p.param_type, TypePosition::Parameter))
                .collect();
            let ret = signature
                .return_type
                .as_ref()
                .map_or(SelfOrType::Unit, |syntax| {
                    resolve(syntax, TypePosition::ReturnType)
                });
            Some(ResolvedSignature {
                name: name.value.clone(),
                params,
                ret,
            })
        })
        .collect();
    ResolvedTrait {
        name: definition.name.value.clone(),
        module: definition.module,
        public: definition.public.is_some(),
        signatures,
    }
}

fn check_parameter_names(signature: &TraitSignature, diagnostics: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for parameter in &signature.params {
        let mut bindings = Vec::new();
        parameter.pattern.collect_binding_identifiers(&mut bindings);
        for name in bindings {
            if !seen.insert(&name.value) {
                report_duplicate(diagnostics, "parameter", &name.value, name.token.span);
            }
        }
    }
}

fn resolve_signature_type(
    syntax: &TypeSyntax,
    position: TypePosition,
    definition: &TraitDef,
    globals: &ResolvedGlobals,
    move_kinds: &moves::MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) -> SelfOrType {
    let (inner, position, passing) = match signature_type(syntax, position) {
        SignatureType::Self_ => return SelfOrType::Self_,
        SignatureType::RefSelf { mutable } => return SelfOrType::RefSelf { mutable },
        SignatureType::Concrete(inner, position, passing) => (inner, position, passing),
        SignatureType::InvalidSelf => {
            diagnostics.push(Diagnostic::new(
                "`Self` is only allowed as `Self`, `&Self` or `&mut Self` in a trait signature, and only `Self` in a return type",
                syntax.span(),
            ));
            return SelfOrType::Type(ParameterType {
                ty: ResolvedType::Unknown,
                passing: ParameterPassing::Value,
            });
        }
    };
    let mut ty = resolve_type(inner, position, definition.module, globals, diagnostics);
    if globals.source_types.type_at(inner.span()).is_none()
        && move_kinds.check_aggregate_storage(inner, &ty, diagnostics)
    {
        ty = ResolvedType::Unknown;
    }
    closures::check_signature(
        inner,
        &mut ty,
        &|ty| !move_kinds.contains_move(ty),
        diagnostics,
    );
    if definition.public.is_some()
        && let Some(id) = contains_non_pub_type_of(&ty, definition.module, globals)
    {
        diagnostics.push(Diagnostic::new(
            format!(
                "{} `{}` is not public and cannot be used in a public declaration",
                id.kind(),
                globals.type_name(id)
            ),
            syntax.span(),
        ));
    }
    SelfOrType::Type(ParameterType { ty, passing })
}

pub(super) fn impl_type_has_supported_shape(syntax: &TypeSyntax) -> bool {
    matches!(syntax, TypeSyntax::Named { .. } | TypeSyntax::Array { .. })
}

pub(super) fn suppress_self_copy_errors(program: &Program, diagnostics: &mut Vec<Diagnostic>) {
    let mut header_starts = HashMap::new();
    let mut header_errors = HashSet::new();
    let mut outer_errors = HashSet::new();
    let mut suppressed = HashSet::new();
    for implementation in program
        .impls
        .iter()
        .filter(|i| !i.self_type_uses.is_empty())
    {
        let header = implementation.self_type.span();
        header_starts.extend(
            implementation
                .self_type_uses
                .iter()
                .map(|site| (site.start, header.start)),
        );
        let start = diagnostics.partition_point(|diagnostic| diagnostic.span.start < header.start);
        let header_diagnostics = diagnostics[start..]
            .iter()
            .take_while(|diagnostic| diagnostic.span.start <= header.end)
            .enumerate()
            .filter(|(_, diagnostic)| diagnostic.span.end <= header.end);
        for (offset, diagnostic) in header_diagnostics {
            let (span, rule) = diagnostic.key();
            let message = diagnostic.message.as_str();
            if !header_errors.insert((span, rule, message)) {
                suppressed.insert(start + offset);
            }
            if span.start == header.start {
                outer_errors.insert((header.start, rule, message));
            }
        }
    }
    if suppressed.is_empty() && outer_errors.is_empty() {
        return;
    }
    suppressed.extend(
        diagnostics
            .iter()
            .enumerate()
            .filter_map(|(index, diagnostic)| {
                let (span, rule) = diagnostic.key();
                let header = header_starts.get(&span.start)?;
                outer_errors
                    .contains(&(*header, rule, diagnostic.message.as_str()))
                    .then_some(index)
            }),
    );
    let mut index = 0;
    diagnostics.retain(|_| {
        let keep = !suppressed.contains(&index);
        index += 1;
        keep
    });
}

fn impl_type(
    trait_id: TraitId,
    definition: &crate::ast::ImplDef,
    globals: &ResolvedGlobals,
    move_kinds: &moves::MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<ResolvedType> {
    let syntax = &definition.self_type;
    if impl_type_has_supported_shape(syntax) {
        let ty = resolve_type(
            syntax,
            TypePosition::ReturnType,
            definition.module,
            globals,
            diagnostics,
        );
        if ty.contains_unknown() {
            return None;
        }
        if ty == ResolvedType::Str
            && globals
                .io
                .as_ref()
                .is_some_and(|io| io.module == definition.module && io.print_trait == trait_id)
        {
            return Some(ty);
        }
        if matches!(
            ty,
            ResolvedType::Array { .. }
                | ResolvedType::Struct(_)
                | ResolvedType::Enum(_)
                | ResolvedType::Bool
                | ResolvedType::Char
                | ResolvedType::Int { .. }
                | ResolvedType::Float(_)
        ) {
            return (!move_kinds.check_aggregate_storage(syntax, &ty, diagnostics)).then_some(ty);
        }
    }
    diagnostics.push(Diagnostic::new(
        "impl requires a concrete implementation type",
        syntax.span(),
    ));
    None
}

pub(super) fn declaring_module(ty: &ResolvedType, globals: &ResolvedGlobals) -> Option<ModuleId> {
    match ty {
        ResolvedType::Struct(id) => Some(globals.type_module(NamedTypeId::Struct(*id))),
        ResolvedType::Enum(id) => Some(globals.type_module(NamedTypeId::Enum(*id))),
        ResolvedType::Array { element, .. } => declaring_module(element, globals),
        _ => None,
    }
}

fn resolve_impls(
    program: &Program,
    globals: &ResolvedGlobals,
    move_kinds: &moves::MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<(TraitId, ResolvedType), ImplEntry> {
    let mut impls = HashMap::new();
    if program.impls.is_empty() {
        return impls;
    }
    let mut first_in_module = HashMap::new();
    let mut functions = vec![Vec::new(); program.impls.len()];
    for (index, function) in program.functions.iter().enumerate() {
        if let FunctionOwner::Impl(id) = function.owner {
            functions[id.0].push((FunctionId(index), function));
        }
    }
    for (index, definition) in program.impls.iter().enumerate() {
        let Some(trait_ref) = &definition.trait_ref else {
            continue;
        };
        if globals
            .unshadowed_builtin_bound(definition.module, trait_ref)
            .is_some()
        {
            diagnostics.push(Diagnostic::new(
                format!(
                    "cannot explicitly implement built-in bound `{}`",
                    trait_ref.name.value
                ),
                trait_ref.name.token.span,
            ));
            continue;
        }
        let id = match globals.resolve_trait_ref(definition.module, trait_ref) {
            Ok(id) => id,
            Err(diagnostic) => {
                diagnostics.push(diagnostic);
                continue;
            }
        };
        let Some(ty) = impl_type(id, definition, globals, move_kinds, diagnostics) else {
            continue;
        };
        let resolved_trait = &globals.traits.traits[id.0];
        let name = &trait_ref.name.value;
        let key = (definition.module, id, ty.clone());
        match first_in_module.entry(key) {
            std::collections::hash_map::Entry::Occupied(first) => {
                diagnostics.push(Diagnostic::new(
                    format!(
                        "duplicate impl for trait `{name}` (first impl starts at byte {})",
                        first.get()
                    ),
                    definition.header_span,
                ));
            }
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(definition.header_span.start);
                if definition.module != resolved_trait.module
                    && Some(definition.module) != declaring_module(&ty, globals)
                {
                    diagnostics.push(Diagnostic::new(
                        format!("impl for trait `{name}` must be in the trait's or the type's declaring module"),
                        definition.header_span,
                    ));
                }
            }
        }
        let functions = check_conformance(
            &functions[index],
            &resolved_trait.signatures,
            &ty,
            definition.header_span,
            globals,
            diagnostics,
        );
        // 適合や配置の誤りを、呼び出し側で「実装がない」と重ねて報告しない
        impls.entry((id, ty)).or_insert(ImplEntry {
            impl_id: ImplId(index),
            functions,
        });
    }
    impls
}

fn check_conformance(
    definitions: &[(FunctionId, &crate::ast::FunctionDef)],
    required: &[ResolvedSignature],
    ty: &ResolvedType,
    header: Span,
    globals: &ResolvedGlobals,
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<String, FunctionId> {
    let mut functions = HashMap::new();
    for &(id, definition) in definitions {
        let name = &definition.name;
        let message = if functions.contains_key(&name.value) {
            Some(format!("duplicate impl function `{}`", name.value))
        } else {
            functions.insert(name.value.clone(), id);
            match required.iter().find(|sig| sig.name == name.value) {
                None => Some(format!(
                    "impl function `{}` is not declared by the trait",
                    name.value
                )),
                Some(expected) if !matches_signature(expected, &globals.signatures[id.0], ty) => {
                    Some(format!(
                        "impl function `{}` does not match the trait signature",
                        name.value
                    ))
                }
                Some(_) => None,
            }
        };
        if let Some(message) = message {
            diagnostics.push(Diagnostic::new(message, name.token.span));
        }
    }
    for expected in required {
        if !functions.contains_key(&expected.name) {
            diagnostics.push(Diagnostic::new(
                format!("impl is missing function `{}`", expected.name),
                header,
            ));
        }
    }
    functions
}

fn matches_signature(
    expected: &ResolvedSignature,
    actual: &FunctionSignature,
    ty: &ResolvedType,
) -> bool {
    let expected_return = expected.ret.substitute(ty).ty;
    expected.params.len() == actual.params.len()
        && (expected_return.contains_unknown()
            || actual.return_type.contains_unknown()
            || expected_return == actual.return_type)
        && expected
            .params
            .iter()
            .zip(&actual.params)
            .all(|(expected, actual)| {
                let expected = expected.substitute(ty);
                expected.ty.contains_unknown()
                    || actual.ty.contains_unknown()
                    || expected == *actual
            })
}

#[cfg(test)]
mod arithmetic_bounds_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::{InMemoryModuleSource, load_program};
    use crate::{lexer::Lexer, parser::Parser};

    fn registration_for(program: &Program, rules: type_names::NameRules) -> TypeImplFunctions {
        let constants = const_eval::ConstIndex::collect_name_conflicts(program, &mut Vec::new());
        let names = type_names::TypeNames::collect(program, &constants, rules);
        TypeImplFunctions::collect(program, &constants.type_impl_headers, &names.names)
    }

    fn registered_type_functions(program: &Program, rules: type_names::NameRules) -> TypeFunctions {
        let mut preparation = const_eval::prepare(program);
        let diagnostics = &mut preparation.diagnostics;
        let facts = &preparation.facts;
        if rules == type_names::NameRules::Concrete {
            let raw = collect_globals_with_constants(
                program,
                &facts.index,
                facts.array_lengths.clone(),
                diagnostics,
            );
            let (globals, _) = resolve_globals(program, &raw, &mut Default::default(), diagnostics);
            return globals.traits.type_functions;
        }
        let declarations = generic_types::collect_prepared(program, facts, diagnostics);
        let functions = generic_types::collect_function_declarations_with_constants(
            program,
            &declarations,
            &facts.index,
            diagnostics,
        );
        let instances = generic_types::instantiate(program, &declarations, diagnostics);
        generic_types::check_globals(program, &declarations, &instances, functions, diagnostics)
            .type_functions
    }

    fn parse_type_impls(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    #[test]
    fn invalid_type_impl_headers_and_self_copies_do_not_collect_type_uses() {
        for (source, written) in [
            ("impl [i32; MISSING] {}", "[i32; MISSING]"),
            (
                "impl [i32; MISSING] { fn f(x: &Self) { let y: Self = x; } }",
                "[i32; MISSING]",
            ),
            (
                "struct Box<T> {} impl Box<[i32; MISSING]> { fn f(x: Self) {} }",
                "Box<[i32; MISSING]>",
            ),
            ("struct Box<T> {} impl Box {}", "Box"),
            ("impl i32 {}", "i32"),
            ("impl (i32, bool) {}", "(i32, bool)"),
            ("impl Missing {}", "Missing"),
        ] {
            let program = parse_type_impls(source);
            let diagnostics = analyze_for_compilation(&program, None).err().unwrap();
            let start = source.rfind(written).unwrap();
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].span, Span::new(start, start + written.len()));
            assert_eq!(
                diagnostics[0].message,
                "type impl requires a non-generic struct or enum declared in the same module"
            );
        }
    }

    #[test]
    fn type_impls_reserve_the_first_name_even_with_a_bad_signature() {
        let program = parse_type_impls(
            "struct S {} enum E { Item } impl S { fn f(x: Missing) {} fn f(x: Self) {} }
             impl S { fn f(x: Self) {} } impl E { fn f(x: Self) {} }",
        );
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let (globals, _) =
            resolve_globals(&program, &raw, &mut Default::default(), &mut diagnostics);
        assert_eq!(
            globals.traits.type_functions.by_type[&ResolvedType::Struct(StructId(0))]["f"],
            FunctionId(0)
        );
        assert_eq!(
            globals.traits.type_functions.by_type[&ResolvedType::Enum(EnumId(0))]["f"],
            FunctionId(3)
        );
        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
        for (diagnostic, function) in diagnostics[1..].iter().zip(&program.functions[1..3]) {
            assert_eq!(diagnostic.message, "duplicate type function `f`");
            assert_eq!(diagnostic.span, function.name.token.span);
        }
    }

    #[test]
    fn both_global_resolvers_bind_the_first_source_function_to_its_merged_id() {
        use type_names::NameRules;

        let source = "
            import support;
            const P: i32 = 1;
            struct P {}
            impl P { fn rejected(p: Self) {} }
            struct S {}
            impl S { fn read(p: Missing) {} }
            impl S { fn read(p: Self) {} }";
        for (suffix, rules) in [
            ("", NameRules::Concrete),
            ("struct Template<T> {}", NameRules::Generic),
        ] {
            let mut sources = InMemoryModuleSource::new();
            sources.add_file("main.cyt", format!("{source} {suffix}"));
            sources.add_file(
                "support.cyt",
                "pub struct S {} impl S { pub fn read(p: Self) {} }",
            );
            let program = load_program("main.cyt", &sources).unwrap().program;
            let registrations = registration_for(&program, rules);
            let map = registered_type_functions(&program, rules);
            let mut expected = HashSet::new();
            for (index, function) in program.functions.iter().enumerate() {
                let source_id = function_source_id(function);
                let accepts = function.module != ModuleId(0)
                    || function.name.token.span.start == source.find("read(p: Missing)").unwrap();
                if accepts {
                    expected.insert(FunctionId(index));
                }
                assert_eq!(
                    registrations.registration(source_id),
                    accepts.then_some(FunctionId(index))
                );
            }
            assert_eq!(expected.len(), 2);
            assert_eq!(map.by_type.len(), 2);
            assert_eq!(
                map.by_type
                    .values()
                    .map(|members| members["read"])
                    .collect::<HashSet<_>>(),
                expected
            );
            let diagnostics = analyze_for_compilation(&program, None).err().unwrap();
            let definition = program
                .structs
                .iter()
                .find(|d| d.name.value == "P")
                .unwrap();
            let first = source.find("Missing").unwrap();
            let duplicate = source.find("read(p: Self)").unwrap();
            assert_eq!(
                diagnostics
                    .iter()
                    .map(|d| (d.message.as_str(), d.span))
                    .collect::<Vec<_>>(),
                [
                    (
                        "struct name `P` conflicts with constant name `P`",
                        definition.name.token.span
                    ),
                    (
                        "undefined type name `Missing`",
                        Span::new(first, first + "Missing".len())
                    ),
                    (
                        "duplicate type function `read`",
                        Span::new(duplicate, duplicate + "read".len())
                    ),
                ]
            );
        }
    }

    #[test]
    fn a_recovery_header_does_not_register_a_function() {
        let source = "struct P {} impl P { fn f(p: Self) { Self::f(p?)?; let = ; } }";
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        let recovery = parser.associated_path_recovery;
        let [header] = recovery.function_headers.as_slice() else {
            panic!("expected one recovered function header");
        };
        let source_id = SourceDeclarationId {
            module: ModuleId(0),
            name_span: header.name.token.span,
        };
        assert!(program.functions.is_empty());
        assert_eq!(
            registration_for(&program, type_names::NameRules::Concrete).registration(source_id),
            None
        );
    }

    #[test]
    fn enum_variant_collisions_apply_to_each_type_function_before_duplicates() {
        for suffix in ["", "struct Template<T> {}"] {
            let program = parse_type_impls(&format!(
                "enum E {{ V, Unused }}
                 impl E {{ fn V(e: Self) {{}} fn Unused(e: &Self) {{}} }}
                 impl E {{ fn V(e: Self) {{}} }}
                 trait Accept {{ fn V(e: Self); }}
                 impl Accept for E {{ fn V(e: Self) {{}} }} {suffix}"
            ));
            let [first, unused, duplicate, _] = program.functions.as_slice() else {
                panic!("expected three type functions and one trait function");
            };
            let errors = analyze_for_compilation(&program, None).err().unwrap();
            let collision = "type function `V` conflicts with variant of enum `E`";
            assert_eq!(
                errors
                    .iter()
                    .map(|d| (d.message.as_str(), d.span))
                    .collect::<Vec<_>>(),
                [
                    (collision, first.name.token.span),
                    (
                        "type function `Unused` conflicts with variant of enum `E`",
                        unused.name.token.span
                    ),
                    (collision, duplicate.name.token.span),
                    ("duplicate type function `V`", duplicate.name.token.span),
                ],
            );
        }
    }

    #[test]
    fn lookup_keeps_impls_with_conformance_or_placement_errors() {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            "import support; trait Score { fn score(); } impl Score for i32 {}
             impl support.Read for bool { fn read(value: Self) {} }",
        );
        sources.add_file("support.cyt", "pub trait Read { fn read(value: Self); }");
        let program = load_program("main.cyt", &sources).unwrap().program;
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let (globals, _) = resolve_globals(
            &program,
            &raw,
            &mut DeclarationTypes::default(),
            &mut diagnostics,
        );
        assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
        for (index, ty) in [primitive_type("i32").unwrap(), ResolvedType::Bool]
            .iter()
            .enumerate()
        {
            let definition = &program.impls[index];
            let trait_id = globals
                .resolve_trait_ref(definition.module, definition.trait_ref.as_ref().unwrap())
                .unwrap();
            let entry = globals
                .traits
                .lookup(trait_id, ty)
                .expect("the impl is registered");
            assert_eq!(entry.impl_id, ImplId(index));
            if index == 0 {
                assert!(!entry.functions.contains_key("score"));
            } else {
                assert_eq!(entry.functions.get("read"), Some(&FunctionId(0)));
            }
        }
    }
}
