use crate::ast::ModuleId;
use crate::diagnostic::Span;
use crate::io_format::spec::{Conversion, FormatKind, FormatPlan, Piece};
use crate::semantic::FixedSite;
use crate::types::{
    AllocLeaf, AllocOperation, AllocType, ArrayLeaf, ArrayType, BodyId, BodyOwner, CallTarget,
    FunctionId, ResolvedType, TypeDefinition,
};
use crate::validated::{FunctionDeclaration, IoLeaf, ValidatedProgram};
use std::collections::HashSet;

/// Runtime pieces needed by retained io leaves and UTF-8 borrows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IoRuntimeNeeds {
    pub signed_fmt: bool,
    pub unsigned_fmt: bool,
    pub bool_fmt: bool,
    pub f32_fmt: bool,
    pub f64_fmt: bool,
    pub char_fmt: bool,
    pub encode_utf8: bool,
    pub utf8_validate: bool,
    pub newline: bool,
    pub write_bytes: bool,
    pub flush: bool,
    pub format_core: bool,
    pub format_put: bool,
    pub format_pad: bool,
    pub format_stream: bool,
    pub format_int: bool,
    pub format_text: bool,
    pub format_char: bool,
    pub format_float: bool,
    pub read_byte: bool,
    pub peek_byte: bool,
    pub read: bool,
    pub read_line: bool,
    pub parse_digits: bool,
    pub parse_signed: bool,
    pub parse_unsigned: bool,
    pub parse_f32: bool,
    pub parse_f64: bool,
}

impl IoRuntimeNeeds {
    fn add(&mut self, leaf: IoLeaf) {
        match leaf {
            IoLeaf::Signed => self.signed_fmt = true,
            IoLeaf::Unsigned => self.unsigned_fmt = true,
            IoLeaf::F32 => self.f32_fmt = true,
            IoLeaf::F64 => self.f64_fmt = true,
            IoLeaf::Bool => self.bool_fmt = true,
            IoLeaf::Char => {
                self.char_fmt = true;
                self.encode_utf8 = true;
            }
            IoLeaf::Text => {}
            IoLeaf::Read | IoLeaf::ReadLine => {
                self.read_byte = true;
                self.peek_byte |= leaf == IoLeaf::ReadLine;
                self.read |= leaf == IoLeaf::Read;
                self.read_line |= leaf == IoLeaf::ReadLine;
                return;
            }
            IoLeaf::ParseSigned { .. } | IoLeaf::ParseUnsigned { .. } => {
                self.parse_digits = true;
                self.parse_signed |= matches!(leaf, IoLeaf::ParseSigned { .. });
                self.parse_unsigned |= matches!(leaf, IoLeaf::ParseUnsigned { .. });
                return;
            }
            IoLeaf::ParseF32 | IoLeaf::ParseF64 => {
                self.parse_f32 |= leaf == IoLeaf::ParseF32;
                self.parse_f64 |= leaf == IoLeaf::ParseF64;
                return;
            }
            IoLeaf::Bytes => self.utf8_validate = true,
            IoLeaf::Line => self.newline = true,
            // Explicit flush never writes, so it alone must not pull in the writer.
            IoLeaf::Flush => {
                self.flush = true;
                return;
            }
        }
        self.write_bytes = true;
    }

    fn add_format(&mut self, plan: &FormatPlan) {
        use Conversion::*;
        self.format_core = true;
        self.format_stream |= plan.kind == FormatKind::Print;
        self.write_bytes |= self.format_stream;
        self.format_put |= !plan.pieces.is_empty();
        for piece in &plan.pieces {
            let Piece::Convert { spec, .. } = piece else {
                continue;
            };
            self.format_pad = true;
            match spec.conversion {
                Decimal | Integer | Unsigned | Hex | UpperHex | Octal => self.format_int = true,
                Str => self.format_text = true,
                Char => {
                    self.format_char = true;
                    self.format_text = true;
                    self.encode_utf8 = true;
                }
                Fixed | UpperFixed | Exponent | UpperExponent | General | UpperGeneral => {
                    self.format_float = true
                }
            }
        }
    }

    pub fn needs_any(&self) -> bool {
        *self != Self::default()
    }
}

/// 残す本体と型が使う、同梱の `alloc` の型・操作・固定領域です。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AllocNeeds {
    pub(crate) types: Vec<AllocType>,
    pub(crate) leaves: Vec<AllocLeaf>,
    /// モジュールの読込順、ソース位置順に並ぶ、呼び出し位置ごとに1つの領域です。
    pub(crate) sites: Vec<FixedSite>,
}

impl AllocNeeds {
    fn collect(
        validated: &ValidatedProgram<'_>,
        functions: &[bool],
        keeps_type: impl Fn(&ResolvedType) -> bool,
        mut sites: Vec<FixedSite>,
    ) -> Self {
        sites.sort_by_key(|site| (site.module.0, site.source.start, site.source.end));
        sites.dedup();
        Self {
            types: validated
                .type_definitions()
                .iter()
                .filter_map(|definition| match definition {
                    TypeDefinition::Struct(id) if keeps_type(&ResolvedType::Struct(*id)) => {
                        validated.alloc_type(*id)
                    }
                    _ => None,
                })
                .collect(),
            leaves: (0..functions.len())
                .filter(|&index| functions[index])
                .filter_map(|index| validated.alloc_leaf(FunctionId(index)))
                .collect(),
            sites,
        }
    }

    pub(crate) fn uses(&self, leaf: AllocLeaf) -> bool {
        self.leaves.contains(&leaf)
    }

    /// どちらかの確保元でこの操作を使うかを返します。
    pub(crate) fn uses_operation(&self, operation: AllocOperation) -> bool {
        self.uses(AllocLeaf::Fixed(operation)) || self.uses(AllocLeaf::Heap(operation))
    }

    pub(crate) fn trap(&self) -> bool {
        self.leaves
            .iter()
            .any(|leaf| *leaf != AllocLeaf::HeapCreate)
    }

    pub(crate) fn heap_runtime(&self) -> bool {
        self.leaves
            .iter()
            .any(|leaf| matches!(leaf, AllocLeaf::Heap(_)))
    }

    pub(crate) fn empty_byte(&self) -> bool {
        self.uses_operation(AllocOperation::Alloc) || self.uses_operation(AllocOperation::Resize)
    }

    pub(crate) fn check_profile(&self, profile: crate::TargetProfile) {
        let heap = self.heap_runtime()
            || self.uses(AllocLeaf::HeapCreate)
            || self.types.contains(&AllocType::Heap);
        assert!(
            profile == crate::TargetProfile::Hosted || !heap,
            "internal error: the heap allocator remains in freestanding output"
        );
    }
}

/// 要素型1つについて、残す型と操作です。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ArrayElementNeeds {
    pub(crate) element: ResolvedType,
    /// `Array<T>` を使うか。`Source<T>` だけに到達することもある。
    pub(crate) array: bool,
    pub(crate) leaves: Vec<ArrayLeaf>,
}

impl ArrayElementNeeds {
    pub(crate) fn uses(&self, leaf: ArrayLeaf) -> bool {
        self.leaves.contains(&leaf)
    }

    /// 確保元を作らない要素型では、固定領域の側の処理だけを出力します。
    pub(crate) fn fixed_side(&self) -> bool {
        self.uses(ArrayLeaf::Fixed) || !self.uses(ArrayLeaf::Heap)
    }

    fn trap(&self) -> bool {
        self.leaves.iter().any(|leaf| match leaf {
            ArrayLeaf::Fixed | ArrayLeaf::Create | ArrayLeaf::Check | ArrayLeaf::Free => true,
            ArrayLeaf::Finish => self.fixed_side(),
            ArrayLeaf::Heap | ArrayLeaf::Resize | ArrayLeaf::Append | ArrayLeaf::Truncate => false,
        })
    }
}

/// 残す本体と型が使う、同梱の `array` の要素型・操作・固定領域です。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ArrayNeeds {
    pub(crate) elements: Vec<ArrayElementNeeds>,
    /// モジュールの読込順、ソース位置順、`Source<T>` の順に並ぶ。要素型は `owner` で決まる。
    pub(crate) sites: Vec<FixedSite>,
}

impl ArrayNeeds {
    fn collect(
        validated: &ValidatedProgram<'_>,
        functions: &[bool],
        keeps_type: impl Fn(&ResolvedType) -> bool,
        mut sites: Vec<FixedSite>,
    ) -> Self {
        sites.sort_by_key(|site| {
            let owner = site.owner.map(|id| id.0);
            (site.module.0, site.source.start, site.source.end, owner)
        });
        sites.dedup();
        let mut elements: Vec<ArrayElementNeeds> = Vec::new();
        for definition in validated.type_definitions() {
            let TypeDefinition::Struct(id) = definition else {
                continue;
            };
            let Some((kind, element)) = validated.array_type(*id) else {
                continue;
            };
            if !keeps_type(&ResolvedType::Struct(*id)) {
                continue;
            }
            let array = kind == ArrayType::Array;
            match elements.iter_mut().find(|needs| needs.element == *element) {
                Some(needs) => needs.array |= array,
                None => elements.push(ArrayElementNeeds {
                    element: element.clone(),
                    array,
                    leaves: Vec::new(),
                }),
            }
        }
        for index in (0..functions.len()).filter(|&index| functions[index]) {
            if let Some((leaf, element)) = validated.array_leaf(FunctionId(index)) {
                elements
                    .iter_mut()
                    .find(|needs| needs.element == *element)
                    .expect("a kept operation keeps the types of its signature")
                    .leaves
                    .push(leaf);
            }
        }
        Self { elements, sites }
    }

    pub(crate) fn trap(&self) -> bool {
        self.elements.iter().any(ArrayElementNeeds::trap)
    }

    pub(crate) fn check_profile(&self, profile: crate::TargetProfile) {
        assert!(
            profile == crate::TargetProfile::Hosted
                || !self
                    .elements
                    .iter()
                    .any(|needs| needs.uses(ArrayLeaf::Heap)),
            "internal error: the heap source of `array` remains in freestanding output"
        );
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct OwnedStringNeeds {
    pub uses_owned_string: bool,
    pub needs_view_helper: bool,
    pub needs_checked_next_char: bool,
}

impl OwnedStringNeeds {
    fn collect(
        validated: &ValidatedProgram<'_>,
        types: &[ResolvedType],
        bodies: &HashSet<BodyId>,
    ) -> Self {
        let uses_owned_string = validated
            .owned_string_type()
            .is_some_and(|id| types.contains(&ResolvedType::Struct(id)));
        if !uses_owned_string {
            return Self::default();
        }
        let needs_next_char = validated
            .body_uses(|model| model.foreach_sources().iter().map(|(site, ty)| (*site, ty)))
            .any(|((body, _), ty)| {
                bodies.contains(&body)
                    && (matches!(ty, ResolvedType::Str | ResolvedType::StrView)
                        || validated
                            .owned_string_type()
                            .is_some_and(|id| *ty == ResolvedType::Struct(id)))
            });
        Self {
            uses_owned_string,
            needs_view_helper: validated
                .body_uses(|body| body.owned_string_views().chain(body.owned_string_bytes()))
                .any(|((body, _), _)| bodies.contains(&body))
                || bodies.iter().any(|body| {
                    validated.body_analysis(*body).is_some_and(|facts| {
                        facts
                            .string_accesses
                            .iter()
                            .any(|(_, access)| *access == crate::types::StringAccess::Element)
                            || validated.body_semantics(*body).is_some_and(|model| {
                                model.foreach_sources().iter().any(|(_, ty)| {
                                    validated
                                        .owned_string_type()
                                        .is_some_and(|id| *ty == ResolvedType::Struct(id))
                                })
                            })
                            || !facts.string_substrings.is_empty()
                            || !facts.string_comparisons.is_empty()
                    })
                }),
            needs_checked_next_char: uses_owned_string && needs_next_char,
        }
    }
}

#[derive(Debug)]
pub struct KeepSet {
    /// Set for the inputs whose non-function declarations were never pruned. Functions are
    /// always selected from the roots, so only the type, extern and `str` queries consult it.
    keep_all_non_functions: bool,
    functions: Vec<bool>,
    bodies: HashSet<BodyId>,
    extern_canon: Vec<bool>,
    types: Vec<ResolvedType>,
    kept_ranges: Vec<Span>,
    uses_str: bool,
    pub(crate) needs_substring: bool,
    io_needs: IoRuntimeNeeds,
    alloc_needs: AllocNeeds,
    array_needs: ArrayNeeds,
    owned_string_needs: OwnedStringNeeds,
}

impl KeepSet {
    pub fn compute(validated: &ValidatedProgram<'_>) -> Self {
        Self::compute_for_entry(validated, Self::cli_keeps_all_non_functions(validated))
    }

    /// The CLI path keeps every non-function declaration of a plain single-file program.
    pub(crate) fn cli_keeps_all_non_functions(validated: &ValidatedProgram<'_>) -> bool {
        let program = validated.program();
        !validated.has_literal_bodies()
            && !validated.has_instances()
            && program.imports.is_empty()
            && program.impls.is_empty()
            && program.structs.iter().all(|s| s.type_parameters.is_empty())
            && program.enums.iter().all(|e| e.type_parameters.is_empty())
    }

    pub(crate) fn compute_for_entry(
        validated: &ValidatedProgram<'_>,
        keep_all_non_functions: bool,
    ) -> Self {
        let program = validated.program();
        let mut functions = vec![false; validated.function_count()];
        let mut extern_canon = vec![false; validated.function_count()];
        let mut worklist = Vec::new();
        for (id, function) in validated.defined_functions() {
            if !validated.is_instance(id)
                && !validated.is_impl(id)
                && (function.export.is_some() || validated.is_public_main(id))
            {
                functions[id.0] = true;
                worklist.push(id);
            }
        }
        for (id, function) in validated.extern_functions() {
            if function.module == ModuleId(0) {
                extern_canon[validated.canonical_function(id).0] = true;
            }
        }

        let mut io_needs = IoRuntimeNeeds::default();
        let mut fixed_sites = Vec::new();
        let mut needs_substring = false;
        let mut bodies = HashSet::new();
        let mut kept_ranges = Vec::new();
        let mut type_worklist = Vec::new();
        while let Some(id) = worklist.pop() {
            let FunctionDeclaration::Defined(function) = validated.function(id) else {
                unreachable!("only defined functions enter the worklist");
            };
            if validated.array_leaf(id).is_some() {
                // 仮の本体は出力しない。戻り値を捨てる呼び出しでも、署名の型は宣言に要る。
                let signature = validated.function_signature(id);
                type_worklist.push(signature.return_type.clone());
                type_worklist.extend(signature.params.iter().map(|param| param.ty.clone()));
                continue;
            }
            kept_ranges.push(Span::new(
                function.token.span.start,
                function.body.close.end,
            ));
            type_worklist.extend_from_slice(validated.used_types_of_id(id));
            let mut body_worklist = vec![BodyId::Function(BodyOwner::Concrete(id))];
            while let Some(body_id) = body_worklist.pop() {
                if !bodies.insert(body_id) {
                    continue;
                }
                let facts = validated
                    .body_analysis(body_id)
                    .expect("validated body has an analysis");
                io_needs.utf8_validate |= facts.validates_utf8;
                needs_substring |= facts.takes_substring;
                fixed_sites.extend(facts.fixed_sites.values().copied());
                type_worklist.extend(facts.used_types.iter().cloned());
                type_worklist.extend(facts.signature.iter().cloned());
                type_worklist.extend(facts.captures.iter().map(|capture| capture.ty.clone()));
                body_worklist.extend(facts.children.iter().map(|(_, child)| *child));
                for called in facts
                    .calls
                    .iter()
                    .filter(|(site, _)| !facts.in_fixed_capacity(*site))
                    .filter_map(|(_, target)| match target {
                        CallTarget::Direct(called) => Some(*called),
                        _ => None,
                    })
                    .chain(facts.callback_arguments.iter().map(|(_, target)| *target))
                {
                    match validated.function(called) {
                        FunctionDeclaration::Defined(_) if !functions[called.0] => {
                            functions[called.0] = true;
                            worklist.push(called);
                        }
                        FunctionDeclaration::Extern(_) => {
                            extern_canon[validated.canonical_function(called).0] = true;
                        }
                        FunctionDeclaration::Defined(_) => {}
                        FunctionDeclaration::Uninstantiated => {
                            unreachable!("calls use concrete ids")
                        }
                    }
                }
            }
        }

        for (id, _) in validated.extern_functions() {
            if extern_canon[id.0] {
                let signature = validated.function_signature(id);
                type_worklist.push(signature.return_type.clone());
                type_worklist.extend(signature.params.iter().map(|param| param.ty.clone()));
            }
        }
        type_worklist.extend(
            program
                .structs
                .iter()
                .enumerate()
                .filter(|(_, structure)| structure.module == ModuleId(0))
                .filter_map(|(index, _)| validated.singleton_struct_id(index))
                .map(ResolvedType::Struct),
        );
        type_worklist.extend(
            program
                .enums
                .iter()
                .enumerate()
                .filter(|(_, definition)| definition.module == ModuleId(0))
                .filter_map(|(index, _)| validated.singleton_enum_id(index))
                .map(ResolvedType::Enum),
        );
        let (types, uses_str) = used_type_closure(validated, type_worklist);
        let owned_string_needs = OwnedStringNeeds::collect(validated, &types, &bodies);
        for (index, _) in functions.iter().enumerate().filter(|(_, kept)| **kept) {
            if let Some(leaf) = validated.io_leaf(FunctionId(index)) {
                io_needs.add(leaf);
            } else if let Some(plan) = validated.format_plan(FunctionId(index)) {
                io_needs.add_format(plan);
            }
        }
        let keeps_type = |ty: &ResolvedType| keep_all_non_functions || types.contains(ty);
        let (alloc_sites, array_sites) = fixed_sites
            .into_iter()
            .partition(|site| site.owner.is_none());
        let alloc_needs = AllocNeeds::collect(validated, &functions, keeps_type, alloc_sites);
        let array_needs = ArrayNeeds::collect(validated, &functions, keeps_type, array_sites);
        Self {
            keep_all_non_functions,
            functions,
            bodies,
            extern_canon,
            types,
            kept_ranges,
            uses_str: uses_str || owned_string_needs.needs_view_helper,
            needs_substring,
            io_needs,
            alloc_needs,
            array_needs,
            owned_string_needs,
        }
    }

    #[cfg(test)]
    pub(crate) fn selected_for_test(
        functions: Vec<bool>,
        bodies: HashSet<BodyId>,
        kept_ranges: Vec<Span>,
    ) -> Self {
        Self {
            keep_all_non_functions: false,
            extern_canon: vec![false; functions.len()],
            functions,
            bodies,
            types: vec![],
            kept_ranges,
            uses_str: false,
            needs_substring: false,
            io_needs: Default::default(),
            alloc_needs: Default::default(),
            array_needs: Default::default(),
            owned_string_needs: Default::default(),
        }
    }

    pub(crate) fn nullable_opaque_returns(
        &self,
        validated: &ValidatedProgram<'_>,
    ) -> Vec<crate::semantic::NullableOpaqueReturn> {
        let mut returns = Vec::new();
        let mut bodies: Vec<_> = validated
            .defined_functions()
            .filter(|(id, _)| self.keeps_function(*id))
            .map(|(id, _)| BodyId::Function(crate::types::BodyOwner::Concrete(id)))
            .collect();
        while let Some(body) = bodies.pop() {
            let facts = validated
                .body_analysis(body)
                .expect("retained body has analysis");
            bodies.extend(
                facts
                    .children
                    .iter()
                    .map(|(_, child)| *child)
                    .filter(|child| self.keeps_body(*child)),
            );
            for (_, target) in &facts.calls {
                if let crate::types::CallTarget::Direct(id) = target
                    && let Some(result) = validated.nullable_opaque_return(*id)
                    && !returns.contains(&result)
                {
                    returns.push(result);
                }
            }
        }
        returns.sort_by_key(|result| result.option.0);
        returns
    }

    pub fn keeps_body(&self, id: BodyId) -> bool {
        !matches!(id.owner(), BodyOwner::Declaration(_)) && self.bodies.contains(&id)
    }

    pub fn keeps_function(&self, id: FunctionId) -> bool {
        self.functions.get(id.0).copied().unwrap_or(false)
    }

    pub fn keeps_extern(&self, canonical: FunctionId) -> bool {
        self.keep_all_non_functions || self.extern_canon[canonical.0]
    }

    pub fn keeps_type(&self, ty: &ResolvedType) -> bool {
        self.keep_all_non_functions || self.types.contains(ty)
    }

    pub(crate) fn keeps_function_site(&self, (function, _): (FunctionId, Span)) -> bool {
        self.keeps_function(function)
    }

    pub fn keeps_site(&self, site: Span) -> bool {
        self.kept_ranges
            .iter()
            .any(|range| range.start <= site.start && site.end <= range.end)
    }

    pub fn uses_str(&self) -> bool {
        self.keep_all_non_functions || self.uses_str
    }

    pub fn io_needs(&self) -> IoRuntimeNeeds {
        self.io_needs
    }

    pub(crate) fn owned_string_needs(&self) -> OwnedStringNeeds {
        self.owned_string_needs
    }

    pub(crate) fn alloc_needs(&self) -> &AllocNeeds {
        &self.alloc_needs
    }

    pub(crate) fn array_needs(&self) -> &ArrayNeeds {
        &self.array_needs
    }
}

fn used_type_closure(
    validated: &ValidatedProgram<'_>,
    mut worklist: Vec<ResolvedType>,
) -> (Vec<ResolvedType>, bool) {
    let mut types = Vec::new();
    let mut uses_str = false;
    while let Some(ty) = worklist.pop() {
        if types.contains(&ty) {
            continue;
        }
        match &ty {
            ResolvedType::OpaqueHandle(_) => {}
            ResolvedType::Struct(id) => {
                worklist.extend(
                    validated
                        .struct_fields(*id)
                        .iter()
                        .map(|field| field.ty.clone()),
                );
            }
            ResolvedType::Enum(id) => {
                worklist.extend(
                    validated
                        .enum_schema(*id)
                        .variants
                        .iter()
                        .flat_map(|variant| &variant.payload)
                        .map(|payload| payload.ty.clone()),
                );
            }
            ResolvedType::Tuple(elements) => worklist.extend(elements.iter().cloned()),
            ResolvedType::CCallback {
                parameters,
                return_type,
            } => {
                worklist.extend(
                    parameters
                        .iter()
                        .filter(|p| p.passing == crate::types::ParameterPassing::Value)
                        .map(|p| p.ty.clone()),
                );
                worklist.push((**return_type).clone());
                continue;
            }
            ResolvedType::Function {
                parameters,
                return_type,
            } => {
                worklist.extend(parameters.iter().cloned());
                worklist.push((**return_type).clone());
                continue;
            }
            ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
                worklist.push((**element).clone());
            }
            ResolvedType::Str | ResolvedType::StrView => {
                uses_str = true;
                continue;
            }
            _ => continue,
        }
        types.push(ty);
    }
    (types, uses_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Program;
    use crate::diagnostic::Span;
    use crate::modules::{InMemoryModuleSource, load_program};
    use crate::types::{FunctionId, IntWidth, ResolvedType, StructId};
    use crate::validated::validate_program;

    fn compute(files: &[(&str, &str)]) -> (Program, KeepSet) {
        let mut sources = InMemoryModuleSource::new();
        for &(path, source) in files {
            sources.add_file(path, source);
        }
        let mut loaded = load_program("root.cyt", &sources).expect("load must succeed");
        crate::trait_paths::rewrite(&mut loaded.program);
        let validated = validate_program(&loaded.program).expect("validation must succeed");
        let kept = KeepSet::compute(&validated);
        (loaded.program, kept)
    }

    fn function(program: &Program, name: &str) -> FunctionId {
        FunctionId(
            program
                .functions
                .iter()
                .position(|f| f.name.value == name)
                .unwrap(),
        )
    }

    fn struct_type(program: &Program, name: &str) -> ResolvedType {
        ResolvedType::Struct(StructId(
            program
                .structs
                .iter()
                .position(|s| s.name.value == name)
                .unwrap(),
        ))
    }

    #[test]
    fn callback_references_keep_only_targets_from_retained_bodies() {
        for call in [
            "",
            "lib.run();",
            "lib.generic::<i32>(1); lib.generic::<bool>(false);",
            "lib.literal();",
            "lib.generic_literal::<i32>(1); lib.generic_literal::<bool>(false);",
        ] {
            let root = format!("import lib; fn main() {{ {call} }}");
            let library = r#"
                #[repr(C)] pub struct Packet { value: f64 }
                struct Hidden { text: str }
                struct Unused { value: i32 }
                extern "C" fn install(handler: fn(Packet) -> c_int);
                #[callback] fn handler(packet: Packet) -> c_int { helper(); return 0 as c_int; }
                fn helper() { let hidden = Hidden { text: "kept" }; }
                #[callback] fn unused(packet: Packet) -> c_int { let dead = Unused { value: 0 }; return 0 as c_int; }
                pub fn run() { install(handler); }
                pub fn generic<T>(value: T) { install(handler); }
                fn invoke(f: fn() -> Unit) { f(); }
                pub fn literal() { invoke(fn() -> Unit { install(handler); }); }
                pub fn generic_literal<T>(value: T) { invoke(fn() -> Unit { install(handler); }); }
                fn pruned() { install(unused); }
            "#;
            let (program, kept) = compute(&[("root.cyt", &root), ("lib.cyt", library)]);
            for name in ["handler", "helper"] {
                assert_eq!(
                    kept.keeps_function(function(&program, name)),
                    !call.is_empty(),
                    "{call}: {name}"
                );
            }
            for name in ["unused", "pruned"] {
                assert!(
                    !kept.keeps_function(function(&program, name)),
                    "{call}: {name}"
                );
            }
            for name in ["Packet", "Hidden"] {
                assert_eq!(
                    kept.keeps_type(&struct_type(&program, name)),
                    !call.is_empty(),
                    "{call}: {name}"
                );
            }
            assert!(!kept.keeps_type(&struct_type(&program, "Unused")));
            assert_eq!(kept.uses_str(), !call.is_empty());
            let validated = validate_program(&program).unwrap();
            let mut retained_selections = 0;
            for (body, site, target) in validated.callback_arguments() {
                let facts = validated.body_analysis(body).unwrap();
                assert!(facts.calls.iter().all(|(span, _)| *span != site));
                if kept.keeps_body(body) {
                    assert_eq!(target, function(&program, "handler"));
                    retained_selections += 1;
                }
            }
            assert_eq!(
                retained_selections,
                if call.is_empty() {
                    0
                } else if call.contains("generic") {
                    2
                } else {
                    1
                }
            );
        }
    }

    #[test]
    fn impl_functions_in_a_single_module_are_kept_only_when_called() {
        let (program, kept) = compute(&[(
            "root.cyt",
            "trait Score { fn hit(); fn miss(); } \
             impl Score for i32 { fn hit() {} fn miss() {} } \
             fn main() { Score::<i32>::hit(); }",
        )]);
        assert!(kept.keeps_function(function(&program, "hit")));
        assert!(!kept.keeps_function(function(&program, "miss")));
    }

    #[test]
    fn unreachable_impl_functions_are_dropped_in_root_and_imported_modules() {
        let (program, kept) = compute(&[
            (
                "root.cyt",
                "import library; trait Local { fn root_impl(); } \
                 impl Local for i32 { fn root_impl() {} } fn main() {}",
            ),
            (
                "library.cyt",
                "trait Local { fn library_impl(); } impl Local for i32 { fn library_impl() {} }",
            ),
        ]);
        assert!(kept.keeps_function(function(&program, "main")));
        for name in ["root_impl", "library_impl"] {
            assert!(!kept.keeps_function(function(&program, name)), "{name}");
        }
    }

    #[test]
    fn roots_exports_and_reachable_cycles_are_kept_but_unreachable_cycles_are_not() {
        let (program, kept) = compute(&[
            (
                "root.cyt",
                "import lib; fn main() {} fn unused_root() {} pub fn public_root() {}",
            ),
            (
                "lib.cyt",
                r#"
                fn self_cycle() { self_cycle(); }
                fn mutual_a() { mutual_b(); }
                fn mutual_b() { mutual_a(); }
                pub fn unused_public() {}
                #[export] fn api() { reachable_a(); }
                fn reachable_a() { reachable_b(); }
                fn reachable_b() { reachable_a(); }
            "#,
            ),
        ]);
        for name in ["main", "api", "reachable_a", "reachable_b"] {
            assert!(kept.keeps_function(function(&program, name)), "{name}");
        }
        for name in [
            "unused_root",
            "public_root",
            "self_cycle",
            "mutual_a",
            "mutual_b",
            "unused_public",
        ] {
            assert!(!kept.keeps_function(function(&program, name)), "{name}");
        }
        assert!(!kept.uses_str());
    }

    #[test]
    fn calls_are_found_in_every_expression_position_even_when_not_executed() {
        for body in [
            "if false { lib.hit(); }",
            "if true {} else { lib.hit(); }",
            "if lib.hit() == 0 {}",
            "let b = false && lib.hit() == 0;",
            "let b = true || lib.hit() == 0;",
            "while false { lib.hit(); }",
            "while lib.hit() == 0 {}",
            "for (let i = lib.hit(); false; ) {}",
            "for (; lib.hit() == 0; ) {}",
            "let mut i = 0; for (; false; i = lib.hit()) {}",
            "for (; false; ) { lib.hit(); }",
            "consume(lib.hit());",
            "let a: [i32; 1] = [lib.hit()];",
            "let s = Boxed { value: lib.hit() };",
            "let e = Choice::Value(lib.hit());",
            "let a: [i32; 1] = [0]; let b = a[lib.hit()];",
            "let b = lib.array()[0];",
            "let b = lib.boxed().value;",
            "let b = lib.hit() as i64;",
            "let mut a = 0; a = lib.hit();",
            "let mut a: [i32; 1] = [0]; a[lib.hit()] = 1;",
            "let b = -lib.hit();",
            "let b = wrapping_add(lib.hit(), 1);",
            "return lib.hit();",
        ] {
            let root = format!(
                "import lib; struct Boxed {{ value: i32 }} enum Choice {{ Value(i32) }} fn consume(x: i32) {{}} fn main() -> i32 {{ {body} return 0; }}"
            );
            let (program, kept) = compute(&[
                ("root.cyt", &root),
                (
                    "lib.cyt",
                    "pub struct Item { value: i32 } pub fn hit() -> i32 { return 0; } pub fn array() -> [i32; 1] { return [hit()]; } pub fn boxed() -> Item { return Item { value: hit() }; } fn unused() {}",
                ),
            ]);
            assert!(kept.keeps_function(function(&program, "hit")), "{body}");
            assert!(!kept.keeps_function(function(&program, "unused")), "{body}");
        }
    }

    #[test]
    fn later_called_extern_keeps_only_its_canonical_group() {
        let (program, kept) = compute(&[
            (
                "root.cyt",
                "import first; import later; fn main() { later.run(); }",
            ),
            (
                "first.cyt",
                "extern \"C\" fn shared(x: i32) -> i32; extern \"C\" fn unused();",
            ),
            (
                "later.cyt",
                "extern \"C\" fn shared(x: i32) -> i32; pub fn run() { shared(1); }",
            ),
        ]);
        let validated = validate_program(&program).unwrap();
        let offset = program.functions.len();
        let shared: Vec<_> = program
            .extern_functions
            .iter()
            .enumerate()
            .filter(|(_, f)| f.name.value == "shared")
            .map(|(i, _)| FunctionId(offset + i))
            .collect();
        assert_eq!(shared.len(), 2);
        assert_eq!(validated.canonical_function(shared[1]), shared[0]);
        assert!(kept.keeps_extern(shared[0]));
        assert!(!kept.keeps_extern(shared[1]));
        assert!(!kept.keeps_function(shared[0]));
        let unused = program
            .extern_functions
            .iter()
            .position(|f| f.name.value == "unused")
            .unwrap();
        assert!(!kept.keeps_extern(FunctionId(offset + unused)));
    }

    #[test]
    fn root_extern_signatures_keep_parameter_return_and_nested_structs() {
        let (program, kept) = compute(&[
            (
                "root.cyt",
                "import lib; extern \"C\" fn consume(x: lib.Input) -> lib.Output; fn main() {}",
            ),
            (
                "lib.cyt",
                "#[repr(C)] pub struct Input { inner: Inner } #[repr(C)] pub struct Inner { value: i32 } #[repr(C)] pub struct Output { value: i32 } struct Unused { text: str }",
            ),
        ]);
        assert!(kept.keeps_extern(FunctionId(program.functions.len())));
        for name in ["Input", "Inner", "Output"] {
            assert!(kept.keeps_type(&struct_type(&program, name)), "{name}");
        }
        assert!(!kept.keeps_type(&struct_type(&program, "Unused")));
        assert!(!kept.uses_str());
    }

    #[test]
    fn root_struct_fields_close_over_nested_arrays_and_str() {
        let (program, kept) = compute(&[
            (
                "root.cyt",
                "import lib; struct Root { rows: [[lib.Item; 2]; 3] } fn main() {}",
            ),
            (
                "lib.cyt",
                "pub struct Item { text: str } struct Unused { value: i32 }",
            ),
        ]);
        let item = struct_type(&program, "Item");
        let row = ResolvedType::Array {
            element: Box::new(item.clone()),
            length: 2,
        };
        let rows = ResolvedType::Array {
            element: Box::new(row.clone()),
            length: 3,
        };
        for ty in [struct_type(&program, "Root"), item, row, rows] {
            assert!(kept.keeps_type(&ty), "{ty:?}");
        }
        assert!(kept.uses_str());
        assert!(!kept.keeps_type(&struct_type(&program, "Unused")));
    }

    #[test]
    fn inferred_binding_and_function_signature_types_are_kept_and_deduplicated() {
        let (program, kept) = compute(&[
            (
                "root.cyt",
                "import lib; fn main() { let value = lib.make(); let another = lib.make(); signature(lib.param()); } fn signature(x: lib.Param) -> lib.Result { return lib.Result { value: 0 }; }",
            ),
            (
                "lib.cyt",
                "pub struct Param { value: i32 } pub struct Result { value: i32 } pub struct Item { text: str } pub fn param() -> Param { return Param { value: 0 }; } pub fn make() -> [[Item; 1]; 2] { return [[Item { text: \"a\" }], [Item { text: \"b\" }]]; } struct Unused {} fn dead() { let u = Unused {}; }",
            ),
        ]);
        let item = struct_type(&program, "Item");
        let row = ResolvedType::Array {
            element: Box::new(item.clone()),
            length: 1,
        };
        let rows = ResolvedType::Array {
            element: Box::new(row.clone()),
            length: 2,
        };
        let expected = [
            struct_type(&program, "Param"),
            struct_type(&program, "Result"),
            item,
            row,
            rows,
        ];
        for ty in &expected {
            assert!(kept.keeps_type(ty), "{ty:?}");
        }
        assert!(kept.uses_str());
        assert!(!kept.keeps_type(&struct_type(&program, "Unused")));
        assert_eq!(kept.types.len(), expected.len());
    }

    #[test]
    fn string_literals_in_kept_bodies_are_used() {
        let (_, kept) = compute(&[
            (
                "root.cyt",
                "import empty; fn main() { let text = \"hello\"; }",
            ),
            ("empty.cyt", ""),
        ]);
        assert!(kept.uses_str());
        assert!(!kept.keeps_type(&ResolvedType::Str));
    }

    #[test]
    fn site_selection_uses_whole_function_extent_and_full_containment() {
        let (program, kept) = compute(&[
            ("root.cyt", "import lib; fn main() { lib.live(); }"),
            ("lib.cyt", "pub fn live() {} fn dead() {}"),
        ]);
        for name in ["main", "live", "dead"] {
            let f = &program.functions[function(&program, name).0];
            let extent = Span::new(f.token.span.start, f.body.close.end);
            let expected = name != "dead";
            assert_eq!(kept.keeps_site(extent), expected);
            assert_eq!(kept.keeps_site(f.name.token.span), expected);
            assert_eq!(kept.keeps_site(f.body.close), expected);
            assert!(!kept.keeps_site(Span::new(extent.start - 1, extent.end)));
            assert!(!kept.keeps_site(Span::new(extent.start, extent.end + 1)));
        }
        assert!(!kept.keeps_site(program.imports[0].name.token.span));
    }

    #[test]
    fn importing_an_empty_module_still_selects() {
        let (program, kept) = compute(&[
            ("root.cyt", "import empty; fn main() {}"),
            ("empty.cyt", ""),
        ]);
        assert!(!kept.keep_all_non_functions);
        assert!(kept.keeps_function(function(&program, "main")));
        assert!(!kept.uses_str());
        assert!(!kept.keeps_type(&ResolvedType::Int {
            width: IntWidth::W32,
            signed: true
        }));
    }

    fn io_needs(files: &[(&str, &str)]) -> IoRuntimeNeeds {
        let mut sources = InMemoryModuleSource::new();
        for &(path, source) in files {
            sources.add_file(path, source);
        }
        let loaded = crate::modules::load_program_with_test_io(
            "root.cyt",
            &sources,
            crate::TargetProfile::Hosted,
            include_str!("stdlib/io.cyt"),
        )
        .expect("load must succeed");
        let (_, kept) = crate::inspect_test_io(&loaded).expect("validation must succeed");
        kept.io_needs()
    }

    #[test]
    fn format_sections_follow_only_retained_plans() {
        let needs = |body: &str| {
            let mut files = InMemoryModuleSource::new();
            files.add_file(
                "root.cyt",
                format!("import io; import other; fn main() {{ {body} }}"),
            );
            files.add_file(
                "other.cyt",
                r#"import io; pub fn unused() { io.printf("%s", "x"); }"#,
            );
            let (mut loaded, std) = crate::iterator_syntax::resolve_modules(
                "root.cyt",
                &files,
                crate::TargetProfile::Hosted,
            )
            .unwrap();
            let validated = crate::validated::analyze_loaded(&mut loaded, std).unwrap();
            KeepSet::compute(&validated).io_needs()
        };
        let core = IoRuntimeNeeds {
            format_core: true,
            ..Default::default()
        };
        let print = IoRuntimeNeeds {
            format_stream: true,
            write_bytes: true,
            ..core
        };
        let conversion = IoRuntimeNeeds {
            format_put: true,
            format_pad: true,
            ..print
        };
        assert_eq!(needs(""), IoRuntimeNeeds::default());
        assert_eq!(needs(r#"io.printf("");"#), print);
        assert_eq!(
            needs(r#"io.printf("%%");"#),
            IoRuntimeNeeds {
                format_put: true,
                ..print
            }
        );
        assert_eq!(
            needs(r#"io.printf("%d", 1);"#),
            IoRuntimeNeeds {
                format_int: true,
                ..conversion
            }
        );
        assert_eq!(
            needs(r#"io.printf("%s", "x");"#),
            IoRuntimeNeeds {
                format_text: true,
                ..conversion
            }
        );
        assert_eq!(
            needs(r#"io.printf("%c", 'a');"#),
            IoRuntimeNeeds {
                format_char: true,
                format_text: true,
                encode_utf8: true,
                ..conversion
            }
        );
        assert_eq!(
            needs(r#"io.printf("%f", 1.0);"#),
            IoRuntimeNeeds {
                format_float: true,
                ..conversion
            }
        );
        let buffer = "let mut b: [u8; 1] = [0];";
        assert_eq!(
            needs(&format!(r#"{buffer} io.sprintf(&mut b[0..1], "");"#)),
            core
        );
        assert_eq!(
            needs(&format!(r#"{buffer} io.sprintf(&mut b[0..1], "%x", 1u8);"#)),
            IoRuntimeNeeds {
                format_put: true,
                format_pad: true,
                format_int: true,
                ..core
            }
        );
    }

    #[test]
    fn io_needs_close_each_leaf_over_its_runtime_pieces() {
        let write = IoRuntimeNeeds {
            write_bytes: true,
            ..IoRuntimeNeeds::default()
        };
        for (body, expected) in [
            (
                "io.print(42);",
                IoRuntimeNeeds {
                    signed_fmt: true,
                    ..write
                },
            ),
            (
                "io.print(42 as u64);",
                IoRuntimeNeeds {
                    unsigned_fmt: true,
                    ..write
                },
            ),
            (
                "io.print(true);",
                IoRuntimeNeeds {
                    bool_fmt: true,
                    ..write
                },
            ),
            ("io.print(\"hi\");", write),
            (
                "let buf: [u8; 1] = [1]; io.print_bytes(&buf);",
                IoRuntimeNeeds {
                    utf8_validate: true,
                    ..write
                },
            ),
            (
                "io.println();",
                IoRuntimeNeeds {
                    newline: true,
                    ..write
                },
            ),
            (
                "io.flush();",
                IoRuntimeNeeds {
                    flush: true,
                    ..IoRuntimeNeeds::default()
                },
            ),
        ] {
            let root = format!("import io; fn main() -> i32 {{ {body} return 0; }}");
            let needs = io_needs(&[("root.cyt", &root)]);
            assert_eq!(needs, expected, "{body}");
            assert!(needs.needs_any(), "{body}");
        }
    }

    #[test]
    fn io_needs_ignore_unused_imports_and_unreached_functions() {
        for files in [
            &[("root.cyt", "import io; fn main() {}")][..],
            &[
                ("root.cyt", "import io; import lib; fn main() {}"),
                (
                    "lib.cyt",
                    "import io; fn dead() { io.print(1); io.flush(); } pub fn unused() { dead(); }",
                ),
            ][..],
        ] {
            assert!(!io_needs(files).needs_any(), "{files:?}");
        }
    }

    #[test]
    fn io_needs_follow_private_functions_across_modules() {
        let needs = io_needs(&[
            ("root.cyt", "import lib; fn main() { lib.run(); }"),
            (
                "lib.cyt",
                "import io; fn hidden() { io.eprintln_with(io.Newline::Lf()); } pub fn run() { hidden(); }",
            ),
        ]);
        assert_eq!(
            needs,
            IoRuntimeNeeds {
                newline: true,
                write_bytes: true,
                ..IoRuntimeNeeds::default()
            }
        );
    }

    // Query split: keeps_function, keeps_body, keeps_function_site, keeps_site, io_needs and
    // nullable_opaque_returns answer from the kept functions. keeps_type, keeps_extern and
    // uses_str answer true when `keep_all_non_functions` is set, else from the selection.
    fn compute_with_flag(
        files: &[(&str, &str)],
        keep_all_non_functions: bool,
    ) -> (Program, KeepSet) {
        let mut sources = InMemoryModuleSource::new();
        for &(path, source) in files {
            sources.add_file(path, source);
        }
        let mut loaded = load_program("root.cyt", &sources).expect("load must succeed");
        crate::trait_paths::rewrite(&mut loaded.program);
        let validated = validate_program(&loaded.program).expect("validation must succeed");
        let kept = KeepSet::compute_for_entry(&validated, keep_all_non_functions);
        (loaded.program, kept)
    }

    #[test]
    fn single_file_roots_are_exports_and_main_only() {
        let (program, kept) = compute(&[(
            "root.cyt",
            "fn main() { reached(); } fn reached() {} fn unused() {} #[export] fn api() {} \
             fn self_cycle() { self_cycle(); } fn mutual_a() { mutual_b(); } fn mutual_b() { mutual_a(); }",
        )]);
        for name in ["main", "reached", "api"] {
            assert!(kept.keeps_function(function(&program, name)), "{name}");
        }
        for name in ["unused", "self_cycle", "mutual_a", "mutual_b"] {
            assert!(!kept.keeps_function(function(&program, name)), "{name}");
        }
        assert!(!kept.keeps_function(FunctionId(100)));
        assert!(!kept.keeps_site(Span::new(100, 200)));
        assert!(!kept.io_needs().needs_any());
        assert!(!kept.keeps_body(BodyId::Literal {
            owner: BodyOwner::Concrete(FunctionId(0)),
            site: Span::new(0, 1),
        }));
        assert!(!kept.keeps_body(BodyId::Function(BodyOwner::Declaration(FunctionId(0)))));
    }

    #[test]
    fn literal_bodies_and_callbacks_reach_their_targets_without_imports() {
        let (program, kept) = compute(&[(
            "root.cyt",
            "extern \"C\" fn install(cb: fn() -> Unit); \
             #[callback] fn handler() {} #[callback] fn unused_handler() {} \
             fn from_literal() {} fn unused() { install(unused_handler); } \
             fn main() { install(handler); let f = fn() -> Unit { from_literal(); }; f(); }",
        )]);
        for name in ["main", "handler", "from_literal"] {
            assert!(kept.keeps_function(function(&program, name)), "{name}");
        }
        for name in ["unused", "unused_handler"] {
            assert!(!kept.keeps_function(function(&program, name)), "{name}");
        }
    }

    #[test]
    fn no_exports_and_no_main_keep_no_function() {
        let (program, kept) =
            compute(&[("root.cyt", "fn unused() {} pub fn other() { unused(); }")]);
        assert!(kept.functions.iter().all(|kept| !kept));
        assert!(kept.bodies.is_empty());
        assert!(!kept.keeps_function(function(&program, "unused")));
    }

    #[test]
    fn flag_keeps_all_non_function_declarations_but_not_functions() {
        let files = [
            ("root.cyt", "import lib; fn main() {}"),
            (
                "lib.cyt",
                "extern \"C\" type spare; extern \"C\" fn missing(); \
                 pub struct Plain { text: str } fn unused() {}",
            ),
        ];
        let (program, flagged) = compute_with_flag(&files, true);
        let (_, selected) = compute_with_flag(&files, false);
        let plain = struct_type(&program, "Plain");
        let spare = ResolvedType::OpaqueHandle(crate::types::OpaqueTypeId(0));
        let missing = FunctionId(program.functions.len());
        assert!(flagged.keeps_type(&plain));
        assert!(flagged.keeps_type(&spare));
        assert!(flagged.keeps_extern(missing));
        assert!(flagged.uses_str());
        assert!(!selected.keeps_type(&plain));
        assert!(!selected.keeps_type(&spare));
        assert!(!selected.keeps_extern(missing));
        assert!(!selected.uses_str());
        for kept in [&flagged, &selected] {
            assert!(kept.keeps_function(function(&program, "main")));
            assert!(!kept.keeps_function(function(&program, "unused")));
        }
    }
}
