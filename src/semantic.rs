//! 意味解析の各 pass を実装します。
//!
//! 現在は pass 1 の global 宣言収集、pass 2 の型解決、pass 4 の本体走査を持ちます。
//! この段階で判断できる予約名・型名との衝突・未対応の関数シグネチャも診断します。
//!
//! 2つの pass を分けてあるのは、型解決に必要なのがstructとenumの**名前表だけ**だからです。収集が
//! 解決済みシグネチャを返す形にすると、その解決が収集自身を必要として循環します。

use std::collections::{HashMap, HashSet};

// 型の規則は走査から切り出して置きます。走査そのものは本ファイルが持ちます。
mod allocator;
mod array_repeat;
#[cfg(test)]
mod array_repeat_tests;
#[cfg(test)]
mod enum_constructor_tests;
mod owned_array;
mod owned_string;
pub(crate) use allocator::FixedSite;
pub(crate) mod associated_paths;
mod bodies;
mod c_callbacks;
mod closure_typing;
mod closures;
pub(crate) mod const_eval;
mod evaluation;
pub(crate) mod extern_buffers;
#[cfg(test)]
mod generic_slices_tests;
mod generic_types;
mod io;
pub use io::IoLeaf;
mod iterator_for;
pub(crate) use iterator_for::{SourceClassification, classify_provisional_sources};
mod borrow_text;
#[cfg(test)]
mod borrow_text_tests;
mod moves;
#[cfg(test)]
mod mutable_array_slices;
mod patterns;
mod range_foreach;
#[cfg(test)]
mod readonly_array_slices;
mod references;
mod returns;
mod scopes;
#[cfg(test)]
mod subslices;
mod tagged_unions;
mod traits;
mod type_names;
mod typing;
mod value_if;

#[cfg(test)]
mod value_if_tests;

#[cfg(test)]
mod method_tests;

#[cfg(test)]
mod result_errdefer_tests;

use crate::ast::{
    BlockStatement, DeferBody, DeferCondition, Expression, FunctionOwner, Identifier, ModuleId,
    Mutability, Parameter, Pattern, Program, Statement, StructDef,
};
use crate::checked_operations::CheckedOperations;
use crate::creserved::{
    NamePosition, PORTABLE_EXTERNAL_IDENTIFIER_CHARS, RejectedKind, classify_rejected, is_remapped,
};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::{
    ArithmeticPlan, ArrayAssignPlan, ArrayLiteralValuePlan, BitwisePlan, BoundsSite, CIntKind,
    CallResultPlan, CastPlan, ConstructorSite, EnumId, EnumSchema, EvaluationPlan,
    EvaluationPlanKind, EvaluationTempRequest, FloatEmission, FloatPlan, FloatWidth, FunctionId,
    IntWidth, IntegerEmission, NamedTypeId, ParameterPassing, ParameterType, PropagationEnum,
    PropagationFailure, ReferenceAccess, ReferenceArgument, ReferenceParameterUse, RepeatPlan,
    ResolvedStructField, ResolvedType, SaturatingPlan, StandardPropagation, StandardResult,
    StructId, StructSchema, TypeDefinition, TypeSyntax, WrappingPlan,
};
pub(crate) use bodies::dependency_expressions;
pub(crate) use evaluation::{body_expressions, body_foreach_loops, body_text_borrows};
use extern_buffers::ExternCLayout;
use scopes::{BindingId, BindingKind, BindingOrigin, ScopeStack};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum FunctionAbi {
    External,
    Exported,
    Callback,
}

impl FunctionAbi {
    fn of_definition(function: &crate::ast::FunctionDef) -> Option<Self> {
        function
            .export
            .map(|_| Self::Exported)
            .or_else(|| function.callback.map(|_| Self::Callback))
    }

    fn label(self) -> &'static str {
        match self {
            Self::External => "external",
            Self::Exported => "exported",
            Self::Callback => "callback",
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
pub(crate) struct RawGlobalIndex {
    extern_layouts: HashMap<FunctionId, ExternCLayout>,
    opaque: type_names::OpaqueNames,
    type_impl_headers: traits::TypeImplHeaders,
    type_names: HashMap<(ModuleId, String), generic_types::NamedTypeDeclId>,
    array_lengths: std::sync::Arc<const_eval::ArrayLengths>,
    enum_definitions: Vec<crate::ast::EnumDef>,
    rejected_enum_names: Vec<(ModuleId, String)>,
    struct_names: Vec<((ModuleId, String), StructId)>,
    /// `struct_names` と同じ添字で並ぶ、構造体名の位置。解決済みスキーマの診断に使う。
    struct_name_spans: Vec<Span>,
    struct_fields: Vec<Vec<(Identifier, TypeSyntax)>>,
    /// `struct_names` と同じ添字で並ぶ `#[repr(C)]` 属性の位置。
    struct_repr_c: Vec<Option<Span>>,
    struct_public: Vec<bool>,
    /// 宣言時点で拒否した名前。索引には載せないが、参照位置で未定義として
    /// 二重に報告しないために覚えておく。
    rejected_struct_names: Vec<(ModuleId, String)>,
    rejected_function_names: Vec<(ModuleId, String)>,
    /// 索引へ載せなかった構造体宣言が書いたフィールド型。名前解決には使わないが、
    /// 型位置の誤りは名前の誤りとは独立しているので、解決して診断する。
    unindexed_field_types: Vec<(ModuleId, TypeSyntax)>,
    /// 受理した名前だけを載せる。参照の引き当てに使う。
    function_names: Vec<((ModuleId, String), FunctionId)>,
    /// `raw_signatures` と同じ添字で並ぶ関数名の位置。戻り値型の鍵に使う。
    function_name_spans: Vec<Span>,
    raw_signatures: Vec<RawSignature>,
    trait_names: traits::TraitNames,
    imports: Vec<crate::ast::Import>,
}

#[derive(Debug, PartialEq, Clone)]
pub(crate) struct RawSignature {
    module: ModuleId,
    params: Vec<(Pattern, TypeSyntax)>,
    callback_data: Vec<Option<crate::ast::CallbackData>>,
    /// 対応の誤りを診断済みの長さの仮引数か。型の誤りは重ねて診断しません。
    rejected_lengths: Vec<bool>,
    return_type: Option<TypeSyntax>,
    abi_kind: Option<FunctionAbi>,
    is_public: bool,
    is_type_function: bool,
    type_parameters: Vec<Identifier>,
}

impl RawSignature {
    fn checks_public_types(&self) -> bool {
        self.is_public && (self.module != ModuleId(0) || self.is_type_function)
    }
}

/// global 宣言の名前と生の型構文を収集します。
///
/// この pass は関数本体へ入らず、型解決も行いません。重複宣言の2件目と、予約名・型名衝突で
/// 拒否した宣言は索引から捨てます。捨てた名前は別に覚えておき、参照位置で未定義として
/// 二重に報告しないようにします。索引へ残すと、呼び出し位置で引数個数まで検査されて
/// 1つの誤りに2件目の診断が付きます。
///
/// 仮引数は名前が無効でも索引へ残します。ソース上のarityは名前の妥当性と無関係だからです。
/// 未対応の配列シグネチャも生の型構文を索引へ残し、診断だけを加えます。
#[cfg(test)]
fn collect_globals(program: &Program, diagnostics: &mut Vec<Diagnostic>) -> RawGlobalIndex {
    let index = const_eval::ConstIndex::for_program(program);
    collect_globals_with_constants(program, &index, Default::default(), diagnostics)
}

fn collect_globals_with_constants(
    program: &Program,
    constants: &const_eval::ConstIndex,
    array_lengths: std::sync::Arc<const_eval::ArrayLengths>,
    diagnostics: &mut Vec<Diagnostic>,
) -> RawGlobalIndex {
    use type_names::{NameRules, NameStatus, TypeNames};

    let type_names = TypeNames::collect(program, constants, NameRules::Concrete);
    let mut struct_names = Vec::new();
    let mut struct_name_spans = Vec::new();
    let mut struct_public = Vec::new();
    let mut rejected_struct_names = Vec::new();
    let mut unindexed_field_types = Vec::new();
    let mut struct_fields = Vec::new();
    let mut struct_repr_c = Vec::new();
    for (definition, name) in program.structs.iter().zip(type_names.structs) {
        diagnostics.extend(name.diagnostics);
        let (fields, duplicate_field_types) = collect_unique_fields(definition, diagnostics);
        if name.status == NameStatus::ConstantConflict {
            unindexed_field_types.extend(fields.into_iter().map(|(_, ty)| (definition.module, ty)));
            unindexed_field_types.extend(
                duplicate_field_types
                    .into_iter()
                    .map(|ty| (definition.module, ty)),
            );
            rejected_struct_names.push((definition.module, definition.name.value.clone()));
            continue;
        }
        unindexed_field_types.extend(
            duplicate_field_types
                .into_iter()
                .map(|syntax| (definition.module, syntax)),
        );
        if name.status == NameStatus::Accepted {
            let id = StructId(struct_names.len());
            struct_names.push(((definition.module, definition.name.value.clone()), id));
            struct_name_spans.push(definition.name.token.span);
            struct_fields.push(fields);
            struct_repr_c.push(definition.repr_c);
            struct_public.push(definition.public.is_some());
        } else {
            unindexed_field_types.extend(
                fields
                    .into_iter()
                    .map(|(_, syntax)| (definition.module, syntax)),
            );
            if name.status == NameStatus::Rejected
                && !rejected_struct_names
                    .iter()
                    .any(|(m, n)| *m == definition.module && n == &definition.name.value)
            {
                // 名前の集合として使うだけなので、同名を重ねて持たない
                rejected_struct_names.push((definition.module, definition.name.value.clone()));
            }
        }
    }

    let (enum_definitions, rejected_enum_names) = tagged_unions::collect_enums(
        program,
        type_names.enums,
        &mut unindexed_field_types,
        diagnostics,
    );

    // 関数や仮引数より後に書かれた構造体も衝突検査の対象にするため、構造体名表を
    // 完成させてから関数を走査する。
    let RawFunctions {
        function_names,
        function_name_spans,
        raw_signatures,
        extern_layouts,
        rejected_function_names,
        trait_names,
        ..
    } = collect_functions_with_constants(
        program,
        struct_names
            .iter()
            .map(|((module, name), _)| (*module, name.as_str()))
            .chain(
                type_names
                    .opaque
                    .names
                    .keys()
                    .map(|(module, name)| (*module, name.as_str())),
            ),
        enum_definitions
            .iter()
            .map(|definition| (definition.module, definition.name.value.as_str())),
        constants,
        diagnostics,
    );

    diagnostics.extend(type_names.opaque.diagnostics.clone());
    RawGlobalIndex {
        extern_layouts,
        opaque: type_names.opaque,
        type_impl_headers: constants.type_impl_headers.clone(),
        type_names: type_names.names,
        array_lengths,
        enum_definitions,
        rejected_enum_names,
        struct_names,
        struct_name_spans,
        struct_fields,
        struct_repr_c,
        struct_public,
        rejected_struct_names,
        rejected_function_names,
        unindexed_field_types,
        function_names,
        function_name_spans,
        raw_signatures,
        trait_names,
        imports: program.imports.clone(),
    }
}

#[derive(Debug, PartialEq, Clone, Default)]
struct RawFunctions {
    extern_layouts: HashMap<FunctionId, ExternCLayout>,
    function_names: Vec<((ModuleId, String), FunctionId)>,
    function_name_spans: Vec<Span>,
    raw_signatures: Vec<RawSignature>,
    rejected_function_names: Vec<(ModuleId, String)>,
    trait_names: traits::TraitNames,
}

fn collect_functions_with_constants<'a>(
    program: &Program,
    struct_names: impl IntoIterator<Item = (ModuleId, &'a str)>,
    enum_names: impl IntoIterator<Item = (ModuleId, &'a str)>,
    constants: &const_eval::ConstIndex,
    diagnostics: &mut Vec<Diagnostic>,
) -> RawFunctions {
    let mut module_imports: std::collections::BTreeMap<ModuleId, HashSet<&str>> =
        std::collections::BTreeMap::new();
    for import in program
        .imports
        .iter()
        .filter(|i| !constants.rejects(i.name.token.span))
    {
        module_imports
            .entry(import.module)
            .or_default()
            .insert(import.name.value.as_str());
    }
    for imports in module_imports.values_mut() {
        imports.insert(crate::parser::IMPLICIT_STD_MODULE);
    }
    let empty_import_set = HashSet::from([crate::parser::IMPLICIT_STD_MODULE]);
    let enum_names: HashSet<_> = enum_names.into_iter().collect();
    let mut rejected_function_names = Vec::new();
    let mut module_struct_names: std::collections::BTreeMap<ModuleId, HashSet<&str>> =
        std::collections::BTreeMap::new();
    for (module, name) in struct_names {
        module_struct_names.entry(module).or_default().insert(name);
    }
    let empty_struct_set = HashSet::new();

    let mut function_names = Vec::new();
    let mut function_name_spans = Vec::new();
    let mut raw_signatures = Vec::new();
    let mut extern_layouts = HashMap::new();
    let mut seen_functions = HashSet::new();

    c_callbacks::check_definitions(program, diagnostics);

    let functions = program
        .functions
        .iter()
        .map(|f| {
            (
                f.module,
                f.owner,
                &f.name,
                f.declared_parameters(),
                &f.return_type,
                FunctionAbi::of_definition(f),
                f.public.is_some(),
                f.type_parameters.as_slice(),
            )
        })
        .chain(program.extern_functions.iter().map(|f| {
            (
                f.module,
                FunctionOwner::TopLevel,
                &f.name,
                f.params.as_slice(),
                &f.return_type,
                Some(FunctionAbi::External),
                false,
                &[][..],
            )
        }));
    for (module, owner, name, parameters, return_type, abi_kind, is_public, type_parameters) in
        functions
    {
        let struct_name_set = module_struct_names
            .get(&module)
            .unwrap_or(&empty_struct_set);
        let import_names = module_imports.get(&module).unwrap_or(&empty_import_set);
        let id = FunctionId(raw_signatures.len());
        if owner == FunctionOwner::TopLevel {
            let rejected = constants.rejects(name.token.span);
            let is_unique = rejected || seen_functions.insert((module, name.value.as_str()));
            let mut is_allowed = !rejected
                && validate_declaration_name(
                    name,
                    "function",
                    struct_name_set,
                    is_unique,
                    diagnostics,
                );
            if is_allowed && enum_names.contains(&(module, name.value.as_str())) {
                diagnostics.push(Diagnostic::new(
                    format!(
                        "function name `{}` conflicts with enum name `{}`",
                        name.value, name.value
                    ),
                    name.token.span,
                ));
                is_allowed = false;
            }
            if !rejected && module != ModuleId(0) && name.value == "main" {
                diagnostics.push(Diagnostic::new(
                    "function `main` cannot be declared in a non-root module".to_string(),
                    name.token.span,
                ));
                is_allowed = false;
            } else if !rejected && abi_kind == Some(FunctionAbi::Exported) && name.value == "main" {
                diagnostics.push(Diagnostic::new(
                    "exported functions cannot be the application entry `main`".to_string(),
                    name.token.span,
                ));
                is_allowed = false;
            }
            if !rejected && import_names.contains(name.value.as_str()) {
                diagnostics.push(Diagnostic::new(
                    format!(
                        "function name `{}` conflicts with imported module `{}`",
                        name.value, name.value
                    ),
                    name.token.span,
                ));
                is_allowed = false;
            }
            if !type_parameters.is_empty() {
                is_allowed &= generic_types::check_function_parameters(
                    name,
                    type_parameters,
                    module,
                    import_names,
                    abi_kind,
                    diagnostics,
                );
            }
            if let Some(kind) = abi_kind.filter(|kind| {
                *kind != FunctionAbi::Callback && is_allowed && type_parameters.is_empty()
            }) {
                is_allowed = validate_fixed_name(name, kind, module, program, diagnostics);
            }
            if !is_unique {
                report_duplicate(diagnostics, "function", &name.value, name.token.span);
            }

            // 拒否した名前を索引へ載せると、呼び出し位置で2件目の診断が付く。
            if is_unique && is_allowed {
                function_names.push(((module, name.value.clone()), id));
            } else if !is_allowed
                && !rejected_function_names
                    .iter()
                    .any(|(m, n)| *m == module && n == &name.value)
            {
                rejected_function_names.push((module, name.value.clone()));
            }
        } else {
            validate_declaration_name(name, "function", &empty_struct_set, true, diagnostics);
        }

        let params = collect_params(parameters, struct_name_set, import_names, diagnostics);
        let abi_kind = abi_kind.filter(|_| type_parameters.is_empty());
        let split = extern_buffers::split_extern_parameters(parameters, abi_kind, diagnostics);
        let callback_data = split
            .visible
            .iter()
            .map(|&index| parameters[index].callback_data.clone())
            .collect();
        let rejected_lengths = split
            .visible
            .iter()
            .map(|&index| parameters[index].length_of.is_some())
            .collect();
        let params = if split.visible.len() == params.len() {
            params
        } else {
            split
                .visible
                .into_iter()
                .map(|index| params[index].clone())
                .collect()
        };
        if let Some(layout) = split.layout {
            extern_layouts.insert(id, layout);
        }

        // シグネチャは定義ごとに必ず採る。本体走査は自分の定義の仮引数型を要るので、
        // 名前で引ける定義だけに絞ると、拒否・重複した定義の本体が型を失う。
        function_name_spans.push(name.token.span);
        raw_signatures.push(RawSignature {
            module,
            params,
            callback_data,
            rejected_lengths,
            return_type: return_type.clone(),
            abi_kind,
            is_public,
            is_type_function: matches!(owner, FunctionOwner::Impl(id) if program.impls[id.0].trait_ref.is_none()),
            type_parameters: type_parameters.to_vec(),
        });
    }

    RawFunctions {
        extern_layouts,
        function_names,
        function_name_spans,
        raw_signatures,
        rejected_function_names,
        trait_names: traits::collect_names(program, &module_imports, diagnostics),
    }
}

/// 英字で始まり、英数字とunderscoreだけの31文字以内かを返します。
fn is_portable_c_spelling(spelling: &str) -> bool {
    spelling
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphabetic)
        && spelling.len() <= PORTABLE_EXTERNAL_IDENTIFIER_CHARS
        && spelling
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
}

fn validate_fixed_name(
    name: &Identifier,
    kind: FunctionAbi,
    module: ModuleId,
    program: &Program,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    let kind = kind.label();
    let spelling = name.value.as_str();
    if !is_portable_c_spelling(spelling) || is_remapped(spelling, NamePosition::FileScope) {
        diagnostics.push(Diagnostic::new(
            format!("{kind} function names must be unreserved ASCII C symbols, starting with a letter and at most 31 characters"),
            name.token.span,
        ));
        return false;
    }
    if program.functions.iter().any(|f| {
        f.owner == FunctionOwner::TopLevel
            && (f.module == module || program.imports.is_empty())
            && !is_remapped(&f.name.value, NamePosition::FileScope)
            && f.name.value != spelling
            && f.name
                .value
                .chars()
                .take(PORTABLE_EXTERNAL_IDENTIFIER_CHARS)
                .eq(spelling.chars())
    }) {
        diagnostics.push(Diagnostic::new(
            format!(
                "{kind} function `{spelling}` conflicts with a function in the first 31 characters"
            ),
            name.token.span,
        ));
        return false;
    }
    true
}

/// 一意なフィールドと、重複した2件目以降が書いた型構文を分けて返します。
///
/// 重複した名前はスキーマへ載せられませんが、そこに書かれた型は名前の重複とは独立した
/// 記述です。捨てると、同じ宣言の中の未解決型が報告されなくなります。
/// 仮引数はソース上のarityを保つため重複も索引へ残しており、型が解決されるのはその副産物です。
fn collect_unique_fields(
    definition: &StructDef,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<(Identifier, TypeSyntax)>, Vec<TypeSyntax>) {
    let mut seen = HashSet::new();
    let mut fields = Vec::new();
    let mut duplicate_types = Vec::new();

    for field in &definition.fields {
        if seen.insert(field.name.value.as_str()) {
            // 拒否してもスキーマからは外さない。外すと参照側が未知フィールドとして
            // 2 件目を付ける。`Unit` の予約と構造体名との衝突は先行仕様の規則であり、
            // フィールドには適用されていないので、ここでは広げない。
            validate_reserved_name(&field.name, "field", diagnostics);
            fields.push((field.name.clone(), field.field_type.clone()));
        } else {
            duplicate_types.push(field.field_type.clone());
            report_duplicate(
                diagnostics,
                "field",
                &field.name.value,
                field.name.token.span,
            );
            if definition.repr_c.is_some() {
                validate_unindexed_repr_c_unit(&field.field_type, diagnostics);
            }
        }
    }

    (fields, duplicate_types)
}

#[cfg(test)]
pub(crate) fn checks_with_generics(program: &Program) -> bool {
    generic_types::requires_instantiation(program)
}

fn collect_params(
    parameters: &[Parameter],
    struct_names: &HashSet<&str>,
    import_names: &HashSet<&str>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<(Pattern, TypeSyntax)> {
    let mut seen = HashSet::new();
    let mut params = Vec::new();

    for parameter in parameters {
        if let Some(name) = parameter.binding_name() {
            let is_unique = seen.insert(name.value.as_str());
            validate_declaration_name(name, "parameter", struct_names, is_unique, diagnostics);
            if import_names.contains(name.value.as_str()) {
                diagnostics.push(Diagnostic::new(
                    format!(
                        "parameter name `{}` conflicts with imported module `{}`",
                        name.value, name.value
                    ),
                    name.token.span,
                ));
            }
            if !is_unique {
                report_duplicate(diagnostics, "parameter", &name.value, name.token.span);
            }
        } else {
            // Duplicates across parameters are reported by `check_param_pattern`.
            let mut names = Vec::new();
            parameter.pattern.collect_binding_identifiers(&mut names);
            for name in names {
                validate_declaration_name(name, "parameter", struct_names, true, diagnostics);
                if import_names.contains(name.value.as_str()) {
                    diagnostics.push(Diagnostic::new(
                        format!(
                            "parameter name `{}` conflicts with imported module `{}`",
                            name.value, name.value
                        ),
                        name.token.span,
                    ));
                }
            }
        }

        if let Some(mut_span) = parameter.mut_span {
            report_unsupported(diagnostics, "mutable parameter", mut_span);
        }

        // 名前が無効でもソース上のarityは変わらない。後続passは診断済みの宣言を
        // Invalidとして扱い、未定義名や引数個数の派生診断を抑止する。
        params.push((parameter.pattern.clone(), parameter.param_type.clone()));
    }

    params
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct MergedExterns {
    canonical: HashMap<FunctionId, FunctionId>,
}

impl MergedExterns {
    pub(crate) fn merge(&mut self, secondary: FunctionId, primary: FunctionId) {
        self.canonical.insert(secondary, primary);
    }

    pub(crate) fn is_merged(&self, id: FunctionId) -> bool {
        self.canonical.contains_key(&id)
    }

    pub(crate) fn canonical(&self, id: FunctionId) -> FunctionId {
        self.canonical.get(&id).copied().unwrap_or(id)
    }
}

type UsedTypesByFunction = Vec<(FunctionId, Vec<ResolvedType>)>;
type BoundsSites = Vec<(Span, BoundsSite)>;

/// 生成側が必要とする解決結果です。
///
/// 宣言位置を鍵にした型表、生成に必要な位置ごとの計画、完全型の定義順を持ちます。
/// 本体別の型付け結果と、生成側が必要とする判断を意味解析から渡します。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SemanticModel {
    io: Option<io::IoBindings>,
    alloc: Option<allocator::AllocBindings>,
    string: Option<owned_string::StringBindings>,
    array: Option<owned_array::ArrayBindings>,
    pub(crate) extern_layouts: HashMap<FunctionId, ExternCLayout>,
    extern_arguments: extern_buffers::ExternArgumentTable,
    nullable_opaque_returns: HashMap<FunctionId, NullableOpaqueReturn>,
    opaque_tags: std::sync::Arc<[String]>,
    body_analyses: bodies::BodyTable,
    literal_models: HashMap<crate::types::BodyId, SemanticModel>,
    pub(crate) signatures: Vec<FunctionSignature>,
    declarations: DeclarationTypes,
    references: references::ReferenceTable,
    signature_spans: Vec<Span>,
    used_types: UsedTypesByFunction,
    standard_results: Vec<(FunctionId, StandardResult)>,
    moves: moves::MoveCheck,
    literals: typing::LiteralTable,
    casts: typing::CastTable,
    arithmetic: typing::ArithmeticTable,
    array_assignments: typing::ArrayAssignmentTable,
    array_literal_values: typing::ArrayLiteralValueTable,
    call_results: typing::CallResultTable,
    call_functions: typing::CallFunctionTable,
    struct_literals: typing::StructLiteralTable,
    constructors: tagged_unions::ConstructorTable,
    matches: tagged_unions::MatchTable,
    strings: typing::StringTable,
    bounds_sites: BoundsSites,
    foreach_sources: Vec<(Span, ResolvedType)>,
    iterator_headers: iterator_for::Headers,
    // 型付けの候補は内部に留め、完成計画の公開経路と区別します。
    evaluation_candidates: evaluation::EvaluationCandidates,
    evaluation: evaluation::EvaluationTable,
    enums: Vec<EnumSchema>,
    structs: Vec<StructSchema>,
    struct_origins: Vec<generic_types::ConcreteOrigin>,
    enum_origins: Vec<generic_types::ConcreteOrigin>,
    type_definitions: Vec<TypeDefinition>,
    merged_externs: MergedExterns,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NullableOpaqueReturn {
    pub(crate) option: EnumId,
    pub(crate) handle: crate::types::OpaqueTypeId,
}

impl SemanticModel {
    pub(crate) fn format_target(&self, name: &str) -> Option<FunctionId> {
        self.io.as_ref()?.format_targets.get(name).copied()
    }

    pub(crate) fn io_leaf(&self, id: FunctionId) -> Option<IoLeaf> {
        self.io.as_ref()?.leaf(id)
    }

    pub(crate) fn extern_argument_check_at(
        &self,
        site: Span,
    ) -> Option<&crate::types::ExternArgumentCheck> {
        self.extern_arguments.at(site)
    }

    pub(crate) fn extern_argument_checks(
        &self,
    ) -> impl Iterator<Item = (Span, &crate::types::ExternArgumentCheck)> {
        self.extern_arguments.checks()
    }

    pub(crate) fn direct_call_sites(&self) -> &[(Span, FunctionId)] {
        self.call_functions.entries()
    }

    pub(crate) fn nullable_opaque_return(
        &self,
        function: FunctionId,
    ) -> Option<NullableOpaqueReturn> {
        self.nullable_opaque_returns.get(&function).copied()
    }

    pub(crate) fn opaque_types(&self) -> Vec<(crate::types::OpaqueTypeId, &str)> {
        self.opaque_tags
            .iter()
            .enumerate()
            .map(|(index, tag)| (crate::types::OpaqueTypeId(index), tag.as_str()))
            .collect()
    }

    pub(crate) fn opaque_name(&self, id: crate::types::OpaqueTypeId) -> &str {
        &self.opaque_tags[id.0]
    }

    pub(crate) fn literal_model(&self, id: crate::types::BodyId) -> Option<&SemanticModel> {
        self.literal_models.get(&id)
    }

    pub(crate) fn literal_body_models(
        &self,
    ) -> impl Iterator<Item = (crate::types::BodyId, &SemanticModel)> {
        let mut models: Vec<_> = self
            .literal_models
            .iter()
            .map(|(&id, model)| (id, model))
            .collect();
        models.sort_by_key(|(id, _)| match id {
            crate::types::BodyId::Literal { site, .. } => (site.start, site.end),
            _ => unreachable!("only literal bodies have a child model"),
        });
        models.into_iter()
    }

    pub(crate) fn closure_creation_at(
        &self,
        site: Span,
    ) -> Option<&crate::types::ClosureCreationPlan> {
        self.evaluation.creation_at(site)
    }

    pub(crate) fn has_literal_bodies(&self) -> bool {
        self.body_analyses.has_literals()
    }

    pub(crate) fn body_analysis(
        &self,
        id: crate::types::BodyId,
    ) -> Option<&crate::types::BodyAnalysis> {
        self.body_analyses.get(id)
    }

    pub(crate) fn fixed_site(&self, body: crate::types::BodyId, call: Span) -> Option<FixedSite> {
        self.body_analysis(body)?.fixed_sites.get(&call).copied()
    }

    pub(crate) fn uses_bundled_alloc(&self) -> bool {
        self.alloc.is_some()
    }

    pub(crate) fn alloc_leaf(&self, id: FunctionId) -> Option<crate::types::AllocLeaf> {
        self.alloc.as_ref()?.leaf(id)
    }

    pub(crate) fn alloc_type(&self, id: StructId) -> Option<crate::types::AllocType> {
        self.alloc.as_ref()?.owned_type(id)
    }

    pub(crate) fn concrete_bodies(
        &self,
    ) -> impl Iterator<Item = (crate::types::BodyId, &crate::types::BodyAnalysis)> {
        self.body_analyses
            .entries()
            .filter(|(id, _)| matches!(id.owner(), crate::types::BodyOwner::Concrete(_)))
    }

    /// 所有する連続領域の要素列をスライスとして貸す引数の位置です。
    pub(crate) fn buffer_borrow_sites(&self) -> impl Iterator<Item = Span> {
        use crate::types::{ReferenceArgumentKind, SubsliceSource};
        self.references
            .arguments
            .iter()
            .filter_map(|(site, _, argument)| {
                matches!(
                    argument.kind,
                    ReferenceArgumentKind::BufferSlice
                        | ReferenceArgumentKind::Subslice {
                            source: SubsliceSource::Buffer
                        }
                )
                .then_some(*site)
            })
    }

    pub(crate) fn check_fixed_sites(&self) {
        const INCONSISTENT: &str =
            "internal error: a fixed allocator call must have exactly one capacity";
        let Some(alloc) = &self.alloc else { return };
        let mut calls = HashSet::new();
        let mut regions = HashMap::new();
        for (body, call, target) in self.body_analyses.direct_calls() {
            if alloc.creates_fixed(target) || self.creates_array_region(target) {
                assert!(calls.insert((body, call)), "{INCONSISTENT}");
                let site = self.fixed_site(body, call).expect(INCONSISTENT);
                assert_eq!(site.source, call, "{INCONSISTENT}");
                // 具体化した本体は同じ位置と要素型の領域を共有するので、容量も一致する。
                let region = regions.entry((call, site.owner)).or_insert(site);
                assert_eq!(*region, site, "{INCONSISTENT}");
            }
        }
        let recorded: usize = self
            .body_analyses
            .entries()
            .map(|(_, facts)| facts.fixed_sites.len())
            .sum();
        assert_eq!(recorded, calls.len(), "{INCONSISTENT}");
    }

    pub(crate) fn callback_arguments(&self) -> Vec<(crate::types::BodyId, Span, FunctionId)> {
        self.body_analyses.callback_arguments()
    }

    pub(crate) fn standard_result_of_id(&self, id: FunctionId) -> Option<StandardResult> {
        self.standard_results
            .iter()
            .find_map(|(function, result)| (*function == id).then_some(*result))
    }

    pub(crate) fn foreach_sources(&self) -> &[(Span, ResolvedType)] {
        &self.foreach_sources
    }

    pub(crate) fn foreach_plan_at(&self, site: Span) -> Option<&crate::types::ForEachPlan> {
        self.evaluation.foreach_plan_at(site)
    }

    pub(crate) fn iterator_foreach_at(
        &self,
        site: Span,
    ) -> Option<&crate::types::IteratorForEachPlan> {
        self.evaluation.iterator_foreach_at(site)
    }

    pub(crate) fn discards_move_value(&self, site: Span) -> bool {
        self.moves.discards_value(site)
    }

    pub(crate) fn is_move_self_assignment(&self, site: Span) -> bool {
        self.moves.is_self_assignment(site)
    }

    pub(crate) fn parameter_passing_at(&self, declaration: Span) -> Option<ParameterPassing> {
        self.references.parameter_passing_at(declaration)
    }

    pub(crate) fn let_pattern_at(&self, site: Span) -> Option<&crate::types::ResolvedMatchArm> {
        self.matches.let_pattern_at(site)
    }

    pub(crate) fn reference_parameter_use_at(&self, site: Span) -> Option<ReferenceParameterUse> {
        self.references.reference_parameter_use_at(site)
    }

    pub(crate) fn reference_argument_at(&self, site: Span) -> Option<&ReferenceArgument> {
        self.references.reference_argument_at(site)
    }

    pub(crate) fn string_byte_borrow_sites(&self) -> impl Iterator<Item = (Span, &ResolvedType)> {
        self.references
            .arguments
            .iter()
            .filter_map(|(site, _, argument)| {
                matches!(
                    argument.kind,
                    crate::types::ReferenceArgumentKind::StrBytes
                        | crate::types::ReferenceArgumentKind::OwnedStringBytes
                )
                .then_some((*site, &argument.ty))
            })
    }

    pub(crate) fn implicit_reference_at(
        &self,
        key: crate::types::CallOperandKey,
    ) -> Option<&ReferenceArgument> {
        self.references.implicit_reference_at(key)
    }

    pub(crate) fn implicit_reference_plan_at(
        &self,
        key: crate::types::CallOperandKey,
    ) -> Option<&EvaluationPlan> {
        self.evaluation_plans_at(key.call).iter().find(|plan| {
            matches!(plan, EvaluationPlan::ReferencePlace { operand: Some(operand), .. } if *operand == key)
        })
    }

    pub(crate) fn bounds_site_at(&self, span: Span) -> Option<&BoundsSite> {
        self.bounds_sites
            .iter()
            .find(|(site, _)| *site == span)
            .map(|(_, site)| site)
    }

    pub(crate) fn bounds_sites(&self) -> &[(Span, BoundsSite)] {
        &self.bounds_sites
    }

    pub(crate) fn used_types_of(&self, name_span: Span) -> &[ResolvedType] {
        let id = FunctionId(
            self.signature_spans
                .iter()
                .position(|span| *span == name_span)
                .expect("function span must name a checked function"),
        );
        self.used_types_of_id(id)
    }

    pub(crate) fn used_types_of_id(&self, id: FunctionId) -> &[ResolvedType] {
        self.used_types
            .iter()
            .find(|(function, _)| *function == id)
            .map(|(_, types)| types.as_slice())
            .unwrap_or_else(|| panic!("function {id:?} was not accepted while analyzing"))
    }

    pub(crate) fn call_function_at(&self, call: Span) -> Option<FunctionId> {
        self.call_functions.function_at(call)
    }

    pub(crate) fn struct_literal_at(&self, literal: Span) -> Option<StructId> {
        self.struct_literals.struct_at(literal)
    }

    pub(crate) fn constructor_at(&self, site: Span) -> Option<ConstructorSite> {
        self.constructors.constructor_at(site)
    }

    pub(crate) fn match_at(&self, site: Span) -> Option<&crate::types::MatchSite> {
        self.matches.match_at(site)
    }

    pub(crate) fn match_sites(&self) -> &[(Span, crate::types::MatchSite)] {
        self.matches.entries()
    }

    pub(crate) fn let_else_arms(&self) -> impl Iterator<Item = &crate::types::ResolvedMatchArm> {
        self.matches
            .let_else_sites
            .iter()
            .filter_map(|&span| self.let_pattern_at(span))
    }

    pub(crate) fn binding_declaration_at(&self, usage: Span) -> Option<Span> {
        self.references.recorded_declaration(usage)
    }

    pub(crate) fn evaluation_plans_at(&self, site: Span) -> &[EvaluationPlan] {
        self.evaluation.plans_at(site)
    }

    pub(crate) fn match_plan_at(&self, site: Span) -> Option<&crate::types::MatchPlan> {
        self.evaluation_plans_at(site)
            .iter()
            .find_map(|plan| match plan {
                EvaluationPlan::Match(plan) => Some(plan),
                _ => None,
            })
    }

    pub(crate) fn evaluation_temp_requests(&self) -> &[EvaluationTempRequest] {
        self.evaluation.temp_requests()
    }

    pub(crate) fn propagation_evaluation_at(
        &self,
        site: Span,
    ) -> Option<&crate::types::PropagationEvaluationPlan> {
        self.evaluation.propagation_at(site)
    }

    pub(crate) fn evaluation_plan_sites(
        &self,
    ) -> impl Iterator<Item = (Span, EvaluationPlanKind)> + '_ {
        self.evaluation.plan_sites()
    }

    pub(crate) fn float_emission_at(&self, literal: Span) -> FloatEmission {
        self.literals.float_emission_at(literal).unwrap_or_else(|| {
            panic!("float literal at {literal:?} was not accepted while analyzing")
        })
    }
    pub(crate) fn float_plan_at(&self, site: Span) -> Option<&FloatPlan> {
        self.arithmetic.float_plan_at(site)
    }
    pub(crate) fn float_operation_sites(&self) -> &[(Span, FloatPlan)] {
        self.arithmetic.float_operation_sites()
    }

    /// 1 つの演算式のbitwise計画を返します。計画が付かない演算には `None` を返します。
    pub(crate) fn bitwise_plan_at(&self, site: Span) -> Option<&BitwisePlan> {
        self.arithmetic.bitwise_plan_at(site)
    }

    /// 出現位置つきの全bitwise計画を返します。
    pub(crate) fn bitwise_operation_sites(&self) -> &[(Span, BitwisePlan)] {
        self.arithmetic.bitwise_operation_sites()
    }

    /// 1 つの組み込み呼び出しの折り返し計画を返します。計画が付かない式には `None` を返します。
    pub(crate) fn wrapping_plan_at(&self, site: Span) -> Option<&WrappingPlan> {
        self.arithmetic.wrapping_plan_at(site)
    }

    /// 出現位置つきの全折り返し計画を返します。
    pub(crate) fn wrapping_operation_sites(&self) -> &[(Span, WrappingPlan)] {
        self.arithmetic.wrapping_operation_sites()
    }

    pub(crate) fn saturating_plan_at(&self, site: Span) -> Option<&SaturatingPlan> {
        self.arithmetic.saturating_plan_at(site)
    }

    pub(crate) fn saturating_operation_sites(&self) -> &[(Span, SaturatingPlan)] {
        self.arithmetic.saturating_operation_sites()
    }

    pub(crate) fn resolved_type_at(&self, declaration: Span) -> &ResolvedType {
        self.declarations.resolved_type_at(declaration)
    }

    pub(crate) fn declaration_sites(&self) -> &[(Span, ResolvedType)] {
        &self.declarations.entries
    }

    /// 明示変換の変換元・変換先を返します。
    ///
    /// 鍵は変換式全体の位置です。引けない鍵が来たのは表の構築漏れなので、既定値を
    /// 黙って返さずに落とします。
    pub(crate) fn cast_plan_at(&self, cast: Span) -> &CastPlan {
        self.casts.plan_at(cast).unwrap_or_else(|| {
            panic!("the conversion at {cast:?} was not accepted while analyzing")
        })
    }

    /// 使われた変換組を、重複を除いた決定的な順序で返します。
    pub(crate) fn integer_cast_pairs(&self) -> Vec<CastPlan> {
        self.casts.pairs()
    }

    pub(crate) fn cast_operation_sites(&self) -> &[(Span, CastPlan)] {
        self.casts.sites()
    }

    /// 1 つの演算式の検査計画を返します。計画が付かない演算には `None` を返します。
    pub(crate) fn arithmetic_plan_at(&self, site: Span) -> Option<&ArithmeticPlan> {
        self.arithmetic.plan_at(site)
    }

    /// 使われた検査計画を、重複を除いた決定的な順序で返します。
    pub(crate) fn checked_operations(&self) -> Vec<ArithmeticPlan> {
        self.arithmetic.checked_operations()
    }

    /// 出現位置つきの全検査計画を返します。
    pub(crate) fn checked_operation_sites(&self) -> &[(Span, ArithmeticPlan)] {
        self.arithmetic.checked_operation_sites()
    }

    pub(crate) fn array_assignment_at(&self, assignment: Span) -> Option<&ArrayAssignPlan> {
        self.array_assignments.plan_at(assignment)
    }

    pub(crate) fn array_assignment_sites(&self) -> &[(Span, ArrayAssignPlan)] {
        self.array_assignments.sites()
    }

    pub(crate) fn array_literal_value_at(&self, literal: Span) -> Option<&ArrayLiteralValuePlan> {
        self.array_literal_values.plan_at(literal)
    }

    pub(crate) fn array_literal_value_sites(&self) -> &[(Span, ArrayLiteralValuePlan)] {
        self.array_literal_values.sites()
    }

    pub(crate) fn repeat_literal_sites(
        &self,
    ) -> impl ExactSizeIterator<Item = (Span, &RepeatPlan)> {
        let repeats = self.array_literal_values.repeats();
        repeats.iter().map(|(site, plan)| (*site, plan))
    }

    pub(crate) fn repeat_literal_at(&self, literal: Span) -> Option<&RepeatPlan> {
        self.array_literal_values.repeat_at(literal)
    }

    pub(crate) fn call_result_at(&self, chain: Span) -> Option<&CallResultPlan> {
        self.call_results.plan_at(chain)
    }

    pub(crate) fn call_result_sites(&self) -> &[(Span, CallResultPlan)] {
        self.call_results.sites()
    }

    pub(crate) fn strings(&self) -> &typing::StringTable {
        &self.strings
    }

    /// 生成Cが文字列の型定義を必要とするかを返します。宣言の型にはstructのfieldも含みます。
    pub(crate) fn uses_strings(&self) -> bool {
        self.strings.literal_seen()
            || self
                .foreach_sources()
                .iter()
                .any(|(_, ty)| self.is_text_foreach_source(ty))
            || self.owned_string_bytes().next().is_some()
            || !self.strings.index_sites().is_empty()
            || !self.strings.comparison_sites().is_empty()
            || self
                .declarations
                .entries
                .iter()
                .any(|(_, ty)| ty.contains_str())
    }

    pub(crate) fn is_merged_extern(&self, id: FunctionId) -> bool {
        self.merged_externs.is_merged(id)
    }

    pub(crate) fn canonical_function(&self, id: FunctionId) -> FunctionId {
        self.merged_externs.canonical(id)
    }

    /// 整数リテラルをCへ書き出す形を返します。
    ///
    /// 引けない鍵が来たのは表の構築漏れです。既定値を黙って返すと、移植可能な定数で
    /// 包むべき値が素の10進で出てしまうので、`resolved_type_at` と同じく落とします。
    pub(crate) fn emission_for(&self, literal: Span) -> IntegerEmission {
        self.literals
            .emission_at(literal)
            .unwrap_or_else(|| panic!("literal at {literal:?} was not typed while analyzing"))
    }

    pub(crate) fn struct_source_index(&self, id: StructId) -> usize {
        let generic_types::NamedTypeDeclId::Struct(index) = self.struct_origins[id.0].declaration
        else {
            unreachable!("struct origin must identify a struct declaration")
        };
        index
    }

    pub(crate) fn enum_source_index(&self, id: EnumId) -> usize {
        let generic_types::NamedTypeDeclId::Enum(index) = self.enum_origins[id.0].declaration
        else {
            unreachable!("enum origin must identify an enum declaration")
        };
        index
    }

    pub(crate) fn singleton_struct_id(&self, source_index: usize) -> Option<StructId> {
        self.struct_origins
            .iter()
            .position(|origin| {
                origin.declaration == generic_types::NamedTypeDeclId::Struct(source_index)
                    && origin.arguments.is_empty()
            })
            .map(StructId)
    }

    pub(crate) fn singleton_enum_id(&self, source_index: usize) -> Option<EnumId> {
        self.enum_origins
            .iter()
            .position(|origin| {
                origin.declaration == generic_types::NamedTypeDeclId::Enum(source_index)
                    && origin.arguments.is_empty()
            })
            .map(EnumId)
    }

    pub(crate) fn type_definitions(&self) -> &[TypeDefinition] {
        &self.type_definitions
    }

    pub(crate) fn enums(&self) -> &[EnumSchema] {
        &self.enums
    }

    pub(crate) fn enum_schema(&self, id: EnumId) -> &EnumSchema {
        &self.enums[id.0]
    }

    pub(crate) fn struct_schema(&self, id: StructId) -> &StructSchema {
        &self.structs[id.0]
    }
}

/// 意味解析の入口です。
///
/// 各passは途中で短絡しません。あるpassが診断を出しても後続passを実行します。解決失敗の値は
/// 「検査できない」印であって停止の合図ではないので、独立した誤りを同じ実行で全部拾えます。
///
/// 解決結果を構築するのは全passの診断が合計0件のときだけです。1件でもあれば部分的な結果を
/// 外へ出しません。診断のある入力から取り出せる中途半端な結果は、生成側が使えないためです。
#[cfg(test)]
pub(crate) fn analyze_semantics(
    program: &Program,
) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
    analyze_for_compilation(program, None)
}

/// 同梱の宣言が壊れていると利用側の参照も連鎖して失敗するため、原因の1件だけを残します。
fn keep_only_inconsistency(message: &str, diagnostics: &mut Vec<Diagnostic>) {
    if let Some(index) = diagnostics.iter().position(|d| d.message == message) {
        diagnostics.swap(0, index);
        diagnostics.truncate(1);
    }
}

fn compilation_errors(
    program: &Program,
    mut diagnostics: Vec<Diagnostic>,
) -> Vec<crate::diagnostic::Diagnostic> {
    for message in [
        allocator::INCONSISTENT,
        owned_string::INCONSISTENT,
        owned_array::INCONSISTENT,
    ] {
        keep_only_inconsistency(message, &mut diagnostics);
    }
    diagnostics.sort_by_key(|d| (d.span.start, d.span.end));
    traits::suppress_self_copy_errors(program, &mut diagnostics);
    if program.const_syntax.is_some() {
        let mut seen = HashSet::new();
        diagnostics.retain(|d| seen.insert(d.key()));
    }
    diagnostics.into_iter().map(|d| d.diagnostic).collect()
}

#[cfg(test)]
fn check_loaded_declarations(
    loaded: &mut crate::modules::LoadedProgram,
    bundled: Option<crate::modules::BundledStd>,
) -> (AnalyzedBodies, Vec<Diagnostic>, Option<CheckedOperations>) {
    let (checked, formats) = bundled
        .map(|std| crate::attach_helpers(loaded, std))
        .unzip();
    let preparation = const_eval::prepare(&loaded.program);
    assert!(
        preparation.diagnostics.is_empty(),
        "{:?}",
        preparation.diagnostics
    );
    let (bodies, diagnostics, _) = generic_types::check_declaration_bodies(
        &loaded.program,
        checked,
        &preparation.facts,
        iterator_for::Checking::new(Some(&loaded.sources), None, formats.as_ref()),
    );
    (bodies, diagnostics, checked)
}

#[cfg(test)]
pub(crate) fn analyze_for_compilation(
    program: &Program,
    checked: Option<CheckedOperations>,
) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
    analyze_for_compilation_with_sources(program, checked, None, None)
}

pub(crate) fn analyze_for_compilation_with_sources(
    program: &Program,
    checked: Option<CheckedOperations>,
    sources: Option<&crate::source_map::SourceMap>,
    formats: Option<&crate::io_format::SharedFormats>,
) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
    let preparation = const_eval::prepare_with_sources(program, sources);
    analyze_prepared_pipeline(
        program,
        checked,
        &preparation.facts,
        preparation.diagnostics,
        iterator_for::Checking::new(sources, None, formats),
    )
}

#[cfg(test)]
fn analyze_pipeline(
    program: &Program,
    checked: Option<CheckedOperations>,
) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
    analyze_for_compilation(program, checked)
}

#[cfg(test)]
fn analyze_pipeline_with_constants(
    program: &Program,
    checked: Option<CheckedOperations>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
    analyze_prepared_pipeline(program, checked, facts, Vec::new(), Default::default())
}

fn analyze_prepared_pipeline(
    program: &Program,
    checked: Option<CheckedOperations>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
    mut diagnostics: Vec<Diagnostic>,
    iterator_check: iterator_for::Checking<'_>,
) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
    // 正しい同梱の `array` は汎用関数を持つので、必ず関数の具体化の経路で検査する。
    if let Some(module) = iterator_check.bundled_array() {
        return Err(vec![
            owned_array::invalid_bindings(program, module).diagnostic,
        ]);
    }
    if generic_types::requires_instantiation(program) {
        return analyze_generic_semantics(program, checked, facts, diagnostics, iterator_check);
    }
    // A valid bundled io or alloc always instantiates std.Result<Unit, Error>.
    if let Some(module) = iterator_check.bundled_io() {
        return Err(vec![io::invalid_bindings(program, module).diagnostic]);
    }
    if let Some(module) = iterator_check.bundled_alloc() {
        return Err(vec![
            allocator::invalid_bindings(program, module).diagnostic,
        ]);
    }
    if let Some(module) = iterator_check.bundled_string() {
        return Err(vec![
            owned_string::invalid_bindings(program, module).diagnostic,
        ]);
    }
    let mut declarations = DeclarationTypes::default();
    let mut references = references::ReferenceTable::default();

    let raw = collect_globals_with_constants(
        program,
        &facts.index,
        facts.array_lengths.clone(),
        &mut diagnostics,
    );
    let (mut globals, mut move_kinds) =
        resolve_globals(program, &raw, &mut declarations, &mut diagnostics);
    globals.constants = facts.clone();
    for (raw_signature, signature) in raw.raw_signatures.iter().zip(&globals.signatures) {
        for ((pattern, _), parameter) in raw_signature.params.iter().zip(&signature.params) {
            if let Some(name) = pattern.binding_name() {
                references
                    .parameters
                    .push((name.token.span, parameter.passing));
            }
        }
    }
    validate_repr_c_structs(program, &raw, &globals, &move_kinds, &mut diagnostics);
    let merged_externs = validate_and_merge_fixed_names(
        program,
        &raw.rejected_function_names,
        raw.struct_names
            .iter()
            .enumerate()
            .filter_map(|(index, ((module, name), _))| {
                raw.struct_repr_c[index].map(|_| FixedDecl {
                    module: *module,
                    name: name.clone(),
                    span: raw.struct_name_spans[index],
                    kind: FixedKind::ReprC,
                })
            })
            .collect(),
        &globals.signatures,
        &globals.extern_layouts,
        &mut diagnostics,
    );

    // 循環していても後続passは走らせる。循環と本体の誤りは互いに独立している。
    let order = match crate::struct_graph::build(&globals.structs, &globals.enums) {
        Ok(order) => order,
        Err(cycle_diagnostics) => {
            diagnostics.extend(cycle_diagnostics);
            Vec::new()
        }
    };

    move_kinds.refresh_validity(program, &globals.structs, &globals.enums, &diagnostics);

    let mut bodies = analyze_loaded_bodies(
        program,
        &globals,
        &move_kinds,
        &mut declarations,
        &mut references,
        &mut diagnostics,
        BodyCheckContext {
            checked_operations: None,
            instance_typing: None,
            iterator_check,
        },
    );
    references.check_full_expressions(program, &mut diagnostics);

    let moves = moves::check(
        program,
        &moves::FlowInputs {
            body_analyses: &bodies.body_analyses,
            body_facts: None,
            kinds: &move_kinds,
            globals: &globals,
            declarations: &declarations,
            references: &references,
            calls: &bodies.call_functions,
            literals: &bodies.struct_literals,
            constructors: &bodies.constructors,
            matches: &bodies.matches,
            iterator_headers: &bodies.iterator_headers,
            arithmetic: &bodies.arithmetic,
            used_types: &bodies.used_types,
            standard_results: &bodies.standard_results,
        },
        &mut diagnostics,
    );
    diagnostics.append(&mut bodies.matches.coverage_diagnostics);

    if !diagnostics.is_empty() {
        // passごとに走査順が違うため、返す前にソース順へ揃える。同位置は検出順を保つ。
        diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
        if program.const_syntax.is_some() {
            return Err(compilation_errors(program, diagnostics));
        }
        traits::suppress_self_copy_errors(program, &mut diagnostics);
        return Err(diagnostics.into_iter().map(|d| d.diagnostic).collect());
    }

    let declared_types = declarations
        .declared_aggregate_types_in_declaration_order(&globals.structs, &globals.enums);
    let type_definitions = crate::struct_graph::definition_order(
        &globals.structs,
        &globals.enums,
        &order,
        declared_types,
    );

    finish_model(
        program,
        generic_types::GlobalInputs {
            provenance: Default::default(),
            globals,
            moves: move_kinds,
            declarations,
            references,
            order,
            definitions: type_definitions,
            merged: merged_externs,
        },
        bodies,
        moves,
    )
}

pub(crate) use generic_types::has_generic_calls;

pub(crate) struct FunctionInstances {
    pub(crate) semantic: SemanticModel,
    pub(crate) bodies: std::collections::BTreeMap<FunctionId, SemanticModel>,
    pub(crate) declarations: Vec<FunctionId>,
}

#[cfg(test)]
pub(crate) fn analyze_function_instances(
    program: &Program,
    checked: Option<CheckedOperations>,
    locate: Option<&dyn Fn(Span) -> String>,
) -> Result<FunctionInstances, Vec<crate::diagnostic::Diagnostic>> {
    analyze_function_instances_with_sources(program, checked, locate, None, None, false)
}

pub(crate) fn analyze_function_instances_with_sources(
    program: &Program,
    checked: Option<CheckedOperations>,
    locate: Option<&dyn Fn(Span) -> String>,
    sources: Option<&crate::source_map::SourceMap>,
    formats: Option<&crate::io_format::SharedFormats>,
    switched_by_bundled_std: bool,
) -> Result<FunctionInstances, Vec<crate::diagnostic::Diagnostic>> {
    let preparation = const_eval::prepare_with_sources(program, sources);
    analyze_prepared_function_instances(
        program,
        checked,
        locate,
        &preparation.facts,
        &preparation.diagnostics,
        iterator_for::Checking::new(sources, None, formats),
        switched_by_bundled_std,
    )
}

fn analyze_prepared_function_instances(
    program: &Program,
    checked: Option<CheckedOperations>,
    locate: Option<&dyn Fn(Span) -> String>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
    preparation_errors: &[Diagnostic],
    iterator_check: iterator_for::Checking<'_>,
    switched_by_bundled_std: bool,
) -> Result<FunctionInstances, Vec<crate::diagnostic::Diagnostic>> {
    let (bodies, mut diagnostics, signature_errors) =
        generic_types::check_declaration_bodies(program, checked, facts, iterator_check);
    let mut instances = generic_types::check_instances_with_context(
        program,
        BodyCheckContext {
            checked_operations: checked,
            instance_typing: None,
            iterator_check,
        },
        &bodies,
        &diagnostics,
        &signature_errors,
        locate,
        facts,
    );
    diagnostics.append(&mut instances.diagnostics);
    diagnostics.extend_from_slice(preparation_errors);
    if diagnostics.is_empty() {
        diagnostics.extend(instances.check_borrow_completion(program));
    }
    if diagnostics.is_empty() {
        let mut analysis = instances.into_codegen(program);
        analysis
            .semantic
            .body_analyses
            .append(bodies.body_analyses.declarations());
        return Ok(analysis);
    }
    if switched_by_bundled_std {
        generic_types::suppress_aggregate_size_diagnostics_on_other_errors(&mut diagnostics);
    }
    diagnostics.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
    Err(compilation_errors(program, diagnostics))
}

#[cfg(test)]
fn check_generic_function_declarations(
    program: &Program,
    checked: Option<CheckedOperations>,
) -> Vec<crate::diagnostic::Diagnostic> {
    analyze_function_instances(program, checked, None)
        .err()
        .unwrap_or_default()
}

fn analyze_generic_semantics(
    program: &Program,
    checked: Option<CheckedOperations>,
    facts: &std::sync::Arc<const_eval::ConstFacts>,
    mut diagnostics: Vec<Diagnostic>,
    iterator_check: iterator_for::Checking<'_>,
) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
    let declarations = generic_types::collect_prepared(program, facts, &mut diagnostics);
    let functions = generic_types::collect_function_declarations_with_constants(
        program,
        &declarations,
        &facts.index,
        &mut diagnostics,
    );
    let mut instances = generic_types::instantiate(program, &declarations, &mut diagnostics);
    instances.source_uses.bundled_io = iterator_check.bundled_io();
    instances.source_uses.bundled_alloc = iterator_check.bundled_alloc();
    instances.source_uses.bundled_string = iterator_check.bundled_string();
    instances.source_uses.formats = iterator_check.formats.cloned();
    instances.standard_module = checked.map(|checked| checked.standard_module);
    let functions = generic_types::check_globals(
        program,
        &declarations,
        &instances,
        functions,
        &mut diagnostics,
    );
    let frozen = generic_types::freeze(program, instances, &mut diagnostics);
    // A declaration error can prevent freezing before the resolved io and alloc checks run.
    if frozen.is_none() {
        if let Some(module) = iterator_check
            .bundled_io()
            .filter(|&module| iterator_check.has_errors(module, &diagnostics))
        {
            diagnostics.push(io::invalid_bindings(program, module));
        }
        if let Some(module) = iterator_check
            .bundled_alloc()
            .filter(|&module| iterator_check.has_errors(module, &diagnostics))
        {
            diagnostics.push(allocator::invalid_bindings(program, module));
        }
    }
    if frozen.is_none()
        && let Some(module) = iterator_check.bundled_string()
        && iterator_check.has_errors(module, &diagnostics)
    {
        diagnostics.push(owned_string::invalid_bindings(program, module));
    }
    let inputs = frozen.map(|frozen| {
        generic_types::finish_globals(program, &declarations, frozen, functions, &mut diagnostics)
    });
    if diagnostics.is_empty() {
        inputs
            .as_ref()
            .expect("legal concrete globals must be ready")
            .check_invariants();
    }
    let mut model = None;
    if let Some(mut inputs) = inputs {
        let mut bodies = analyze_loaded_bodies(
            program,
            &inputs.globals,
            &inputs.moves,
            &mut inputs.declarations,
            &mut inputs.references,
            &mut diagnostics,
            BodyCheckContext {
                checked_operations: checked,
                instance_typing: None,
                iterator_check,
            },
        );
        inputs
            .references
            .check_full_expressions(program, &mut diagnostics);
        let moves = moves::check(
            program,
            &moves::FlowInputs {
                body_analyses: &bodies.body_analyses,
                body_facts: None,
                kinds: &inputs.moves,
                globals: &inputs.globals,
                declarations: &inputs.declarations,
                references: &inputs.references,
                calls: &bodies.call_functions,
                literals: &bodies.struct_literals,
                constructors: &bodies.constructors,
                matches: &bodies.matches,
                iterator_headers: &bodies.iterator_headers,
                arithmetic: &bodies.arithmetic,
                used_types: &bodies.used_types,
                standard_results: &bodies.standard_results,
            },
            &mut diagnostics,
        );
        diagnostics.append(&mut bodies.matches.coverage_diagnostics);
        if diagnostics.is_empty() {
            model = Some(finish_model(program, inputs, bodies, moves));
        }
    }
    if diagnostics.is_empty() {
        declarations.check_invariants();
        model.expect("legal concrete types must produce a semantic model")
    } else {
        diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
        Err(compilation_errors(program, diagnostics))
    }
}

fn finish_model(
    program: &Program,
    inputs: generic_types::GlobalInputs,
    bodies: AnalyzedBodies,
    moves: moves::MoveCheck,
) -> Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>> {
    let mut inputs = inputs;
    let mut diagnostics = Vec::new();
    for (index, function) in program
        .functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.type_parameters.is_empty())
    {
        let mut body_diagnostics = Vec::new();
        moves::check_completion(
            &function.body,
            crate::types::BodyOwner::Concrete(FunctionId(index)),
            &moves,
            &bodies.body_analyses,
            &mut body_diagnostics,
        );
        diagnostics.extend(body_diagnostics);
    }
    if !diagnostics.is_empty() {
        diagnostics.sort_by_key(|diagnostic| (diagnostic.span.start, diagnostic.span.end));
        return Err(compilation_errors(program, diagnostics));
    }
    check_object_sizes(
        &inputs.globals,
        &inputs.order,
        std::mem::take(&mut inputs.declarations.aggregate_uses),
    )
    .map_err(|diagnostics| {
        diagnostics
            .into_iter()
            .map(|d| d.diagnostic)
            .collect::<Vec<_>>()
    })?;
    let mut model = build_body_model(inputs, bodies, moves);
    let mut facts = std::mem::take(&mut model.body_analyses);
    evaluation::plan_bodies(
        &program.functions,
        extern_buffers::external_ids(program),
        None,
        &mut model,
        &mut facts,
    );
    model.body_analyses = facts;
    for ty in model
        .used_types
        .iter()
        .flat_map(|(_, types)| types)
        .chain(model.body_analyses.concrete_literal_used_types())
        .chain(
            model
                .evaluation
                .temp_requests()
                .iter()
                .map(|request| &request.ty),
        )
    {
        crate::struct_graph::append_aggregate_definitions(ty, &mut model.type_definitions);
    }
    Ok(model)
}

fn build_body_model(
    inputs: generic_types::GlobalInputs,
    bodies: AnalyzedBodies,
    moves: moves::MoveCheck,
) -> SemanticModel {
    let generic_types::GlobalInputs {
        provenance: _,
        globals,
        declarations,
        references,
        definitions,
        merged,
        ..
    } = inputs;
    let AnalyzedBodies {
        body_analyses,
        literals,
        casts,
        arithmetic,
        array_assignments,
        array_literal_values,
        call_results,
        call_functions,
        struct_literals,
        constructors,
        matches,
        strings,
        bounds_sites,
        foreach_sources,
        iterator_headers,
        evaluation_candidates,
        used_types,
        standard_results,
        ..
    } = bodies;
    debug_assert!(
        arithmetic.bitwise_sites_are_well_formed(),
        "a bitwise site must not duplicate a span or overlap a checked/float site"
    );
    debug_assert!(
        arithmetic.wrapping_sites_are_well_formed(),
        "a wrapping site must not duplicate a span or overlap a checked/float/bitwise site"
    );

    debug_assert!(arithmetic.saturating_sites_are_well_formed());

    let mut opaque_tags: Vec<_> = globals
        .opaque
        .names
        .into_iter()
        .map(|((_, tag), id)| (id.0, tag))
        .collect();
    opaque_tags.sort_unstable_by_key(|(id, _)| *id);
    opaque_tags.dedup_by_key(|(id, _)| *id);
    let model = SemanticModel {
        io: globals.io,
        alloc: globals.alloc,
        string: globals.string,
        array: globals.array,
        extern_layouts: globals.extern_layouts,
        extern_arguments: Default::default(),
        nullable_opaque_returns: globals.nullable_opaque_returns,
        opaque_tags: opaque_tags.into_iter().map(|(_, tag)| tag).collect(),
        body_analyses,
        literal_models: HashMap::new(),
        signature_spans: globals.signature_spans,
        signatures: globals.signatures,
        declarations,
        references,
        used_types,
        standard_results,
        moves,
        literals,
        casts,
        arithmetic,
        array_assignments,
        array_literal_values,
        call_results,
        call_functions,
        struct_literals,
        constructors,
        matches,
        strings,
        bounds_sites,
        foreach_sources,
        iterator_headers,
        evaluation_candidates,
        evaluation: evaluation::EvaluationTable::default(),
        enums: globals.enums,
        structs: globals.structs,
        struct_origins: globals.struct_origins,
        enum_origins: globals.enum_origins,
        type_definitions: definitions,
        merged_externs: merged,
    };
    debug_assert!(
        model
            .array_assignments
            .sites()
            .iter()
            .all(|(_, plan)| matches!(plan.ty, ResolvedType::Array { .. })),
        "every array assignment plan must carry an array type"
    );
    model
}

const OBJECT_SIZE_LIMIT: u64 = i64::MAX as u64;
const OVERSIZED: u64 = OBJECT_SIZE_LIMIT + 1;

fn object_size_lower_bound(ty: &ResolvedType, named_sizes: &HashMap<NamedTypeId, u64>) -> u64 {
    match ty {
        ResolvedType::OpaqueHandle(_) => 0,
        ResolvedType::Unit
        | ResolvedType::Bool
        | ResolvedType::Int {
            width: IntWidth::W8,
            ..
        } => 1,
        ResolvedType::Int {
            width: IntWidth::W16,
            ..
        } => 2,
        ResolvedType::Int {
            width: IntWidth::W32,
            ..
        }
        | ResolvedType::Float(FloatWidth::F32) => 4,
        ResolvedType::Int {
            width: IntWidth::W64,
            ..
        }
        | ResolvedType::Float(FloatWidth::F64) => 8,
        ResolvedType::CInt(kind) => kind.minimum_size_bytes(),
        ResolvedType::Function { .. }
        | ResolvedType::CCallback { .. }
        | ResolvedType::Slice { .. } => {
            unreachable!("a parameter-only type is not a stored object")
        }
        ResolvedType::Str | ResolvedType::StrView => 9,
        ResolvedType::Char => 4,
        // 型が未確定でも、同じ構造体の他のフィールドはサイズ検査を続ける。
        ResolvedType::OpaqueParameter { .. } | ResolvedType::Unknown => 0,
        ResolvedType::Struct(id) => named_sizes[&NamedTypeId::Struct(*id)],
        ResolvedType::Enum(id) => named_sizes[&NamedTypeId::Enum(*id)],
        ResolvedType::Tuple(elements) => elements.iter().fold(0_u64, |sum, element| {
            sum.saturating_add(object_size_lower_bound(element, named_sizes))
                .min(OVERSIZED)
        }),
        ResolvedType::Array { element, length } => object_size_lower_bound(element, named_sizes)
            .saturating_mul(*length)
            .min(OVERSIZED),
    }
}

fn object_field_sum<'a>(
    mut fields: impl Iterator<Item = &'a ResolvedType>,
    named_sizes: &HashMap<NamedTypeId, u64>,
) -> Option<u64> {
    // 超過済みの子があれば、宣言の診断はその子の位置に任せる。
    fields.try_fold(0_u64, |sum, ty| {
        let size = object_size_lower_bound(ty, named_sizes);
        (size <= OBJECT_SIZE_LIMIT).then(|| sum.saturating_add(size).min(OVERSIZED))
    })
}

fn check_object_sizes(
    globals: &ResolvedGlobals,
    order: &[NamedTypeId],
    aggregate_uses: Vec<(Span, ResolvedType)>,
) -> Result<(), Vec<Diagnostic>> {
    let (named_sizes, named_violations) = measure_named_sizes(globals, order);
    let mut violations: Vec<_> = named_violations.into_iter().map(|(_, span)| span).collect();
    violations.extend(
        aggregate_uses.into_iter().filter_map(|(span, ty)| {
            aggregate_size_exceeds_limit(&ty, &named_sizes).then_some(span)
        }),
    );
    if violations.is_empty() {
        return Ok(());
    }
    Err(object_size_diagnostics(violations))
}

fn measure_named_sizes(
    globals: &ResolvedGlobals,
    order: &[NamedTypeId],
) -> (HashMap<NamedTypeId, u64>, Vec<(NamedTypeId, Span)>) {
    let mut named_sizes = HashMap::with_capacity(order.len());
    let mut violations = Vec::new();
    for &id in order {
        let (span, size) = match id {
            NamedTypeId::Struct(id) => {
                let schema = &globals.structs[id.0];
                let minimum = globals
                    .alloc
                    .as_ref()
                    .map_or(1, |alloc| alloc.size_lower_bound(id));
                let size = match globals.array_type(id) {
                    Some((kind, _)) => Some(owned_array::ArrayBindings::size_lower_bound(kind)),
                    None => {
                        object_field_sum(schema.fields.iter().map(|field| &field.ty), &named_sizes)
                            .map(|sum| sum.max(minimum))
                    }
                };
                (schema.name_span, size)
            }
            NamedTypeId::Enum(id) => {
                let schema = &globals.enums[id.0];
                let payload = schema.variants.iter().try_fold(0, |max, variant| {
                    let sum = object_field_sum(
                        variant.payload.iter().map(|field| &field.ty),
                        &named_sizes,
                    )?;
                    Some(sum.max(max))
                });
                (
                    schema.name_span,
                    payload.map(|size| size.saturating_add(8).min(OVERSIZED)),
                )
            }
        };
        if size == Some(OVERSIZED) {
            violations.push((id, span));
        }
        named_sizes.insert(id, size.unwrap_or(OVERSIZED));
    }

    (named_sizes, violations)
}

fn aggregate_size_exceeds_limit(
    ty: &ResolvedType,
    named_sizes: &HashMap<NamedTypeId, u64>,
) -> bool {
    if matches!(ty, ResolvedType::Slice { .. }) {
        return false;
    }
    if let ResolvedType::Tuple(elements) = ty {
        return object_size_lower_bound(ty, named_sizes) > OBJECT_SIZE_LIMIT
            && elements
                .iter()
                .all(|element| object_size_lower_bound(element, named_sizes) <= OBJECT_SIZE_LIMIT);
    }
    let ResolvedType::Array { element, .. } = ty else {
        unreachable!("only aggregate uses are recorded")
    };
    object_size_lower_bound(ty, named_sizes) > OBJECT_SIZE_LIMIT
        && object_size_lower_bound(element, named_sizes) <= OBJECT_SIZE_LIMIT
}

fn object_size_diagnostic(span: Span) -> Diagnostic {
    Diagnostic::new(
        "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
        span,
    )
}

fn object_size_diagnostics(mut violations: Vec<Span>) -> Vec<Diagnostic> {
    violations.sort_by_key(|span| (span.start, span.end));
    violations.dedup();
    violations.into_iter().map(object_size_diagnostic).collect()
}

#[cfg(test)]
pub(in crate::semantic) struct BodyInspection {
    pub(in crate::semantic) declarations: DeclarationTypes,
    pub(in crate::semantic) references: references::ReferenceTable,
    pub(in crate::semantic) literals: typing::LiteralTable,
    pub(in crate::semantic) array_literal_values: typing::ArrayLiteralValueTable,
    pub(in crate::semantic) bodies: bodies::BodyTable,
    pub(in crate::semantic) diagnostics: Vec<Diagnostic>,
}

#[cfg(test)]
pub(in crate::semantic) fn inspect_bodies_for_test(source: &str) -> BodyInspection {
    let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(source.to_string()));
    let program = parser.parse_program();
    assert!(
        parser.diagnostics.is_empty(),
        "{source}: {:?}",
        parser.diagnostics
    );
    let mut diagnostics = Vec::new();
    let raw = collect_globals(&program, &mut diagnostics);
    let mut declarations = DeclarationTypes::default();
    let (globals, move_kinds) =
        resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
    let mut references = references::ReferenceTable::default();
    let analyzed = analyze_bodies(
        &program,
        &globals,
        &move_kinds,
        &mut declarations,
        &mut references,
        &mut diagnostics,
    );
    BodyInspection {
        declarations,
        references,
        literals: analyzed.literals,
        array_literal_values: analyzed.array_literal_values,
        bodies: analyzed.body_analyses,
        diagnostics,
    }
}

/// 宣言の種別を、その名前が生成 C 上で置かれる位置へ写します。
///
/// 予約は位置ごとに違うので、種別だけでは拒否するかが決まりません。この写像が、
/// `int8_t` をローカル名では拒否しないことを与えます。
fn declaration_position(kind: &str) -> NamePosition {
    match kind {
        "opaque type" | "struct" | "enum" | "function" | "trait" | "constant"
        | "type parameter" => NamePosition::FileScope,
        "parameter" | "variable" => NamePosition::BlockScope,
        "field" | "variant" => NamePosition::Member,
        _ => unreachable!("declaration kind `{kind}` has no position in the generated C"),
    }
}

/// その位置で書けない名前の診断を積みます。
///
/// 文面が理由の種別で分かれるのは、C 側で持つ意味の区別が読み手に伝わる必要があるためです。
fn report_rejected_name(
    diagnostics: &mut Vec<Diagnostic>,
    name: &Identifier,
    kind: &str,
    reason: RejectedKind,
) {
    let cause = match reason {
        RejectedKind::Keyword => "is a C keyword",
        RejectedKind::HeaderMacro => "is a macro from a C header the generated code includes",
        RejectedKind::PreludeType => "is a type name the generated code defines",
        RejectedKind::Builtin => "is a reserved builtin type name",
    };
    diagnostics.push(Diagnostic::new(
        format!(
            "`{}` {cause} and cannot be used as a {kind} name",
            name.value
        ),
        name.token.span,
    ));
}

/// 宣言名が書ける名前かを判定し、書けなければ診断を積みます。
///
/// `is_unique` を取るのは、重複が既に報告された名前へ予約名の理由を重ねないためです。
/// 呼び出し元はいずれも重複判定を先に済ませています。
fn validate_declaration_name(
    name: &Identifier,
    kind: &str,
    struct_names: &HashSet<&str>,
    is_unique: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    validate_declaration_name_with_conflict(
        name,
        kind,
        struct_names.contains(name.value.as_str()),
        is_unique,
        diagnostics,
    )
}

fn validate_type_declaration_name(
    name: &Identifier,
    kind: &str,
    struct_names: &HashSet<&str>,
    is_unique: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    validate_type_declaration_name_with_conflict(
        name,
        kind,
        struct_names.contains(name.value.as_str()),
        is_unique,
        diagnostics,
    )
}

fn validate_type_declaration_name_with_conflict(
    name: &Identifier,
    kind: &str,
    conflicts_with_struct: bool,
    is_unique: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    if is_c_int_type_name(&name.value) {
        report_reserved_type_name(name, kind, diagnostics);
        return false;
    }

    validate_declaration_name_with_conflict(
        name,
        kind,
        conflicts_with_struct,
        is_unique,
        diagnostics,
    )
}

fn validate_declaration_name_with_conflict(
    name: &Identifier,
    kind: &str,
    conflicts_with_struct: bool,
    is_unique: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    if is_reserved_type_name(&name.value) {
        report_reserved_type_name(name, kind, diagnostics);
        return false;
    }

    if conflicts_with_struct {
        diagnostics.push(Diagnostic::new(
            format!(
                "{kind} name `{}` conflicts with struct name `{}`",
                name.value, name.value
            ),
            name.token.span,
        ));
        return false;
    }

    if !is_unique {
        return true;
    }

    validate_reserved_name(name, kind, diagnostics)
}

/// Cytlusの明示的overflow演算に予約した接頭辞。C規格由来の予約名とは分けて扱います。
fn is_reserved_overflow_name(name: &str) -> bool {
    ["wrapping_", "checked_", "saturating_"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// fieldを含むすべての宣言位置に共通する予約名検査です。
fn validate_reserved_name(
    name: &Identifier,
    kind: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    if is_reserved_overflow_name(&name.value) {
        diagnostics.push(Diagnostic::new(
            format!(
                "`{}` is reserved for an explicit overflow operation and cannot be used as a {kind} name",
                name.value
            ),
            name.token.span,
        ));
        return false;
    }

    if let Some(reason) = classify_rejected(&name.value, declaration_position(kind)) {
        report_rejected_name(diagnostics, name, kind, reason);
        return false;
    }

    true
}

fn report_unsupported(
    diagnostics: &mut Vec<Diagnostic>,
    feature: &str,
    span: crate::diagnostic::Span,
) {
    diagnostics.push(Diagnostic::new(format!("{feature} is unsupported"), span));
}

fn report_duplicate(
    diagnostics: &mut Vec<Diagnostic>,
    kind: &str,
    name: &str,
    span: crate::diagnostic::Span,
) {
    diagnostics.push(Diagnostic::new(
        format!("duplicate {kind} declaration `{name}`"),
        span,
    ));
}

/// 型注釈が現れる位置です。
///
/// 位置ごとに置ける型が違うため、解決処理は書かれた型だけでなくどこに書かれたかを見ます。
/// `ArrayElement` は再帰の途中で内部的に使うもので、ソース上の宣言位置ではありません。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum TypePosition {
    LetAnnotation,
    /// 明示変換の変換先。
    ConversionTarget,
    Parameter,
    BoundaryParameter,
    StructField,
    EnumPayload,
    ReturnType,
    BoundaryReturn,
    ArrayElement,
    LocalArrayElement,
    SliceElement,
    TypeArgument,
    ReferenceTarget,
    ExternReferenceTarget,
    SliceTarget(ReferenceAccess),
    TupleElement,
    ClosureParameter,
    ClosureReturn,
    ConstructorPath,
}

impl TypePosition {
    const fn allows_strview(self) -> bool {
        matches!(self, Self::Parameter)
    }

    const fn allows_unit(self) -> bool {
        matches!(
            self,
            Self::ReturnType
                | Self::BoundaryReturn
                | Self::ClosureReturn
                | Self::LetAnnotation
                | Self::Parameter
                | Self::StructField
                | Self::EnumPayload
                | Self::ArrayElement
                | Self::LocalArrayElement
                | Self::TupleElement
                | Self::TypeArgument
        )
    }

    const fn is_closed_use_root(self) -> bool {
        matches!(
            self,
            Self::StructField | Self::EnumPayload | Self::ArrayElement | Self::TypeArgument
        )
    }

    pub(crate) const fn allows_c_int(self, kind: CIntKind) -> bool {
        matches!(
            self,
            Self::BoundaryParameter
                | Self::BoundaryReturn
                | Self::ExternReferenceTarget
                | Self::LetAnnotation
                | Self::ConversionTarget
        ) || (matches!(kind, CIntKind::Char) && self.allows_c_char_element())
    }

    const fn array_element(self) -> Self {
        match self {
            Self::LetAnnotation | Self::LocalArrayElement => Self::LocalArrayElement,
            _ => Self::ArrayElement,
        }
    }

    const fn allows_c_char_element(self) -> bool {
        matches!(self, Self::LocalArrayElement | Self::SliceElement)
    }
}

pub(crate) fn c_int_position_diagnostic(name: &str, span: Span) -> Diagnostic {
    Diagnostic::new(
        format!(
            "C integer type `{name}` can only be used at the C boundary and in local variables; convert with `as`"
        ),
        span,
    )
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum SignatureSlot {
    Parameter,
    Return,
    ReferenceTarget,
}

impl SignatureSlot {
    fn of_parameter(passing: ParameterPassing) -> Self {
        match passing {
            ParameterPassing::Value => Self::Parameter,
            ParameterPassing::Reference(_) => Self::ReferenceTarget,
        }
    }
}

/// 宣言のABIから型の位置を決めます。通常とジェネリクスの両方のシグネチャ解決がこれを使います。
pub(crate) fn signature_type_position(
    abi: Option<FunctionAbi>,
    slot: SignatureSlot,
) -> TypePosition {
    match (abi, slot) {
        (
            Some(FunctionAbi::External | FunctionAbi::Exported | FunctionAbi::Callback),
            SignatureSlot::Parameter,
        ) => TypePosition::BoundaryParameter,
        (
            Some(FunctionAbi::External | FunctionAbi::Exported | FunctionAbi::Callback),
            SignatureSlot::Return,
        ) => TypePosition::BoundaryReturn,
        (Some(FunctionAbi::External | FunctionAbi::Exported), SignatureSlot::ReferenceTarget) => {
            TypePosition::ExternReferenceTarget
        }
        (Some(FunctionAbi::Callback) | None, SignatureSlot::ReferenceTarget) => {
            TypePosition::ReferenceTarget
        }
        (None, SignatureSlot::Parameter) => TypePosition::Parameter,
        (None, SignatureSlot::Return) => TypePosition::ReturnType,
    }
}

/// global宣言の引き当て結果です。
///
/// `Rejected` は宣言時点で既に診断済みの名前です。`Missing` と分けてあるのは、参照位置で
/// 未定義として報告してよいのが `Missing` だけだからです。混ぜると、1つの誤りに2件目の
/// 診断が付くか、本当に未定義な名前が黙るかのどちらかになります。
#[derive(Debug, PartialEq)]
pub(crate) enum GlobalLookup<T> {
    Found(T),
    Rejected,
    Missing,
}

pub(crate) trait NamedTypeResolver {
    fn ignores_type(&self, _span: Span) -> bool {
        false
    }
    fn array_length(&self, _span: Span) -> Option<u64> {
        None
    }
    fn source_type(&self, _span: Span) -> Option<&ResolvedType> {
        None
    }
    fn opaque_type(&self, _module: ModuleId, _name: &str) -> Option<ResolvedType> {
        None
    }
    fn lookup_named_type(&self, module: ModuleId, name: &str) -> GlobalLookup<NamedTypeId>;
    fn resolve_import(&self, from_module: ModuleId, import_name: &str) -> Option<ModuleId>;
    fn is_repr_c_struct(&self, _id: StructId) -> bool {
        false
    }
    fn is_type_public(&self, id: NamedTypeId) -> bool;
    fn type_module(&self, id: NamedTypeId) -> ModuleId;
    fn type_name(&self, id: NamedTypeId) -> &str;
    fn type_arguments(&self, _id: NamedTypeId) -> &[ResolvedType] {
        &[]
    }
}

impl NamedTypeResolver for RawGlobalIndex {
    fn opaque_type(&self, module: ModuleId, name: &str) -> Option<ResolvedType> {
        self.opaque.resolve(module, name)
    }
    fn ignores_type(&self, span: Span) -> bool {
        self.type_impl_headers.ignores(span)
    }

    fn array_length(&self, span: Span) -> Option<u64> {
        self.array_lengths
            .get(&(span.start, span.end))
            .copied()
            .flatten()
    }
    fn lookup_named_type(&self, module: ModuleId, name: &str) -> GlobalLookup<NamedTypeId> {
        if let Some((_, id)) = self
            .struct_names
            .iter()
            .find(|((m, n), _)| *m == module && n == name)
        {
            return GlobalLookup::Found(NamedTypeId::Struct(*id));
        }
        if let Some(index) = self
            .enum_definitions
            .iter()
            .position(|definition| definition.module == module && definition.name.value == name)
        {
            return GlobalLookup::Found(NamedTypeId::Enum(EnumId(index)));
        }
        if self
            .rejected_struct_names
            .iter()
            .chain(&self.rejected_enum_names)
            .any(|(m, n)| *m == module && n == name)
        {
            GlobalLookup::Rejected
        } else {
            GlobalLookup::Missing
        }
    }

    fn resolve_import(&self, from_module: ModuleId, import_name: &str) -> Option<ModuleId> {
        crate::ast::Import::resolve(&self.imports, from_module, import_name)
    }

    fn is_repr_c_struct(&self, id: StructId) -> bool {
        self.struct_repr_c[id.0].is_some()
    }

    fn is_type_public(&self, id: NamedTypeId) -> bool {
        match id {
            NamedTypeId::Struct(id) => self.struct_public[id.0],
            NamedTypeId::Enum(id) => self.enum_definitions[id.0].public.is_some(),
        }
    }

    fn type_module(&self, id: NamedTypeId) -> ModuleId {
        match id {
            NamedTypeId::Struct(id) => self.struct_names[id.0].0.0,
            NamedTypeId::Enum(id) => self.enum_definitions[id.0].module,
        }
    }

    fn type_name(&self, id: NamedTypeId) -> &str {
        match id {
            NamedTypeId::Struct(id) => &self.struct_names[id.0].0.1,
            NamedTypeId::Enum(id) => &self.enum_definitions[id.0].name.value,
        }
    }
}

/// 解決済みの関数シグネチャです。
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct FunctionSignature {
    pub(crate) params: Vec<ParameterType>,
    pub(crate) return_type: ResolvedType,
}

// 未具体化のtemplateもpattern照合とlocal名の検査に必要なため、schemaと別に残す。
#[derive(Debug, PartialEq, Clone)]
struct TypeDeclarationInfo {
    id: generic_types::NamedTypeDeclId,
    module: ModuleId,
    name: String,
    public: bool,
    type_parameters: usize,
    /// 列挙子の名前と実引数の個数。構造体では空。
    variants: Vec<(String, usize)>,
}

/// 型を解決したあとのglobal表です。
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct ResolvedGlobals {
    string: Option<owned_string::StringBindings>,
    array: Option<owned_array::ArrayBindings>,
    io: Option<io::IoBindings>,
    alloc: Option<allocator::AllocBindings>,
    callback_functions: HashSet<FunctionId>,
    extern_layouts: HashMap<FunctionId, ExternCLayout>,
    nullable_opaque_returns: HashMap<FunctionId, NullableOpaqueReturn>,
    opaque: type_names::OpaqueNames,
    type_impl_headers: traits::TypeImplHeaders,
    traits: traits::TraitTable,
    function_bounds: Vec<Vec<Vec<traits::Bound>>>,
    invalid_function_bounds: HashSet<(FunctionId, usize)>,
    has_prior_diagnostics: bool,
    constants: std::sync::Arc<const_eval::ConstFacts>,
    array_lengths: std::sync::Arc<const_eval::ArrayLengths>,
    type_declarations: Vec<TypeDeclarationInfo>,
    struct_origins: Vec<generic_types::ConcreteOrigin>,
    enum_origins: Vec<generic_types::ConcreteOrigin>,
    source_types: generic_types::SourceTypeUses,
    pub(crate) enums: Vec<EnumSchema>,
    pub(crate) enum_names: Vec<((ModuleId, String), EnumId)>,
    pub(crate) enum_public: Vec<bool>,
    pub(crate) rejected_enum_names: Vec<(ModuleId, String)>,
    pub(crate) structs: Vec<StructSchema>,
    pub(crate) struct_names: Vec<((ModuleId, String), StructId)>,
    pub(crate) struct_public: Vec<bool>,
    /// 受理した関数名と、その定義の `FunctionId`。呼び出し検査は名前しか持たないため、
    /// これが無いと呼び出し位置からシグネチャへ辿れず、引数個数を照合できない。
    pub(crate) function_names: Vec<((ModuleId, String), FunctionId)>,
    pub(crate) function_public: Vec<bool>,
    /// `signatures` と同じ添字で並ぶ、関数名の位置。本体走査が自分の定義の
    /// シグネチャを引くための鍵。名前は拒否・重複があると定義と1対1にならない。
    pub(crate) signature_spans: Vec<Span>,
    pub(crate) rejected_struct_names: Vec<(ModuleId, String)>,
    pub(crate) rejected_function_names: Vec<(ModuleId, String)>,
    pub(crate) signatures: Vec<FunctionSignature>,
    pub(crate) imports: Vec<crate::ast::Import>,
}

impl ResolvedGlobals {
    fn bounds_of(&self, function: FunctionId, parameter: usize) -> Option<&[traits::Bound]> {
        if self
            .invalid_function_bounds
            .contains(&(function, parameter))
        {
            return None;
        }
        Some(
            self.function_bounds
                .get(function.0)
                .and_then(|bounds| bounds.get(parameter))
                .map_or(&[], Vec::as_slice),
        )
    }

    fn depends_on_type_parameter(&self, ty: &ResolvedType) -> bool {
        match ty {
            ResolvedType::OpaqueParameter { .. } => true,
            ResolvedType::Struct(id) => self
                .type_arguments(NamedTypeId::Struct(*id))
                .iter()
                .any(|ty| self.depends_on_type_parameter(ty)),
            ResolvedType::Enum(id) => self
                .type_arguments(NamedTypeId::Enum(*id))
                .iter()
                .any(|ty| self.depends_on_type_parameter(ty)),
            ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
                self.depends_on_type_parameter(element)
            }
            ResolvedType::Tuple(elements) => {
                elements.iter().any(|ty| self.depends_on_type_parameter(ty))
            }
            ResolvedType::Function {
                parameters,
                return_type,
            } => {
                self.depends_on_type_parameter(return_type)
                    || parameters
                        .iter()
                        .any(|ty| self.depends_on_type_parameter(ty))
            }
            _ => false,
        }
    }

    fn function_type_parameters(&self, id: FunctionId) -> &[Identifier] {
        self.source_types
            .parameters
            .get(id.0)
            .map_or(&[], Vec::as_slice)
    }

    fn opaque_type_name(&self, ty: &str, span: Span) -> bool {
        self.source_types
            .body_ranges
            .iter()
            .find(|(body, _)| body.start <= span.start && span.end <= body.end)
            .is_some_and(|(_, id)| {
                self.function_type_parameters(*id)
                    .iter()
                    .any(|parameter| parameter.value == ty)
            })
    }

    fn generic_call_at(&self, span: Span) -> Option<&generic_types::GenericCall> {
        self.source_types.call_at(span)
    }
}

impl NamedTypeResolver for ResolvedGlobals {
    fn opaque_type(&self, module: ModuleId, name: &str) -> Option<ResolvedType> {
        self.opaque.resolve(module, name)
    }
    fn ignores_type(&self, span: Span) -> bool {
        self.type_impl_headers.ignores(span)
    }

    fn array_length(&self, span: Span) -> Option<u64> {
        self.array_lengths
            .get(&(span.start, span.end))
            .copied()
            .flatten()
    }
    fn source_type(&self, span: Span) -> Option<&ResolvedType> {
        self.source_types.checked_type_at(span)
    }
    fn lookup_named_type(&self, module: ModuleId, name: &str) -> GlobalLookup<NamedTypeId> {
        match self.lookup_module_struct(module, name) {
            GlobalLookup::Found(id) => return GlobalLookup::Found(NamedTypeId::Struct(id)),
            GlobalLookup::Rejected => return GlobalLookup::Rejected,
            GlobalLookup::Missing => {}
        }
        if let Some((_, id)) = self
            .enum_names
            .iter()
            .find(|((m, n), _)| *m == module && n == name)
        {
            GlobalLookup::Found(NamedTypeId::Enum(*id))
        } else if self
            .rejected_enum_names
            .iter()
            .any(|(m, n)| *m == module && n == name)
        {
            GlobalLookup::Rejected
        } else {
            GlobalLookup::Missing
        }
    }

    fn resolve_import(&self, from_module: ModuleId, import_name: &str) -> Option<ModuleId> {
        self.resolve_import(from_module, import_name)
    }

    fn is_type_public(&self, id: NamedTypeId) -> bool {
        match id {
            NamedTypeId::Struct(id) => self.struct_public[id.0],
            NamedTypeId::Enum(id) => self.enum_public[id.0],
        }
    }

    fn type_module(&self, id: NamedTypeId) -> ModuleId {
        match id {
            NamedTypeId::Struct(id) => self.struct_names[id.0].0.0,
            NamedTypeId::Enum(id) => self.enum_names[id.0].0.0,
        }
    }

    fn type_name(&self, id: NamedTypeId) -> &str {
        match id {
            NamedTypeId::Struct(id) => &self.struct_names[id.0].0.1,
            NamedTypeId::Enum(id) => &self.enum_names[id.0].0.1,
        }
    }

    fn type_arguments(&self, id: NamedTypeId) -> &[ResolvedType] {
        match id {
            NamedTypeId::Struct(id) => &self.struct_origins[id.0].arguments,
            NamedTypeId::Enum(id) => &self.enum_origins[id.0].arguments,
        }
    }
}

impl NamedTypeResolver for &[(String, StructId)] {
    fn lookup_named_type(&self, _module: ModuleId, name: &str) -> GlobalLookup<NamedTypeId> {
        match self.iter().find(|(candidate, _)| candidate == name) {
            Some((_, id)) => GlobalLookup::Found(NamedTypeId::Struct(*id)),
            None => GlobalLookup::Missing,
        }
    }
    fn resolve_import(&self, _from_module: ModuleId, _import_name: &str) -> Option<ModuleId> {
        None
    }
    fn is_type_public(&self, _id: NamedTypeId) -> bool {
        true
    }
    fn type_module(&self, _id: NamedTypeId) -> ModuleId {
        ModuleId(0)
    }
    fn type_name(&self, id: NamedTypeId) -> &str {
        let NamedTypeId::Struct(id) = id else {
            unreachable!("only structs in test resolver")
        };
        &self[id.0].0
    }
}

impl ResolvedGlobals {
    pub(crate) fn is_struct_public(&self, id: StructId) -> bool {
        self.struct_public.get(id.0).copied().unwrap_or(false)
    }

    pub(crate) fn is_function_public(&self, id: FunctionId) -> bool {
        self.function_public.get(id.0).copied().unwrap_or(false)
    }

    /// 宣言位置から、その定義自身の解決済みシグネチャを引きます。
    ///
    /// 本体走査はこちらを使います。名前で引くと、名前を索引から外した定義は型を失い、
    /// 同名の重複定義は互いのシグネチャを取り違えます。
    fn signature_at(&self, declaration: Span) -> Option<&FunctionSignature> {
        if let Some(id) = self.source_types.active {
            return self.signatures.get(id.0);
        }
        let index = self
            .signature_spans
            .iter()
            .position(|span| *span == declaration)?;
        self.signatures.get(index)
    }

    /// モジュールと関数名から解決済みシグネチャを引きます。
    fn signature_of_in(
        &self,
        module: ModuleId,
        name: &str,
    ) -> Option<(FunctionId, &FunctionSignature)> {
        let (_, id) = self
            .function_names
            .iter()
            .find(|((m, candidate), _)| *m == module && candidate == name)?;
        self.signatures.get(id.0).map(|sig| (*id, sig))
    }

    #[cfg(test)]
    pub(crate) fn signature_of(&self, name: &str) -> Option<&FunctionSignature> {
        self.signature_of_in(ModuleId(0), name).map(|(_, sig)| sig)
    }

    /// 解決済みの構造体スキーマ列を返します。
    pub(crate) fn schemas(&self) -> &[StructSchema] {
        &self.structs
    }

    pub(crate) fn lookup_module_function(
        &self,
        module: ModuleId,
        name: &str,
    ) -> GlobalLookup<(FunctionId, &FunctionSignature)> {
        match self.signature_of_in(module, name) {
            Some((id, signature)) => GlobalLookup::Found((id, signature)),
            None if self
                .rejected_function_names
                .iter()
                .any(|(m, n)| *m == module && n == name) =>
            {
                GlobalLookup::Rejected
            }
            None => GlobalLookup::Missing,
        }
    }

    pub(crate) fn lookup_module_struct(
        &self,
        module: ModuleId,
        name: &str,
    ) -> GlobalLookup<StructId> {
        match self
            .struct_names
            .iter()
            .find(|((m, candidate), _)| *m == module && candidate == name)
        {
            Some((_, id)) => GlobalLookup::Found(*id),
            None if self
                .rejected_struct_names
                .iter()
                .any(|(m, n)| *m == module && n == name) =>
            {
                GlobalLookup::Rejected
            }
            None => GlobalLookup::Missing,
        }
    }

    pub(crate) fn resolve_import(
        &self,
        from_module: ModuleId,
        import_name: &str,
    ) -> Option<ModuleId> {
        crate::ast::Import::resolve(&self.imports, from_module, import_name)
    }

    fn standard_integer_option(
        &self,
        expected: &ResolvedType,
        standard_module: ModuleId,
    ) -> Option<ResolvedType> {
        let ResolvedType::Enum(id) = expected else {
            return None;
        };
        let origin = self.enum_origins.get(id.0)?;
        let [argument] = origin.arguments.as_slice() else {
            return None;
        };
        let is_standard_option = self.type_declarations.iter().any(|declaration| {
            declaration.id == origin.declaration
                && declaration.module == standard_module
                && declaration.name == "Option"
        });
        (is_standard_option && argument.is_integer()).then(|| argument.clone())
    }

    fn standard_enum(
        &self,
        expected: &ResolvedType,
        standard_module: ModuleId,
    ) -> Option<(EnumId, &str, &EnumSchema)> {
        let ResolvedType::Enum(id) = expected else {
            return None;
        };
        let origin = self.enum_origins.get(id.0)?;
        let declaration = self
            .type_declarations
            .iter()
            .find(|declaration| declaration.id == origin.declaration)?;
        if declaration.module != standard_module {
            return None;
        }
        Some((*id, &declaration.name, self.enums.get(id.0)?))
    }

    fn standard_propagation(
        &self,
        expected: &ResolvedType,
        standard_module: ModuleId,
    ) -> Option<StandardPropagation> {
        let (enum_id, name, schema) = self.standard_enum(expected, standard_module)?;
        let (success, failure, payload) = match name {
            "Option" => ("Some", "None", PropagationFailure::None),
            "Result" => (
                "Ok",
                "Err",
                PropagationFailure::Error(schema.variant("Err")?.payload[0].ty.clone()),
            ),
            _ => return None,
        };
        Some(StandardPropagation {
            schema: PropagationEnum {
                enum_id,
                success_variant: schema.variant(success)?.id,
                failure_variant: schema.variant(failure)?.id,
            },
            failure: payload,
        })
    }

    fn standard_result(
        &self,
        expected: &ResolvedType,
        standard_module: ModuleId,
    ) -> Option<StandardResult> {
        let (enum_id, "Result", schema) = self.standard_enum(expected, standard_module)? else {
            return None;
        };
        Some(StandardResult {
            enum_id,
            ok_variant: schema.variant("Ok")?.id,
            err_variant: schema.variant("Err")?.id,
        })
    }
}

fn contains_non_pub_type_of(
    ty: &ResolvedType,
    module: ModuleId,
    resolver: &impl NamedTypeResolver,
) -> Option<NamedTypeId> {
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
                .find_map(|ty| contains_non_pub_type_of(ty, module, resolver));
        }
        ResolvedType::Function {
            parameters,
            return_type,
        } => {
            return parameters
                .iter()
                .chain(std::iter::once(&**return_type))
                .find_map(|ty| contains_non_pub_type_of(ty, module, resolver));
        }
        ResolvedType::Tuple(elements) => {
            return elements
                .iter()
                .find_map(|element| contains_non_pub_type_of(element, module, resolver));
        }
        ResolvedType::Array { element, .. } | ResolvedType::Slice { element, .. } => {
            return contains_non_pub_type_of(element, module, resolver);
        }
        _ => return None,
    };
    if resolver.type_module(id) == module && !resolver.is_type_public(id) {
        Some(id)
    } else {
        resolver
            .type_arguments(id)
            .iter()
            .find_map(|ty| contains_non_pub_type_of(ty, module, resolver))
    }
}

fn parameter_type_syntax<'a>(
    syntax: &'a TypeSyntax,
    abi: Option<FunctionAbi>,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(&'a TypeSyntax, TypePosition, ParameterPassing)> {
    parameter_type_syntax_with(syntax, abi, |_, _| false, diagnostics)
}

fn parameter_type_syntax_with<'a>(
    syntax: &'a TypeSyntax,
    abi: Option<FunctionAbi>,
    is_external_named_referent: impl Fn(Option<&str>, &str) -> bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<(&'a TypeSyntax, TypePosition, ParameterPassing)> {
    let TypeSyntax::Reference {
        amp_span,
        mut_span,
        referent,
        ..
    } = syntax
    else {
        return Some((
            syntax,
            signature_type_position(abi, SignatureSlot::Parameter),
            ParameterPassing::Value,
        ));
    };
    let slice = matches!(&**referent, TypeSyntax::Slice { .. });
    if abi == Some(FunctionAbi::Callback) {
        if mut_span.is_none() || slice {
            diagnostics.push(Diagnostic::new(
                "callback state must be a mutable object reference (`&mut T`), not a shared reference or slice",
                syntax.span(),
            ));
            return None;
        }
        return Some((
            referent,
            TypePosition::ReferenceTarget,
            ParameterPassing::Reference(ReferenceAccess::Mutable),
        ));
    }
    let external_reference = matches!(abi, Some(FunctionAbi::External | FunctionAbi::Exported))
        && (slice
            || matches!(
                &**referent,
                TypeSyntax::Named { name, module, arguments, .. }
                    if arguments.is_empty()
                        && ((module.is_none()
                            && primitive_type(name)
                                .is_some_and(|ty| ty.is_integer() || ty.is_c_int()))
                            || is_external_named_referent(module.as_deref(), name))
            ));
    if abi.is_some() && !external_reference {
        let message = if slice {
            "slice parameters cannot be used at the external C boundary"
        } else {
            "references cannot be used at the external C boundary"
        };
        diagnostics.push(Diagnostic::new(message, *amp_span));
        return None;
    }
    let access = if mut_span.is_some() {
        ReferenceAccess::Mutable
    } else {
        ReferenceAccess::Shared
    };
    Some((
        referent,
        if slice {
            TypePosition::SliceTarget(access)
        } else {
            signature_type_position(abi, SignatureSlot::ReferenceTarget)
        },
        ParameterPassing::Reference(access),
    ))
}

fn resolve_parameter_type(
    syntax: &TypeSyntax,
    abi: Option<FunctionAbi>,
    callback_state: bool,
    module: ModuleId,
    resolver: &impl NamedTypeResolver,
    diagnostics: &mut Vec<Diagnostic>,
) -> ParameterType {
    if callback_state {
        return c_callbacks::state_type_syntax(syntax, diagnostics).map_or(
            ParameterType {
                ty: ResolvedType::Unknown,
                passing: ParameterPassing::Value,
            },
            |(syntax, position, passing)| ParameterType {
                ty: resolve_type(syntax, position, module, resolver, diagnostics),
                passing,
            },
        );
    }
    if abi == Some(FunctionAbi::External) && matches!(syntax, TypeSyntax::Function { .. }) {
        return ParameterType {
            ty: c_callbacks::resolve_type(
                syntax,
                |syntax, position, diagnostics| {
                    resolve_type(syntax, position, module, resolver, diagnostics)
                },
                diagnostics,
            ),
            passing: ParameterPassing::Value,
        };
    }
    let is_external_named_referent = |qualifier: Option<&str>, name: &str| {
        let target = qualifier.map_or(Some(module), |alias| resolver.resolve_import(module, alias));
        target.is_some_and(|target| {
            matches!(
                resolver.opaque_type(target, name),
                Some(ResolvedType::OpaqueHandle(_))
            ) || matches!(
                resolver.lookup_named_type(target, name),
                GlobalLookup::Found(NamedTypeId::Struct(id)) if resolver.is_repr_c_struct(id)
            )
        })
    };
    let Some((syntax, position, passing)) =
        parameter_type_syntax_with(syntax, abi, is_external_named_referent, diagnostics)
    else {
        return ParameterType {
            ty: ResolvedType::Unknown,
            passing: ParameterPassing::Value,
        };
    };
    let ty = resolve_type(syntax, position, module, resolver, diagnostics);
    let parameter = ParameterType { ty, passing };
    parameter.assert_slice_passing();
    parameter
}

/// 構造体のフィールド型と関数シグネチャを解決します。
///
/// 解決に必要なのは `RawGlobalIndex` の**型名表だけ**です。解決済みのフィールド型も
/// シグネチャも要りません。もし収集passが解決済みシグネチャを返す形にすると、その解決が
/// 収集self自身を必要として循環します。名前と型を段で分けているのはそのためです。
fn resolve_globals(
    program: &Program,
    raw: &RawGlobalIndex,
    declarations: &mut DeclarationTypes,
    diagnostics: &mut Vec<Diagnostic>,
) -> (ResolvedGlobals, moves::MoveKinds) {
    let structs: Vec<StructSchema> = raw
        .struct_fields
        .iter()
        .enumerate()
        .map(|(index, fields)| {
            let (module, name) = &raw.struct_names[index].0;
            let is_pub = raw.struct_public[index] && *module != ModuleId(0);
            StructSchema {
                name: name.clone(),
                name_span: raw.struct_name_spans[index],
                fields: fields
                    .iter()
                    .map(|(field_name, syntax)| {
                        let ty = resolve_type(
                            syntax,
                            TypePosition::StructField,
                            *module,
                            raw,
                            diagnostics,
                        );
                        if is_pub
                            && let Some(leaked_id) =
                                contains_non_pub_type_of(&ty, *module, raw)
                        {
                            let leaked_name = raw.type_name(leaked_id);
                            diagnostics.push(Diagnostic::new(
                                format!("{} `{leaked_name}` is not public and cannot be used in a public declaration", leaked_id.kind()),
                                syntax.span(),
                            ));
                        }
                        declarations.register(field_name.token.span, ty.clone());
                        ResolvedStructField {
                            name: field_name.value.clone(),
                            name_span: field_name.token.span,
                            ty,
                        }
                    })
                    .collect(),
            }
        })
        .collect();

    let enums = tagged_unions::resolve_enums(raw, declarations, diagnostics);
    let mut move_kinds = moves::MoveKinds::of(program, &structs, &enums);
    move_kinds.refresh_validity(program, &structs, &enums, diagnostics);
    for (definition, schema) in raw.enum_definitions.iter().zip(&enums) {
        for (variant, resolved) in definition.variants.iter().zip(&schema.variants) {
            for (syntax, payload) in variant.payload.iter().zip(&resolved.payload) {
                move_kinds.check_aggregate_storage(syntax, &payload.ty, diagnostics);
                declarations.record_aggregate_uses(syntax, &payload.ty);
            }
        }
    }
    for (fields, schema) in raw.struct_fields.iter().zip(&structs) {
        for ((_, syntax), field) in fields.iter().zip(&schema.fields) {
            if move_kinds.contains_opaque(&field.ty) && move_kinds.type_is_valid(&field.ty) {
                diagnostics.push(moves::opaque_field_diagnostic(syntax.span()));
            }
            move_kinds.check_aggregate_storage(syntax, &field.ty, diagnostics);
            declarations.record_aggregate_uses(syntax, &field.ty);
        }
    }

    let mut function_public = Vec::new();
    let signatures = raw
        .raw_signatures
        .iter()
        .zip(&raw.function_name_spans)
        .map(|(signature, function_span)| {
            let is_pub = signature.checks_public_types();
            function_public.push(signature.is_public);
            let params: Vec<_> = signature
                .params
                .iter()
                .enumerate()
                .map(|(index, (pattern, syntax))| {
                    let mut parameter = if signature.rejected_lengths[index] {
                        ParameterType { ty: ResolvedType::Unknown, passing: ParameterPassing::Value }
                    } else {
                        resolve_parameter_type(syntax, signature.abi_kind, signature.callback_data[index].is_some(), signature.module, raw, diagnostics)
                    };
                    closures::check_signature(syntax, &mut parameter.ty, &|ty| !move_kinds.contains_move(ty), diagnostics);
                    let ty = &parameter.ty;
                    c_callbacks::check_type(syntax, ty, |syntax, ty, is_return, passing, diagnostics| {
                        let invalid_storage = move_kinds.check_aggregate_storage(syntax, ty, diagnostics);
                        if !invalid_storage && passing == ParameterPassing::Value {
                            let slot = if is_return { SignatureSlot::Return } else { SignatureSlot::Parameter };
                            validate_abi_type(ty, FunctionAbi::Callback, slot, syntax.span(), raw.abi_metadata(ty), &move_kinds, diagnostics);
                        }
                    }, diagnostics);
                    if is_pub
                        && let Some(leaked_id) =
                            contains_non_pub_type_of(ty, signature.module, raw)
                    {
                        let leaked_name = raw.type_name(leaked_id);
                        diagnostics.push(Diagnostic::new(
                            format!("{} `{leaked_name}` is not public and cannot be used in a public declaration", leaked_id.kind()),
                            syntax.span(),
                        ));
                    }
                    let invalid_storage = move_kinds.check_aggregate_storage(syntax, ty, diagnostics);
                    declarations.record_aggregate_uses(syntax, ty);
                    if let Some(kind) = signature.abi_kind.filter(|kind| {
                        !invalid_storage && signature.callback_data[index].is_none() && !(*kind == FunctionAbi::Callback && parameter.passing != ParameterPassing::Value)
                    }) {
                        validate_abi_type(ty, kind, SignatureSlot::of_parameter(parameter.passing), syntax.span(), raw.abi_metadata(ty), &move_kinds, diagnostics);
                    }
                    if let Some(name) = pattern.binding_name() {
                        declarations.register(name.token.span, ty.clone());
                    }
                    parameter
                })
                .collect();
            c_callbacks::check_bindings(signature, &params, diagnostics);
            let return_type = resolve_return_type(
                signature.return_type.as_ref(),
                signature.abi_kind,
                signature.module,
                raw,
                diagnostics,
            );
            if is_pub
                && let Some(leaked_id) =
                    contains_non_pub_type_of(&return_type, signature.module, raw)
            {
                let leaked_name = raw.type_name(leaked_id);
                let span = signature
                    .return_type
                    .as_ref()
                    .map_or(*function_span, TypeSyntax::span);
                diagnostics.push(Diagnostic::new(
                    format!("{} `{leaked_name}` is not public and cannot be used in a public declaration", leaked_id.kind()),
                    span,
                ));
            }
            let invalid_storage = signature.return_type.as_ref()
                .is_some_and(|syntax| {
                    declarations.record_aggregate_uses(syntax, &return_type);
                    move_kinds.check_aggregate_storage(syntax, &return_type, diagnostics)
                });
            if let Some(kind) = signature.abi_kind.filter(|_| !invalid_storage) {
                validate_abi_type(
                    &return_type,
                    kind,
                    SignatureSlot::Return,
                    signature
                        .return_type
                        .as_ref()
                        .map_or(*function_span, TypeSyntax::span),
                    raw.abi_metadata(&return_type),
                    &move_kinds,
                    diagnostics,
                );
            }
            declarations.register(*function_span, return_type.clone());
            FunctionSignature {
                params,
                return_type,
            }
        })
        .collect();

    // 索引へ載せなかった宣言も、書かれた型は解決して診断する。名前を索引から外すのは
    // 参照の引き当てを止めるためであって、その宣言が書いた型を見逃すためではない。
    for (module, syntax) in &raw.unindexed_field_types {
        let ty = resolve_type(syntax, TypePosition::StructField, *module, raw, diagnostics);
        move_kinds.check_aggregate_storage(syntax, &ty, diagnostics);
    }

    let mut globals = ResolvedGlobals {
        string: None,
        array: None,
        io: None,
        alloc: None,
        callback_functions: c_callbacks::definition_ids(&raw.raw_signatures),
        extern_layouts: raw.extern_layouts.clone(),
        nullable_opaque_returns: HashMap::new(),
        opaque: raw.opaque.clone(),
        type_impl_headers: raw.type_impl_headers.clone(),
        traits: traits::TraitTable::new(raw.trait_names.clone()),
        function_bounds: Vec::new(),
        invalid_function_bounds: HashSet::new(),
        has_prior_diagnostics: false,
        constants: Default::default(),
        array_lengths: raw.array_lengths.clone(),
        type_declarations: Vec::new(),
        struct_origins: structs
            .iter()
            .map(|schema| generic_types::ConcreteOrigin {
                declaration: generic_types::NamedTypeDeclId::Struct(
                    program
                        .structs
                        .iter()
                        .position(|definition| definition.name.token.span == schema.name_span)
                        .expect("each schema has a source declaration"),
                ),
                arguments: Vec::new(),
            })
            .collect(),
        enum_origins: enums
            .iter()
            .map(|schema| generic_types::ConcreteOrigin {
                declaration: generic_types::NamedTypeDeclId::Enum(
                    program
                        .enums
                        .iter()
                        .position(|definition| definition.name.token.span == schema.name_span)
                        .expect("each schema has a source declaration"),
                ),
                arguments: Vec::new(),
            })
            .collect(),
        source_types: generic_types::SourceTypeUses::default(),
        enums,
        enum_names: raw
            .enum_definitions
            .iter()
            .enumerate()
            .map(|(i, definition)| {
                (
                    (definition.module, definition.name.value.clone()),
                    EnumId(i),
                )
            })
            .collect(),
        enum_public: raw
            .enum_definitions
            .iter()
            .map(|definition| definition.public.is_some())
            .collect(),
        rejected_enum_names: raw.rejected_enum_names.clone(),
        structs,
        struct_names: raw.struct_names.clone(),
        struct_public: raw.struct_public.clone(),
        function_names: raw.function_names.clone(),
        function_public,
        signature_spans: raw.function_name_spans.clone(),
        rejected_struct_names: raw.rejected_struct_names.clone(),
        rejected_function_names: raw.rejected_function_names.clone(),
        signatures,
        imports: raw.imports.clone(),
    };
    globals.traits.type_functions = traits::resolve_type_impls(
        program,
        &raw.type_impl_headers,
        &raw.type_names,
        |implementation| {
            let TypeSyntax::Named { name, .. } = &implementation.self_type else {
                unreachable!("eligible type impl headers name their type");
            };
            match raw.lookup_named_type(implementation.module, name) {
                GlobalLookup::Found(id) => Some(id.resolved()),
                _ => None,
            }
        },
        diagnostics,
    );
    globals.resolve_traits(program, &move_kinds, diagnostics);
    globals.resolve_function_bounds(program, diagnostics);
    (globals, move_kinds)
}

/// 受理した `#[repr(C)]` structの名前・field名・field型を検証します。
///
/// 全宣言の収集と型解決が済んでから行うので、31文字衝突は宣言順に依存しません。
/// `classify_rejected` は収集時の宣言名検査とfieldの重複検査が済ませているため重ねません。
fn validate_repr_c_structs(
    program: &Program,
    raw: &RawGlobalIndex,
    globals: &ResolvedGlobals,
    move_kinds: &moves::MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let definitions: Vec<_> = raw
        .struct_names
        .iter()
        .enumerate()
        .filter_map(|(index, ((module, name), _))| {
            Some(ReprCStruct {
                module: *module,
                name,
                span: raw.struct_name_spans[index],
                attribute: raw.struct_repr_c[index]?,
                fields: raw.struct_fields[index]
                    .iter()
                    .map(|(name, syntax)| (name, syntax))
                    .collect(),
                schema: &globals.structs[index],
            })
        })
        .collect();
    let type_names: Vec<_> = raw
        .struct_names
        .iter()
        .map(|((module, name), _)| (*module, name.as_str()))
        .collect();
    validate_repr_c_definitions(
        program,
        &definitions,
        &type_names,
        &|id| raw.struct_repr_c[id.0].is_some(),
        &|_| false,
        move_kinds,
        diagnostics,
    );
}

struct ReprCStruct<'a> {
    module: ModuleId,
    name: &'a str,
    span: Span,
    attribute: Span,
    fields: Vec<(&'a Identifier, &'a TypeSyntax)>,
    schema: &'a StructSchema,
}

fn validate_repr_c_definitions(
    program: &Program,
    definitions: &[ReprCStruct<'_>],
    type_names: &[(ModuleId, &str)],
    is_repr_c: &impl Fn(StructId) -> bool,
    contains_generic: &impl Fn(&ResolvedType) -> bool,
    move_kinds: &moves::MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for definition in definitions {
        let struct_module = &definition.module;
        let name = definition.name;
        let span = definition.span;
        let mut report = |message: String| diagnostics.push(Diagnostic::new(message, span));

        if !is_portable_c_spelling(name) {
            report(format!(
                "`#[repr(C)]` struct name `{name}` must be ASCII letters, digits and underscores, start with a letter and be at most 31 characters"
            ));
        } else if crate::cmacros::is_standard_macro_name(name) {
            report(format!(
                "`#[repr(C)]` struct name `{name}` is a macro name from a C standard header"
            ));
        } else if is_remapped(name, NamePosition::FileScope) {
            report(format!(
                "`#[repr(C)]` struct name `{name}` is renamed in the generated C and cannot keep its spelling"
            ));
        } else if name == "main" {
            // 同名の別宣言があれば、その宣言との既存の衝突診断が既に出ている。
            let main_declarations = program
                .structs
                .iter()
                .filter(|s| {
                    s.name.value == "main"
                        && (s.module == *struct_module || program.imports.is_empty())
                })
                .count()
                + program
                    .functions
                    .iter()
                    .filter(|f| {
                        f.owner == FunctionOwner::TopLevel
                            && f.name.value == "main"
                            && (f.module == *struct_module || program.imports.is_empty())
                    })
                    .count()
                + program
                    .extern_functions
                    .iter()
                    .filter(|f| {
                        f.name.value == "main"
                            && (f.module == *struct_module || program.imports.is_empty())
                    })
                    .count();
            if main_declarations == 1 {
                report(
                    "`#[repr(C)]` struct name `main` conflicts with the C `main` function"
                        .to_string(),
                );
            }
        }

        // 同一module内の名前との31文字衝突を検査する（moduleをまたぐ固定名同士の衝突は読み込み順で検査）
        let same_module_names: Vec<&str> = program
            .functions
            .iter()
            .filter(|f| f.module == *struct_module || program.imports.is_empty())
            .map(|f| &f.name)
            .chain(
                program
                    .extern_functions
                    .iter()
                    .filter(|f| f.module == *struct_module || program.imports.is_empty())
                    .map(|f| &f.name),
            )
            .map(|name| name.value.as_str())
            .chain(
                type_names
                    .iter()
                    .filter(|(m, _)| *m == *struct_module || program.imports.is_empty())
                    .map(|(_, name)| *name),
            )
            .collect();

        if same_module_names.iter().any(|other| {
            *other != name
                && !is_remapped(other, NamePosition::FileScope)
                && other
                    .chars()
                    .take(PORTABLE_EXTERNAL_IDENTIFIER_CHARS)
                    .eq(name.chars())
        }) {
            report(format!(
                "`#[repr(C)]` struct `{name}` conflicts with another name in the first 31 characters"
            ));
        }

        let fields = &definition.fields;
        let contains_move =
            program.structs.iter().any(|definition| {
                definition.name.token.span == span && definition.move_span.is_some()
            }) || definition.schema.fields.iter().any(|field| {
                matches!(field.ty, ResolvedType::Struct(_))
                    && move_kinds.contains_move(&field.ty)
                    && !move_kinds.contains_enum(&field.ty)
            });
        if contains_move {
            diagnostics.push(Diagnostic::new(
                "`#[repr(C)]` structs cannot be or contain move types",
                definition.attribute,
            ));
        } else if fields.is_empty() {
            report(format!(
                "`#[repr(C)]` struct `{name}` must have at least one field"
            ));
        }
        for (index, (field, syntax)) in fields.iter().enumerate() {
            validate_repr_c_field_name(field, diagnostics);
            if let Some(resolved) = definition.schema.fields.get(index) {
                validate_repr_c_field(
                    syntax,
                    &resolved.ty,
                    is_repr_c,
                    contains_generic,
                    move_kinds,
                    diagnostics,
                );
            }
        }
    }
}

fn validate_repr_c_field_name(field: &Identifier, diagnostics: &mut Vec<Diagnostic>) {
    let name = field.value.as_str();
    let problem = if classify_rejected(name, NamePosition::Member).is_some() {
        None
    } else if !is_portable_c_spelling(name) {
        Some(
            "must be ASCII letters, digits and underscores, start with a letter and be at most 31 characters",
        )
    } else if crate::cmacros::is_standard_macro_name(name) {
        Some("is a macro name from a C standard header")
    } else if is_remapped(name, NamePosition::Member) {
        Some("is renamed in the generated C and cannot keep its spelling")
    } else {
        None
    };
    if let Some(problem) = problem {
        diagnostics.push(Diagnostic::new(
            format!("`#[repr(C)]` field name `{name}` {problem}"),
            field.token.span,
        ));
    }
}

const REPR_C_FIELD_TYPE: &str = "`#[repr(C)]` struct fields must be fixed-width integers, f32, f64, bool or `#[repr(C)]` structs";
const REPR_C_GENERIC_FIELD: &str = "generic types cannot be used in `#[repr(C)]` struct fields";

// スキーマに残らないフィールドでは、内部格納の解禁で失われる Unit の診断だけを補う。
fn validate_unindexed_repr_c_unit(syntax: &TypeSyntax, diagnostics: &mut Vec<Diagnostic>) {
    fn violation(syntax: &TypeSyntax) -> Option<&'static str> {
        match syntax {
            TypeSyntax::Array { element, .. } => violation(element),
            TypeSyntax::Named {
                module: None, name, ..
            } if name == "Unit" => Some(REPR_C_FIELD_TYPE),
            TypeSyntax::Named { arguments, .. } => arguments
                .iter()
                .find_map(violation)
                .map(|_| REPR_C_GENERIC_FIELD),
            _ => None,
        }
    }

    if let Some(message) = violation(syntax) {
        diagnostics.push(Diagnostic::new(message, syntax.span()));
    }
}

fn validate_repr_c_field(
    syntax: &TypeSyntax,
    ty: &ResolvedType,
    is_repr_c: &impl Fn(StructId) -> bool,
    contains_generic: &impl Fn(&ResolvedType) -> bool,
    move_kinds: &moves::MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if contains_generic(ty) {
        diagnostics.push(Diagnostic::new(REPR_C_GENERIC_FIELD, syntax.span()));
        return;
    }
    let accepted = match ty {
        ResolvedType::Int { .. }
        | ResolvedType::Float(_)
        | ResolvedType::Bool
        | ResolvedType::Unknown => true,
        ResolvedType::Struct(id) => is_repr_c(*id),
        _ => false,
    };
    let enum_value = matches!(ty, ResolvedType::Enum(_) | ResolvedType::Struct(_))
        && move_kinds.contains_enum(ty);
    if !accepted && (!move_kinds.contains_move(ty) || enum_value) {
        diagnostics.push(Diagnostic::new(REPR_C_FIELD_TYPE, syntax.span()));
    }
}

/// C との境界で名前と属性を調べる型です。スライスでは要素を指します。
fn abi_named_type(ty: &ResolvedType) -> &ResolvedType {
    match ty {
        ResolvedType::Slice { element, .. } => element,
        _ => ty,
    }
}

/// `abi_named_type` が指す型の情報です。
struct AbiTypeMetadata<'a> {
    name: Option<&'a str>,
    repr_c: bool,
    generic: bool,
}

impl RawGlobalIndex {
    fn abi_metadata(&self, ty: &ResolvedType) -> AbiTypeMetadata<'_> {
        let id = match abi_named_type(ty) {
            ResolvedType::Struct(id) => Some(*id),
            _ => None,
        };
        AbiTypeMetadata {
            name: id.map(|id| self.struct_names[id.0].0.1.as_str()),
            repr_c: id.is_some_and(|id| self.struct_repr_c[id.0].is_some()),
            generic: false,
        }
    }
}

fn validate_abi_type(
    ty: &ResolvedType,
    kind: FunctionAbi,
    slot: SignatureSlot,
    span: Span,
    metadata: AbiTypeMetadata<'_>,
    move_kinds: &moves::MoveKinds,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let external = kind == FunctionAbi::External;
    let is_return = slot == SignatureSlot::Return;
    let undeclared_struct = || {
        format!(
            "struct `{}` must be declared with `#[repr(C)]` to be used in {} function types",
            metadata.name.expect("struct ABI metadata must have a name"),
            kind.label()
        )
    };
    match ty {
        ResolvedType::OpaqueHandle(_) if external || slot == SignatureSlot::ReferenceTarget => {
            return;
        }
        ResolvedType::Slice { element, .. } => {
            let message = match element.as_ref() {
                ResolvedType::Int { .. } | ResolvedType::CInt(CIntKind::Char) => return,
                ResolvedType::Struct(_) if metadata.repr_c => return,
                ResolvedType::Struct(_) if !metadata.generic => undeclared_struct(),
                _ => "external C slice elements must be fixed-width integers, `c_char` or `#[repr(C)]` structs".to_owned(),
            };
            diagnostics.push(Diagnostic::new(message, span));
            return;
        }
        ResolvedType::CCallback { .. } | ResolvedType::Str if external && !is_return => return,
        _ => {}
    }
    let kind = kind.label();
    if metadata.generic {
        diagnostics.push(Diagnostic::new(
            format!(
                "generic types cannot be used in {kind} function types at the external C boundary"
            ),
            span,
        ));
        return;
    }
    if move_kinds.contains_move(ty) && !move_kinds.contains_enum(ty) {
        diagnostics.push(Diagnostic::new(
            format!(
                "move types cannot be used in {kind} function types at the external C boundary"
            ),
            span,
        ));
        return;
    }
    let message = match ty {
        ResolvedType::Int { .. }
        | ResolvedType::CInt(_)
        | ResolvedType::Float(_)
        | ResolvedType::Bool
        | ResolvedType::Unknown => return,
        ResolvedType::Unit if is_return => return,
        ResolvedType::Function { .. } => format!(
            "function types cannot be used in {kind} function signatures at the external C boundary"
        ),
        ResolvedType::Struct(_) if metadata.repr_c => return,
        ResolvedType::Struct(_) => undeclared_struct(),
        _ => format!(
            "{kind} function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)"
        ),
    };
    diagnostics.push(Diagnostic::new(message, span));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FixedKind {
    External(FunctionId),
    Exported(FunctionId),
    ReprC,
}

struct FixedDecl {
    module: ModuleId,
    name: String,
    span: Span,
    kind: FixedKind,
}

fn collect_fixed_declarations(
    program: &Program,
    rejected_functions: &[(ModuleId, String)],
    repr_c: Vec<FixedDecl>,
) -> Vec<FixedDecl> {
    let mut decls: Vec<FixedDecl> = Vec::new();

    for (ext_idx, ext) in program.extern_functions.iter().enumerate() {
        if rejected_functions
            .iter()
            .any(|(m, n)| *m == ext.module && n == &ext.name.value)
        {
            continue;
        }
        let func_id = FunctionId(program.functions.len() + ext_idx);
        decls.push(FixedDecl {
            module: ext.module,
            name: ext.name.value.clone(),
            span: ext.name.token.span,
            kind: FixedKind::External(func_id),
        });
    }

    for (f_idx, f) in program.functions.iter().enumerate() {
        if f.export.is_none() {
            continue;
        }
        if rejected_functions
            .iter()
            .any(|(m, n)| *m == f.module && n == &f.name.value)
        {
            continue;
        }
        let func_id = FunctionId(f_idx);
        decls.push(FixedDecl {
            module: f.module,
            name: f.name.value.clone(),
            span: f.name.token.span,
            kind: FixedKind::Exported(func_id),
        });
    }

    decls.extend(repr_c);

    decls.sort_by_key(|d| (d.module.0, d.span.start));
    decls
}

fn fixed_conflict_message(prev: FixedKind, current: FixedKind, name: &str) -> String {
    match (prev, current) {
        (FixedKind::External(_), FixedKind::Exported(_)) => {
            format!(
                "exported function `{name}` conflicts with an external function of the same name"
            )
        }
        (FixedKind::Exported(_), FixedKind::External(_)) => {
            format!(
                "extern \"C\" function `{name}` conflicts with an exported function of the same name"
            )
        }
        (FixedKind::Exported(_), FixedKind::Exported(_)) => {
            format!("exported function `{name}` conflicts with an earlier exported function")
        }
        (FixedKind::ReprC, FixedKind::ReprC) => {
            format!("`#[repr(C)]` struct `{name}` conflicts with an earlier `#[repr(C)]` struct")
        }
        (FixedKind::ReprC, FixedKind::External(_)) => {
            format!(
                "extern \"C\" function `{name}` conflicts with a `#[repr(C)]` struct of the same name"
            )
        }
        (FixedKind::ReprC, FixedKind::Exported(_)) => {
            format!(
                "exported function `{name}` conflicts with a `#[repr(C)]` struct of the same name"
            )
        }
        (FixedKind::External(_), FixedKind::ReprC) => {
            format!(
                "`#[repr(C)]` struct `{name}` conflicts with an external function of the same name"
            )
        }
        (FixedKind::Exported(_), FixedKind::ReprC) => {
            format!(
                "`#[repr(C)]` struct `{name}` conflicts with an exported function of the same name"
            )
        }
        (FixedKind::External(_), FixedKind::External(_)) => unreachable!(),
    }
}

/// 全moduleの固定名（extern "C"・#[export]・#[repr(C)]）を集めて検証し、
/// 同一シグネチャの extern "C" を統合します。
fn validate_and_merge_fixed_names(
    program: &Program,
    rejected_functions: &[(ModuleId, String)],
    repr_c: Vec<FixedDecl>,
    signatures: &[FunctionSignature],
    extern_layouts: &HashMap<FunctionId, ExternCLayout>,
    diagnostics: &mut Vec<Diagnostic>,
) -> MergedExterns {
    let mut merged = MergedExterns::default();
    let decls = collect_fixed_declarations(program, rejected_functions, repr_c);

    // 固定名は既存の規則（is_portable_c_spelling）により31文字以下に制限されているため、
    // 先頭31文字の一致検査は完全一致検査と等価になり、プレフィックス衝突の個別検査は不要です。
    for (i, current) in decls.iter().enumerate() {
        for prev in &decls[..i] {
            if prev.module == current.module || prev.name != current.name {
                continue;
            }

            if let (FixedKind::External(prev_id), FixedKind::External(curr_id)) =
                (prev.kind, current.kind)
            {
                let prev_sig = &signatures[prev_id.0];
                let curr_sig = &signatures[curr_id.0];
                if prev_sig == curr_sig
                    && extern_layouts.get(&prev_id) == extern_layouts.get(&curr_id)
                {
                    let canonical_prev = merged.canonical(prev_id);
                    merged.merge(curr_id, canonical_prev);
                } else {
                    diagnostics.push(Diagnostic::new(
                        format!(
                            "extern \"C\" function `{}` has a conflicting signature with an earlier declaration",
                            current.name
                        ),
                        current.span,
                    ));
                }
            } else {
                diagnostics.push(Diagnostic::new(
                    fixed_conflict_message(prev.kind, current.kind, &current.name),
                    current.span,
                ));
            }
            break;
        }
    }

    merged
}

/// 戻り値型を解決します。
///
/// 型注釈の省略は明示的な `Unit` と同じ型へ正規化します。両者を意味の上で区別しないので、
/// Cの表記も後段で同じものになります。
fn resolve_return_type(
    syntax: Option<&TypeSyntax>,
    abi: Option<FunctionAbi>,
    module: ModuleId,
    resolver: &impl NamedTypeResolver,
    diagnostics: &mut Vec<Diagnostic>,
) -> ResolvedType {
    match syntax {
        None => ResolvedType::Unit,
        Some(syntax) => resolve_type(
            syntax,
            signature_type_position(abi, SignatureSlot::Return),
            module,
            resolver,
            diagnostics,
        ),
    }
}

/// 書かれた型注釈を解決済みの型へ変換します。
///
/// 解決に失敗した位置は `Unknown` を返し、診断はその位置に1件だけ出します。上位の型へ
/// 重ねて報告しないので、入れ子配列の内側が壊れていても診断は内側の1件で終わります。
///
/// 配列長の上限は構文入口が既に検査済みなので、ここでは重ねて検査しません。0の拒否だけが
/// この層の責務です。
pub(crate) fn resolve_type(
    syntax: &TypeSyntax,
    position: TypePosition,
    module: ModuleId,
    resolver: &impl NamedTypeResolver,
    diagnostics: &mut Vec<Diagnostic>,
) -> ResolvedType {
    if resolver.ignores_type(syntax.span())
        || !tuple_position_allowed(position, syntax, diagnostics)
    {
        return ResolvedType::Unknown;
    }
    if let Some(ty) = resolver.source_type(syntax.span()) {
        return ty.clone();
    }
    match syntax {
        TypeSyntax::Function {
            parameters,
            return_type,
            span,
        } => {
            if !closures::position_allowed(position, *span, diagnostics) {
                return ResolvedType::Unknown;
            }
            let parameters: Vec<_> = parameters
                .iter()
                .map(|syntax| {
                    resolve_type(
                        syntax,
                        TypePosition::ClosureParameter,
                        module,
                        resolver,
                        diagnostics,
                    )
                })
                .collect();
            let return_type = resolve_type(
                return_type,
                TypePosition::ClosureReturn,
                module,
                resolver,
                diagnostics,
            );
            if parameters.iter().any(ResolvedType::contains_unknown)
                || return_type.contains_unknown()
            {
                ResolvedType::Unknown
            } else {
                ResolvedType::Function {
                    parameters,
                    return_type: Box::new(return_type),
                }
            }
        }
        TypeSyntax::Slice { element, span } => {
            let TypePosition::SliceTarget(access) = position else {
                diagnostics.push(Diagnostic::new(
                    "slice types are only allowed as shared function parameter referents",
                    *span,
                ));
                return ResolvedType::Unknown;
            };
            let element = resolve_type(
                element,
                TypePosition::SliceElement,
                module,
                resolver,
                diagnostics,
            );
            if element.contains_unknown() {
                ResolvedType::Unknown
            } else {
                ResolvedType::Slice {
                    element: Box::new(element),
                    access,
                }
            }
        }
        TypeSyntax::Reference { amp_span, .. } => {
            let message = if matches!(
                position,
                TypePosition::ReferenceTarget | TypePosition::ExternReferenceTarget
            ) {
                "references to references are not allowed"
            } else {
                "reference types are only allowed as function parameter types"
            };
            diagnostics.push(Diagnostic::new(message, *amp_span));
            ResolvedType::Unknown
        }
        TypeSyntax::Named {
            module: Some(mod_name),
            name,
            span,
            ..
        } => {
            if let Some(target_module) = resolver.resolve_import(module, mod_name) {
                if let Some(ty) = resolver.opaque_type(target_module, name) {
                    return ty;
                }
                match resolver.lookup_named_type(target_module, name) {
                    GlobalLookup::Found(id) => {
                        if !resolver.is_type_public(id) {
                            diagnostics.push(Diagnostic::new(
                                format!(
                                    "{} `{name}` is not public in module `{mod_name}`",
                                    id.kind()
                                ),
                                *span,
                            ));
                            ResolvedType::Unknown
                        } else {
                            id.resolved()
                        }
                    }
                    GlobalLookup::Rejected => ResolvedType::Unknown,
                    GlobalLookup::Missing => {
                        diagnostics.push(Diagnostic::new(
                            format!("undefined type name `{name}`"),
                            *span,
                        ));
                        ResolvedType::Unknown
                    }
                }
            } else {
                diagnostics.push(Diagnostic::new(
                    format!("unknown module `{mod_name}`"),
                    Span::new(span.start, span.start + mod_name.len()),
                ));
                ResolvedType::Unknown
            }
        }
        TypeSyntax::Named { name, span, .. } => {
            resolve_named(name, *span, position, module, resolver, diagnostics)
        }
        TypeSyntax::Tuple { elements, .. } => {
            let elements: Vec<_> = elements
                .iter()
                .map(|element| {
                    resolve_type(
                        element,
                        TypePosition::TupleElement,
                        module,
                        resolver,
                        diagnostics,
                    )
                })
                .collect();
            if elements.iter().any(ResolvedType::contains_unknown) {
                ResolvedType::Unknown
            } else {
                ResolvedType::Tuple(elements)
            }
        }
        TypeSyntax::Array {
            element, length, ..
        } => {
            let element_type = resolve_type(
                element,
                position.array_element(),
                module,
                resolver,
                diagnostics,
            );

            let Some(length) = const_eval::array_length(
                *length,
                resolver.array_length(length.span()),
                diagnostics,
            ) else {
                return ResolvedType::Unknown;
            };

            if element_type == ResolvedType::Unknown {
                return ResolvedType::Unknown;
            }

            ResolvedType::Array {
                element: Box::new(element_type),
                length,
            }
        }
    }
}

pub(super) fn tuple_position_allowed(
    position: TypePosition,
    syntax: &TypeSyntax,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    if matches!(
        position,
        TypePosition::Parameter
            | TypePosition::BoundaryParameter
            | TypePosition::ReturnType
            | TypePosition::BoundaryReturn
            | TypePosition::LetAnnotation
            | TypePosition::TupleElement
            | TypePosition::ArrayElement
            | TypePosition::LocalArrayElement
            | TypePosition::SliceElement
            | TypePosition::ClosureParameter
            | TypePosition::ClosureReturn
    ) {
        return true;
    }
    match syntax {
        TypeSyntax::Tuple { span, .. } => {
            diagnostics.push(Diagnostic::new(
                "tuple types are only supported in ordinary value declarations",
                *span,
            ));
            false
        }
        TypeSyntax::Array { element, .. } => tuple_position_allowed(position, element, diagnostics),
        TypeSyntax::Reference { referent, .. } => {
            tuple_position_allowed(position, referent, diagnostics)
        }
        TypeSyntax::Slice { element, .. } => {
            tuple_position_allowed(TypePosition::ArrayElement, element, diagnostics)
        }
        TypeSyntax::Named { .. } | TypeSyntax::Function { .. } => true,
    }
}

fn resolve_named(
    name: &str,
    span: Span,
    position: TypePosition,
    module: ModuleId,
    resolver: &impl NamedTypeResolver,
    diagnostics: &mut Vec<Diagnostic>,
) -> ResolvedType {
    if let Some(primitive) = primitive_type(name) {
        if primitive == ResolvedType::StrView && !position.allows_strview() {
            diagnostics.push(Diagnostic::new(
                "`strview` is only allowed as a function parameter type",
                span,
            ));
            return ResolvedType::Unknown;
        }
        if let ResolvedType::CInt(kind) = primitive
            && !position.allows_c_int(kind)
        {
            diagnostics.push(c_int_position_diagnostic(name, span));
            return ResolvedType::Unknown;
        }
        return primitive;
    }

    if name == "Unit" {
        if !position.allows_unit() {
            diagnostics.push(Diagnostic::new(
                "`Unit` is not allowed in this type position".to_string(),
                span,
            ));
            return ResolvedType::Unknown;
        }
        return ResolvedType::Unit;
    }

    if name == "void" {
        diagnostics.push(Diagnostic::new(
            "`void` is not a Cytlus type name".to_string(),
            span,
        ));
        return ResolvedType::Unknown;
    }

    if let Some(ty) = resolver.opaque_type(module, name) {
        return ty;
    }
    match resolver.lookup_named_type(module, name) {
        GlobalLookup::Found(id) => return id.resolved(),
        GlobalLookup::Rejected => return ResolvedType::Unknown,
        GlobalLookup::Missing => {}
    }

    diagnostics.push(Diagnostic::new(
        format!("undefined type name `{name}`"),
        span,
    ));
    ResolvedType::Unknown
}

fn primitive_type(name: &str) -> Option<ResolvedType> {
    let int = |width, signed| Some(ResolvedType::Int { width, signed });
    match name {
        "i8" => int(IntWidth::W8, true),
        "i16" => int(IntWidth::W16, true),
        "i32" => int(IntWidth::W32, true),
        "i64" => int(IntWidth::W64, true),
        "u8" => int(IntWidth::W8, false),
        "u16" => int(IntWidth::W16, false),
        "u32" => int(IntWidth::W32, false),
        "u64" => int(IntWidth::W64, false),
        "f32" => Some(ResolvedType::Float(FloatWidth::F32)),
        "f64" => Some(ResolvedType::Float(FloatWidth::F64)),
        "bool" => Some(ResolvedType::Bool),
        "str" => Some(ResolvedType::Str),
        "strview" => Some(ResolvedType::StrView),
        "char" => Some(ResolvedType::Char),
        "c_char" => Some(ResolvedType::CInt(CIntKind::Char)),
        "c_schar" => Some(ResolvedType::CInt(CIntKind::SChar)),
        "c_uchar" => Some(ResolvedType::CInt(CIntKind::UChar)),
        "c_short" => Some(ResolvedType::CInt(CIntKind::Short)),
        "c_ushort" => Some(ResolvedType::CInt(CIntKind::UShort)),
        "c_int" => Some(ResolvedType::CInt(CIntKind::Int)),
        "c_uint" => Some(ResolvedType::CInt(CIntKind::UInt)),
        "c_long" => Some(ResolvedType::CInt(CIntKind::Long)),
        "c_ulong" => Some(ResolvedType::CInt(CIntKind::ULong)),
        "c_longlong" => Some(ResolvedType::CInt(CIntKind::LongLong)),
        "c_ulonglong" => Some(ResolvedType::CInt(CIntKind::ULongLong)),
        "size_t" => Some(ResolvedType::CInt(CIntKind::SizeT)),
        _ => None,
    }
}

/// lexerのキーワードではない組み込み型名です。宣言名には使わせません。
pub(super) fn is_reserved_type_name(name: &str) -> bool {
    matches!(name, "Unit" | "str" | "char" | "strview")
}

fn is_c_int_type_name(name: &str) -> bool {
    CIntKind::ALL.iter().any(|kind| kind.cytlus_name() == name)
}

fn report_reserved_type_name(name: &Identifier, kind: &str, diagnostics: &mut Vec<Diagnostic>) {
    diagnostics.push(Diagnostic::new(
        format!(
            "reserved type name `{}` cannot be used as a {kind} name",
            name.value
        ),
        name.token.span,
    ));
}

/// 宣言位置を鍵にした解決済み型の表です。
///
/// 鍵は型注釈ではなく**宣言の名前**の位置です。戻り値型が省略された関数には型注釈の位置が
/// 無いので、注釈を鍵にすると省略時に引けなくなります。名前はどの宣言位置にも必ずあります。
///
/// 生成側はここから宣言を組み立てます。引けない鍵が来たのは表の構築漏れなので、既定値を
/// 黙って返さずに落とします。
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct DeclarationTypes {
    entries: Vec<(Span, ResolvedType)>,
    aggregate_uses: Vec<(Span, ResolvedType)>,
}

impl DeclarationTypes {
    pub(crate) fn register(&mut self, declaration: Span, ty: ResolvedType) {
        self.entries.push((declaration, ty));
    }

    fn record_aggregate_uses(&mut self, syntax: &TypeSyntax, ty: &ResolvedType) {
        match (syntax, ty) {
            (TypeSyntax::Reference { referent, .. }, _) => self.record_aggregate_uses(referent, ty),
            (
                TypeSyntax::Array { element, span, .. },
                ResolvedType::Array { element: inner, .. },
            ) => {
                self.record_aggregate_uses(element, inner);
                self.aggregate_uses.push((*span, ty.clone()));
            }
            (TypeSyntax::Slice { element, .. }, ResolvedType::Slice { element: ty, .. }) => {
                self.record_aggregate_uses(element, ty)
            }
            (TypeSyntax::Tuple { elements, span }, ResolvedType::Tuple(types)) => {
                for (syntax, ty) in elements.iter().zip(types) {
                    self.record_aggregate_uses(syntax, ty);
                }
                self.aggregate_uses.push((*span, ty.clone()));
            }
            _ => {}
        }
    }

    fn type_at(&self, declaration: Span) -> Option<&ResolvedType> {
        self.entries
            .iter()
            .find(|(span, _)| *span == declaration)
            .map(|(_, ty)| ty)
    }

    pub(crate) fn resolved_type_at(&self, declaration: Span) -> &ResolvedType {
        self.entries
            .iter()
            .find(|(span, _)| *span == declaration)
            .map(|(_, ty)| ty)
            .unwrap_or_else(|| {
                panic!("declaration at {declaration:?} was not registered while resolving")
            })
    }

    /// local・parameter・戻り値の宣言に現れる集約型を、表への挿入順ではなく宣言位置の順で返します。
    ///
    /// struct fieldとenum payloadの型は`definition_order`がschemaの宣言順で直接たどるため、
    /// ここでは除外します。
    fn declared_aggregate_types_in_declaration_order<'a>(
        &'a self,
        schemas: &[StructSchema],
        enums: &[EnumSchema],
    ) -> Vec<&'a ResolvedType> {
        let mut locals = self
            .entries
            .iter()
            .filter(|(span, ty)| {
                matches!(
                    ty,
                    ResolvedType::Array { .. }
                        | ResolvedType::Tuple(_)
                        | ResolvedType::Slice { .. }
                ) && !schemas
                    .iter()
                    .flat_map(|schema| &schema.fields)
                    .any(|field| field.name_span == *span)
                    && !enums
                        .iter()
                        .flat_map(|schema| &schema.variants)
                        .flat_map(|variant| &variant.payload)
                        .any(|payload| payload.span == *span)
            })
            .collect::<Vec<_>>();
        locals.sort_by_key(|(span, _)| (span.start, span.end));
        locals.into_iter().map(|(_, ty)| ty).collect()
    }
}

/// `let` の宣言の型を決めます。
///
/// 注釈があれば注釈の型を初期値へ期待型として供給し、噛み合わなければ初期値の位置で
/// 報告します。注釈が無ければ初期値の実型をそのまま宣言の型にします。
///
/// 初期値の型が決まらなかったときに理由をここで足すことはしません。決まらない経路は
/// どれも報告済みだからです。型注釈が要るという案内は、それが本当に効く場所
/// （配列リテラルと、既定の `i32` に収まらない整数リテラル）が自分で述べます。ここで
/// 理由を推測して足すと、宣言そのものが別の場所で拒否されている入力へ 2 件目が付きます。
fn resolve_let_type(
    value: &Expression,
    annotation: Option<ResolvedType>,
    cx: &mut typing::TypingContext<'_>,
) -> ResolvedType {
    let Some(annotation) = annotation else {
        return typing::resolve_value(value, typing::Expectation::AnyValue, cx)
            .unwrap_or(ResolvedType::Unknown);
    };

    // 注釈そのものが解決できていない場合は診断済み。初期値との比較は派生診断になる
    if annotation.contains_unknown() {
        if cx.globals.source_types.concrete_check {
            typing::check_without_array_context(value, cx);
        } else {
            typing::resolve_value(value, typing::Expectation::Failed, cx);
        }
        return annotation;
    }

    let expected = typing::display_type(&annotation, cx.globals);
    let actual = typing::resolve_value(value, typing::Expectation::Value(&annotation), cx);
    if let Some(actual) = actual.filter(|actual| *actual != annotation) {
        let found = typing::display_type(&actual, cx.globals);
        cx.diagnostics.push(Diagnostic::new(
            format!("expected `{expected}`, found `{found}`"),
            value.span(),
        ));
    }
    annotation
}

/// 本体走査が書き込む先の束です。
///
/// 走査は木を降りるあいだ同じ出力先へ書き続けます。個別の引数で持ち回すと、関数を 1 つ
/// 増やすたびに全経路の引数列を触ることになります。
struct BodyOutputs<'a> {
    body: crate::types::BodyId,
    body_analyses: &'a mut bodies::BodyTable,
    checked_operations: Option<CheckedOperations>,
    instance_typing: Option<typing::InstanceTyping<'a>>,
    iterator_check: iterator_for::Checking<'a>,
    standard_result: Option<StandardResult>,
    move_kinds: &'a moves::MoveKinds,
    loop_depth: usize,
    statement_depth: usize,
    defer_names: DeferShadowFrames,
    declarations: &'a mut DeclarationTypes,
    references: &'a mut references::ReferenceTable,
    used_types: &'a mut Vec<ResolvedType>,
    literals: &'a mut typing::LiteralTable,
    casts: &'a mut typing::CastTable,
    arithmetic: &'a mut typing::ArithmeticTable,
    array_assignments: &'a mut typing::ArrayAssignmentTable,
    array_literal_values: &'a mut typing::ArrayLiteralValueTable,
    call_results: &'a mut typing::CallResultTable,
    call_functions: &'a mut typing::CallFunctionTable,
    struct_literals: &'a mut typing::StructLiteralTable,
    constructors: &'a mut tagged_unions::ConstructorTable,
    matches: &'a mut tagged_unions::MatchTable,
    strings: &'a mut typing::StringTable,
    bounds_sites: &'a mut BoundsSites,
    foreach_sources: &'a mut Vec<(Span, ResolvedType)>,
    iterator_headers: &'a mut iterator_for::Headers,
    evaluation: &'a mut evaluation::EvaluationCandidates,
    diagnostics: &'a mut Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct AnalyzedBodies {
    body_analyses: bodies::BodyTable,
    literals: typing::LiteralTable,
    casts: typing::CastTable,
    arithmetic: typing::ArithmeticTable,
    array_assignments: typing::ArrayAssignmentTable,
    array_literal_values: typing::ArrayLiteralValueTable,
    call_results: typing::CallResultTable,
    call_functions: typing::CallFunctionTable,
    struct_literals: typing::StructLiteralTable,
    constructors: tagged_unions::ConstructorTable,
    matches: tagged_unions::MatchTable,
    strings: typing::StringTable,
    bounds_sites: BoundsSites,
    foreach_sources: Vec<(Span, ResolvedType)>,
    iterator_headers: iterator_for::Headers,
    evaluation_candidates: evaluation::EvaluationCandidates,
    used_types: UsedTypesByFunction,
    standard_results: Vec<(FunctionId, StandardResult)>,
}

impl AnalyzedBodies {
    fn generic_call_targets(&self) -> HashMap<Span, generic_types::GenericCallTarget> {
        let mut targets = self.call_functions.generic_targets.clone();
        for literal in self.body_analyses.typed_literals.values() {
            targets.extend(
                literal
                    .results
                    .call_functions
                    .generic_targets
                    .iter()
                    .map(|(&site, target)| (site, target.clone())),
            );
        }
        targets
    }

    fn direct_call_targets(&self) -> std::collections::HashMap<Span, FunctionId> {
        let mut targets: HashMap<_, _> = self
            .generic_call_targets()
            .into_iter()
            .map(|(site, target)| (site, target.function))
            .collect();
        targets.extend(&self.call_functions.direct_targets);
        for literal in self.body_analyses.typed_literals.values() {
            targets.extend(&literal.results.call_functions.direct_targets);
        }
        targets
    }

    fn deferred_trait_call_targets(&self) -> HashMap<Span, traits::TraitId> {
        std::iter::once(&self.call_functions)
            .chain(
                self.body_analyses
                    .typed_literals
                    .values()
                    .map(|literal| &literal.results.call_functions),
            )
            .flat_map(|calls| &calls.deferred_trait_calls)
            .map(|(&span, &(id, _))| (span, id))
            .collect()
    }

    fn method_call_resolutions(&self) -> HashMap<Span, &typing::MethodResolution> {
        std::iter::once(&self.call_functions)
            .chain(
                self.body_analyses
                    .typed_literals
                    .values()
                    .map(|literal| &literal.results.call_functions),
            )
            .flat_map(|calls| &calls.methods)
            .map(|(&span, resolution)| (span, resolution))
            .collect()
    }

    fn has_typed_call(&self, site: Span) -> bool {
        self.call_functions.function_at(site).is_some()
            || self
                .body_analyses
                .typed_literals
                .values()
                .any(|literal| literal.results.call_functions.function_at(site).is_some())
    }
}

/// 関数本体を走査し、名前と呼び出しを検査します。
#[cfg(test)]
fn analyze_bodies(
    program: &Program,
    globals: &ResolvedGlobals,
    move_kinds: &moves::MoveKinds,
    declarations: &mut DeclarationTypes,
    references: &mut references::ReferenceTable,
    diagnostics: &mut Vec<Diagnostic>,
) -> AnalyzedBodies {
    analyze_loaded_bodies(
        program,
        globals,
        move_kinds,
        declarations,
        references,
        diagnostics,
        BodyCheckContext {
            checked_operations: None,
            instance_typing: None,
            iterator_check: Default::default(),
        },
    )
}

fn analyze_loaded_bodies(
    program: &Program,
    globals: &ResolvedGlobals,
    move_kinds: &moves::MoveKinds,
    declarations: &mut DeclarationTypes,
    references: &mut references::ReferenceTable,
    diagnostics: &mut Vec<Diagnostic>,
    checking: BodyCheckContext<'_>,
) -> AnalyzedBodies {
    analyze_body_group(
        (FunctionId(0), &program.functions),
        globals,
        move_kinds,
        declarations,
        references,
        diagnostics,
        checking,
    )
}

#[derive(Clone, Copy)]
struct BodyCheckContext<'a> {
    checked_operations: Option<CheckedOperations>,
    instance_typing: Option<typing::InstanceTyping<'a>>,
    iterator_check: iterator_for::Checking<'a>,
}

fn analyze_body_group(
    (first_id, definitions): (FunctionId, &[crate::ast::FunctionDef]),
    globals: &ResolvedGlobals,
    move_kinds: &moves::MoveKinds,
    declarations: &mut DeclarationTypes,
    references: &mut references::ReferenceTable,
    diagnostics: &mut Vec<Diagnostic>,
    checking: BodyCheckContext<'_>,
) -> AnalyzedBodies {
    let BodyCheckContext {
        checked_operations,
        instance_typing,
        iterator_check,
    } = checking;
    let mut literals = typing::LiteralTable::default();
    let mut body_analyses = bodies::BodyTable::default();
    let mut casts = typing::CastTable::default();
    let mut arithmetic = typing::ArithmeticTable::default();
    let mut array_assignments = typing::ArrayAssignmentTable::default();
    let mut array_literal_values = typing::ArrayLiteralValueTable::default();
    let mut call_results = typing::CallResultTable::default();
    let mut call_functions = typing::CallFunctionTable::default();
    let mut struct_literals = typing::StructLiteralTable::default();
    let mut constructors = tagged_unions::ConstructorTable::default();
    let mut matches = tagged_unions::MatchTable::default();
    let mut strings = typing::StringTable::default();
    let mut bounds_sites = Vec::new();
    let mut foreach_sources = Vec::new();
    let mut iterator_headers = iterator_for::Headers::default();
    let mut evaluation = evaluation::EvaluationCandidates::default();
    let mut used_types_by_function = Vec::new();
    let mut standard_results = Vec::new();
    let mut module_struct_names: std::collections::BTreeMap<ModuleId, HashSet<&str>> =
        std::collections::BTreeMap::new();
    for ((module, name), _) in &globals.struct_names {
        module_struct_names
            .entry(*module)
            .or_default()
            .insert(name.as_str());
    }
    for (module, name) in globals.opaque.names.keys() {
        module_struct_names
            .entry(*module)
            .or_default()
            .insert(name.as_str());
    }
    for declaration in &globals.type_declarations {
        if matches!(declaration.id, generic_types::NamedTypeDeclId::Struct(_)) {
            module_struct_names
                .entry(declaration.module)
                .or_default()
                .insert(declaration.name.as_str());
        }
    }
    let empty_struct_set = HashSet::new();

    let mut module_imports: std::collections::BTreeMap<ModuleId, HashSet<&str>> =
        std::collections::BTreeMap::new();
    for import in &globals.imports {
        module_imports
            .entry(import.module)
            .or_default()
            .insert(import.name.value.as_str());
    }
    for imports in module_imports.values_mut() {
        imports.insert(crate::parser::IMPLICIT_STD_MODULE);
    }
    let empty_import_set = HashSet::from([crate::parser::IMPLICIT_STD_MODULE]);

    for (index, definition) in definitions.iter().enumerate() {
        let id = FunctionId(first_id.0 + index);
        let owner = bodies::function_owner(id, definition, globals.source_types.active);
        body_analyses.analyze(owner, definition);
        if let Some(instance) = instance_typing {
            use crate::types::{BodyId, BodyOwner};
            body_analyses.inherit_bound_arithmetic(
                BodyId::Function(owner),
                BodyId::Function(BodyOwner::Declaration(instance.key.declaration)),
                instance.declaration_bodies,
            );
        }
        let signature = globals.signature_at(definition.name.token.span);
        let return_type = signature
            .map(|signature| signature.return_type.clone())
            .unwrap_or(ResolvedType::Unknown);
        let standard_result = checked_operations
            .and_then(|checked| globals.standard_result(&return_type, checked.standard_module));
        body_analyses
            .get_mut(crate::types::BodyId::Function(owner))
            .standard_result = standard_result;
        body_analyses
            .get_mut(crate::types::BodyId::Function(owner))
            .standard_propagation = checked_operations.and_then(|checked| {
            globals.standard_propagation(&return_type, checked.standard_module)
        });
        let mut scopes = ScopeStack::new();
        let mut used_types = Vec::new();
        let mut out = BodyOutputs {
            body: crate::types::BodyId::Function(owner),
            body_analyses: &mut body_analyses,
            checked_operations,
            instance_typing,
            iterator_check,
            standard_result,
            move_kinds,
            loop_depth: 0,
            statement_depth: 0,
            defer_names: DeferShadowFrames::default(),
            declarations,
            references,
            used_types: &mut used_types,
            literals: &mut literals,
            casts: &mut casts,
            arithmetic: &mut arithmetic,
            array_assignments: &mut array_assignments,
            array_literal_values: &mut array_literal_values,
            call_results: &mut call_results,
            call_functions: &mut call_functions,
            struct_literals: &mut struct_literals,
            constructors: &mut constructors,
            matches: &mut matches,
            strings: &mut strings,
            bounds_sites: &mut bounds_sites,
            foreach_sources: &mut foreach_sources,
            iterator_headers: &mut iterator_headers,
            evaluation: &mut evaluation,
            diagnostics,
        };

        // 仮引数と関数直下のブロックは同一スコープなので、ここで1回だけ開き、
        // 本体ブロックでは開かない。
        scopes.enter_scope();
        out.defer_names.frames.push(HashMap::new());

        let struct_names = module_struct_names
            .get(&definition.module)
            .unwrap_or(&empty_struct_set);
        let import_names = module_imports
            .get(&definition.module)
            .unwrap_or(&empty_import_set);

        record_used_type(out.used_types, &return_type);

        let mut seen_single_param_names: HashSet<&str> = HashSet::new();
        let mut seen_pattern_param_names: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        let initial_param_diagnostics_len = out.diagnostics.len();
        let mut valid_pattern_params = Vec::new();

        for (index, parameter) in definition.params.iter().enumerate() {
            let parameter_type = signature.and_then(|signature| signature.params.get(index));
            let ty = parameter_type
                .map(|parameter| parameter.ty.clone())
                .unwrap_or(ResolvedType::Unknown);
            let passing =
                parameter_type.map_or(ParameterPassing::Value, |parameter| parameter.passing);
            record_used_type(out.used_types, &ty);

            if let Some(name) = parameter.binding_name() {
                if seen_pattern_param_names.contains(name.value.as_str()) {
                    report_duplicate(out.diagnostics, "parameter", &name.value, name.token.span);
                }
                seen_single_param_names.insert(name.value.as_str());
                scopes.declare_parameter(
                    name,
                    parameter
                        .mut_span
                        .map_or(Mutability::Immutable, |_| Mutability::Mutable),
                    struct_names,
                    import_names,
                    ty,
                );
                if parameter.mut_span.is_none()
                    && let ParameterPassing::Reference(access) = passing
                {
                    scopes.set_reference_parameter(name, access);
                }
            } else {
                let names = ModuleScopeNames {
                    module: definition.module,
                    struct_names,
                    import_names,
                };
                if let Some(entry) = patterns::check_param_pattern(
                    parameter,
                    &ty,
                    passing,
                    &seen_single_param_names,
                    &mut seen_pattern_param_names,
                    &mut context(&mut scopes, globals, &names, &mut out),
                ) {
                    valid_pattern_params.push(entry);
                }
            }
        }

        if out.diagnostics.len() == initial_param_diagnostics_len {
            for (span, arm) in valid_pattern_params {
                out.matches.record_let_pattern(span, arm);
            }
        }

        let names = ModuleScopeNames {
            module: definition.module,
            struct_names,
            import_names,
        };

        let (lengths, statements) = definition
            .body
            .statements
            .split_at(definition.length_bindings());
        for statement in lengths {
            let Statement::Let { name, value, .. } = statement else {
                unreachable!("length parameters are bound by `let` statements");
            };
            let ty = resolve_let_type(
                value,
                None,
                &mut context(&mut scopes, globals, &names, &mut out),
            );
            // 利用者から見れば仮引数なので、代入と再宣言の診断をほかの仮引数にそろえる。
            scopes.declare_parameter(
                name,
                Mutability::Immutable,
                struct_names,
                import_names,
                ty.clone(),
            );
            out.declarations.register(name.token.span, ty.clone());
            record_used_type(out.used_types, &ty);
        }
        analyze_statements(
            statements,
            &mut scopes,
            globals,
            &names,
            &return_type,
            &mut out,
        );

        scopes.leave_scope();
        out.defer_names.frames.pop();

        // 戻り値型が決まらなかった関数は宣言時に診断済み
        if return_type != ResolvedType::Unit
            && !return_type.contains_unknown()
            && !globals.constants.index.is_const_function(id)
            && !returns::block_always_returns(&definition.body)
        {
            out.diagnostics.push(Diagnostic::new(
                format!(
                    "`{}` does not return a value on every path",
                    definition.name.value
                ),
                definition.name.token.span,
            ));
        }
        body_analyses
            .get_mut(crate::types::BodyId::Function(owner))
            .used_types = used_types.clone();
        used_types_by_function.push((FunctionId(first_id.0 + index), used_types));
        if let Some(result) = standard_result {
            standard_results.push((FunctionId(first_id.0 + index), result));
        }
    }

    AnalyzedBodies {
        body_analyses,
        literals,
        casts,
        arithmetic,
        array_assignments,
        array_literal_values,
        call_results,
        call_functions,
        struct_literals,
        constructors,
        matches,
        strings,
        bounds_sites,
        foreach_sources,
        iterator_headers,
        evaluation_candidates: evaluation,
        used_types: used_types_by_function,
        standard_results,
    }
}

fn record_used_type(used_types: &mut Vec<ResolvedType>, ty: &ResolvedType) {
    if !used_types.contains(ty) {
        used_types.push(ty.clone());
    }
}

fn constant_typing_globals(program: &Program, index: &const_eval::ConstIndex) -> ResolvedGlobals {
    ResolvedGlobals {
        string: None,
        array: None,
        io: None,
        alloc: None,
        callback_functions: HashSet::new(),
        extern_layouts: HashMap::new(),
        nullable_opaque_returns: HashMap::new(),
        opaque: Default::default(),
        type_impl_headers: index.type_impl_headers.clone(),
        traits: Default::default(),
        function_bounds: Vec::new(),
        invalid_function_bounds: HashSet::new(),
        has_prior_diagnostics: false,
        constants: Default::default(),
        array_lengths: Default::default(),
        type_declarations: Vec::new(),
        struct_origins: Vec::new(),
        enum_origins: Vec::new(),
        source_types: generic_types::SourceTypeUses::default(),
        enums: Vec::new(),
        enum_names: Vec::new(),
        enum_public: Vec::new(),
        rejected_enum_names: Vec::new(),
        structs: Vec::new(),
        struct_names: Vec::new(),
        struct_public: Vec::new(),
        function_names: Vec::new(),
        function_public: Vec::new(),
        signature_spans: Vec::new(),
        rejected_struct_names: Vec::new(),
        rejected_function_names: Vec::new(),
        signatures: index.signatures.clone(),
        imports: program.imports.clone(),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "定数の根と元の名前環境を既存の型検査へ渡す"
)]
fn type_constant_expression(
    program: &Program,
    index: &const_eval::ConstIndex,
    globals: &ResolvedGlobals,
    root: const_eval::ConstRoot,
    module: ModuleId,
    expression: &Expression,
    parameters: &[(&Identifier, ResolvedType)],
    runtime_shadows: &HashSet<String>,
    expected: Option<&ResolvedType>,
    diagnostics: &mut Vec<Diagnostic>,
) -> const_eval::check::TypingOutput {
    let struct_names = program
        .structs
        .iter()
        .filter(|d| d.module == module)
        .map(|d| d.name.value.as_str())
        .collect();
    let mut import_names: HashSet<&str> = program
        .imports
        .iter()
        .filter(|d| d.module == module)
        .map(|d| d.name.value.as_str())
        .collect();
    import_names.insert(crate::parser::IMPLICIT_STD_MODULE);
    let mut scopes = ScopeStack::new();
    scopes.enter_scope();
    for (name, ty) in parameters {
        scopes.declare_parameter(
            name,
            Mutability::Immutable,
            &struct_names,
            &import_names,
            ty.clone(),
        );
    }
    let mut output = const_eval::check::TypingOutput::default();
    output.resolution.runtime_shadows = runtime_shadows.clone();
    for (name, ty) in parameters {
        output.declarations.register(name.token.span, ty.clone());
    }
    let mut cx = typing::TypingContext {
        owner: typing::TypingOwner::Constant {
            root,
            index,
            output: &mut output.resolution,
        },
        recovering_call_arguments: false,
        unusable_generic_calls: 0,
        body_analyses: &mut bodies::BodyTable::default(),
        checked_operations: None,
        instance_typing: None,
        iterator_check: Default::default(),
        move_kinds: &moves::MoveKinds::default(),
        references: &mut references::ReferenceTable::default(),
        defer_names: &mut DeferShadowFrames::default(),
        used_types: &mut Vec::new(),
        scopes: &mut scopes,
        globals,
        struct_names: &struct_names,
        import_names: &import_names,
        current_module: module,
        declarations: &mut output.declarations,
        literals: &mut output.literals,
        arithmetic: &mut output.arithmetic,
        call_functions: &mut output.calls,
        casts: &mut typing::CastTable::default(),
        array_assignments: &mut typing::ArrayAssignmentTable::default(),
        array_literal_values: &mut typing::ArrayLiteralValueTable::default(),
        call_results: &mut typing::CallResultTable::default(),
        struct_literals: &mut typing::StructLiteralTable::default(),
        constructors: &mut tagged_unions::ConstructorTable::default(),
        matches: &mut tagged_unions::MatchTable::default(),
        strings: &mut typing::StringTable::default(),
        bounds_sites: &mut Vec::new(),
        evaluation: &mut evaluation::EvaluationCandidates::default(),
        diagnostics,
    };
    let expectation = expected.map_or(typing::Expectation::AnyValue, typing::Expectation::Value);
    let actual = typing::resolve_value(expression, expectation, &mut cx);
    if let Some(expected) = expected
        && let Some(actual) = actual.as_ref()
        && actual != expected
    {
        let expected = typing::display_type(expected, globals);
        let actual = typing::display_type(actual, globals);
        cx.report(
            format!("expected `{expected}`, found `{actual}`"),
            expression.span(),
        );
    }
    output.valid = actual.is_some();
    output
}

/// 走査の状態から型付けの文脈を組み立てます。
fn context<'a>(
    scopes: &'a mut ScopeStack,
    globals: &'a ResolvedGlobals,
    names: &ModuleScopeNames<'a>,
    out: &'a mut BodyOutputs<'_>,
) -> typing::TypingContext<'a> {
    typing::TypingContext {
        owner: typing::TypingOwner::Body(out.body),
        body_analyses: out.body_analyses,
        checked_operations: out.checked_operations,
        instance_typing: out.instance_typing,
        iterator_check: out.iterator_check,
        recovering_call_arguments: false,
        unusable_generic_calls: 0,
        move_kinds: out.move_kinds,
        references: out.references,
        defer_names: &mut out.defer_names,
        scopes,
        globals,
        struct_names: names.struct_names,
        import_names: names.import_names,
        current_module: names.module,
        declarations: out.declarations,
        used_types: out.used_types,
        literals: out.literals,
        casts: out.casts,
        arithmetic: out.arithmetic,
        array_assignments: out.array_assignments,
        array_literal_values: out.array_literal_values,
        call_results: out.call_results,
        call_functions: out.call_functions,
        struct_literals: out.struct_literals,
        constructors: out.constructors,
        matches: out.matches,
        strings: out.strings,
        bounds_sites: out.bounds_sites,
        evaluation: out.evaluation,
        diagnostics: out.diagnostics,
    }
}

/// `return` が返す値を、関数の戻り値型に照らして検査します。
fn check_returned_value(
    value: &Expression,
    return_type: &ResolvedType,
    cx: &mut typing::TypingContext<'_>,
) {
    // 戻り値型が決まらなかった関数は宣言時に診断済みなので、返却側は報告しない。
    if return_type.contains_unknown() {
        if cx.globals.source_types.concrete_check {
            typing::check_without_array_context(value, cx);
        } else {
            typing::resolve_value(value, typing::Expectation::Failed, cx);
        }
        return;
    }

    let expected = typing::display_type(return_type, cx.globals);
    let actual = typing::resolve_value(value, typing::Expectation::Value(return_type), cx);
    match actual {
        Some(actual) if actual != *return_type => {
            let found = typing::display_type(&actual, cx.globals);
            cx.diagnostics.push(Diagnostic::new(
                format!("expected `{expected}`, found `{found}`"),
                value.span(),
            ));
        }
        Some(actual) => cx.array_literal_values.record_listed(value, &actual),
        None => {}
    }
}

/// `if`、`while`、`for` の条件式が `bool` であることを検査します。
fn check_condition(condition: &Expression, cx: &mut typing::TypingContext<'_>) {
    let actual = typing::resolve_value(
        condition,
        typing::Expectation::Value(&ResolvedType::Bool),
        cx,
    );
    if let Some(actual) = actual.filter(|actual| *actual != ResolvedType::Bool) {
        let found = typing::display_type(&actual, cx.globals);
        cx.diagnostics.push(Diagnostic::new(
            format!("expected `bool`, found `{found}`"),
            condition.span(),
        ));
    }
}

struct ModuleScopeNames<'a> {
    module: ModuleId,
    struct_names: &'a HashSet<&'a str>,
    import_names: &'a HashSet<&'a str>,
}

#[derive(Default)]
pub(crate) struct DeferShadowFrames {
    forbidden_exits: usize,
    frames: Vec<HashMap<String, &'static str>>,
    references: Vec<(usize, HashSet<String>, &'static str)>,
}

impl DeferShadowFrames {
    fn forbidden_exit(&mut self, token: &crate::token::Token) -> Option<Diagnostic> {
        let (_, _, outer) = self.references.last()?;
        self.forbidden_exits += 1;
        Some(Diagnostic::new(
            format!("`{}` is not allowed inside `{outer}`", token.literal),
            token.span,
        ))
    }

    fn record_local(&mut self, name: &Identifier, scopes: &ScopeStack) {
        if let Some(declaration) = scopes.binding_declaration(&name.value) {
            self.record_binding(&name.value, declaration);
        }
    }

    fn record_binding(&mut self, name: &str, declaration: Span) {
        for (start, names, _) in &mut self.references {
            if declaration.start < *start {
                names.insert(name.to_owned());
            }
        }
    }

    fn record_function(&mut self, name: &Identifier) {
        for (_, names, _) in &mut self.references {
            names.insert(name.value.clone());
        }
    }

    pub(super) fn push_frame(&mut self) {
        self.frames.push(HashMap::new());
    }

    pub(super) fn pop_frame(&mut self) {
        self.frames.pop();
    }

    pub(super) fn conflicts_with_earlier_defer(&self, name: &str) -> Option<&'static str> {
        if !self.references.is_empty() {
            return None;
        }
        self.frames
            .iter()
            .find_map(|frame| frame.get(name).copied())
    }
}

fn analyze_block<'a>(
    block: &BlockStatement,
    scopes: &mut ScopeStack,
    globals: &ResolvedGlobals,
    names: &ModuleScopeNames<'a>,
    return_type: &ResolvedType,
    out: &mut BodyOutputs<'_>,
) {
    scopes.enter_scope();
    out.defer_names.frames.push(HashMap::new());
    analyze_statements(&block.statements, scopes, globals, names, return_type, out);
    scopes.leave_scope();
    out.defer_names.frames.pop();
}

fn with_defer_scope<'a>(
    token: &crate::token::Token,
    condition: &DeferCondition,
    out: &mut BodyOutputs<'a>,
    analyze_body: impl FnOnce(&mut BodyOutputs<'a>),
) {
    if let Some((_, _, outer)) = out.defer_names.references.last() {
        out.diagnostics.push(Diagnostic::new(
            format!("`{}` is not allowed inside `{outer}`", token.literal),
            token.span,
        ));
    } else if *condition == DeferCondition::OnError && out.statement_depth != 1 {
        out.diagnostics.push(Diagnostic::new(
            "`errdefer` is only allowed directly in a function body",
            token.span,
        ));
    } else if *condition == DeferCondition::OnError && out.standard_result.is_none() {
        out.diagnostics.push(Diagnostic::new(
            "`errdefer` requires a direct bundled `std.Result` return type",
            token.span,
        ));
    }
    out.defer_names
        .references
        .push((token.span.start, HashSet::new(), condition.keyword()));
    analyze_body(out);
    let (_, references, keyword) = out.defer_names.references.pop().unwrap();
    out.defer_names
        .frames
        .last_mut()
        .unwrap()
        .extend(references.into_iter().map(|name| (name, keyword)));
}

fn declare_local_binding(
    name: &Identifier,
    mutability: Mutability,
    scopes: &mut ScopeStack,
    names: &ModuleScopeNames<'_>,
    out: &mut BodyOutputs<'_>,
) -> Option<BindingId> {
    // 初期値がこの名前を参照したら外側へ落とさず初期化前使用にするため、先に登録する
    let mut declaration_diagnostics = Vec::new();
    let id = scopes.declare_binding(
        name,
        mutability,
        names.struct_names,
        names.import_names,
        &mut declaration_diagnostics,
    );
    // deferした処理はCで独立したblockになるので、その中の宣言は先のdeferの複製へ届かない
    if let Some(keyword) = out.defer_names.conflicts_with_earlier_defer(&name.value) {
        out.diagnostics.push(Diagnostic::new(
            format!(
                "`{}` is used by an earlier `{keyword}` in this block and cannot be declared again",
                name.value
            ),
            name.token.span,
        ));
    } else {
        out.diagnostics.extend(declaration_diagnostics);
    }
    id
}

fn finish_local_binding(
    name: &Identifier,
    id: Option<BindingId>,
    declared: ResolvedType,
    scopes: &mut ScopeStack,
    out: &mut BodyOutputs<'_>,
) {
    out.declarations.register(name.token.span, declared.clone());
    record_used_type(out.used_types, &declared);
    if let Some(id) = id {
        // 型が決まらなかった宣言は診断済みなので、以降の参照へ重ねないため無効にする
        if declared.contains_unknown() {
            scopes.invalidate_binding(id);
        } else {
            scopes.complete_binding(id, declared);
        }
    }
}

fn analyze_statements<'a>(
    statements: &[Statement],
    scopes: &mut ScopeStack,
    globals: &ResolvedGlobals,
    names: &ModuleScopeNames<'a>,
    return_type: &ResolvedType,
    out: &mut BodyOutputs<'_>,
) {
    out.statement_depth += 1;
    for statement in statements {
        match statement {
            Statement::TupleAssign {
                token,
                names: destinations,
                value,
            } => {
                typing::type_tuple_assignment(
                    token.span,
                    destinations,
                    value,
                    &mut context(scopes, globals, names, out),
                );
            }
            Statement::Defer {
                token,
                condition,
                body,
            } => {
                with_defer_scope(token, condition, out, |out| match body {
                    DeferBody::Statement(statement) => analyze_statements(
                        std::slice::from_ref(statement.as_ref()),
                        scopes,
                        globals,
                        names,
                        return_type,
                        out,
                    ),
                    DeferBody::Block(block) => {
                        analyze_block(block, scopes, globals, names, return_type, out)
                    }
                });
            }
            Statement::Let {
                name,
                mutability,
                value,
                value_type,
                ..
            } => {
                let id = declare_local_binding(name, *mutability, scopes, names, out);
                // ローカル注釈も4位置共通の解決規則を通す。位置ごとの可否は
                // `TypePosition` が持つので、ここで規則を持ち直さない。
                let annotation = value_type.as_ref().map(|syntax| {
                    let ty = resolve_type(
                        syntax,
                        TypePosition::LetAnnotation,
                        names.module,
                        globals,
                        out.diagnostics,
                    );
                    out.move_kinds
                        .check_aggregate_storage(syntax, &ty, out.diagnostics);
                    out.declarations.record_aggregate_uses(syntax, &ty);
                    ty
                });
                let declared = if matches!(value, Expression::FunctionLiteral { .. })
                    && *mutability == Mutability::Immutable
                    && value_type.is_none()
                {
                    closure_typing::type_literal(value, &mut context(scopes, globals, names, out))
                } else {
                    out.array_literal_values.declare(value, &name.value);
                    resolve_let_type(value, annotation, &mut context(scopes, globals, names, out))
                };
                finish_local_binding(name, id, declared, scopes, out);
            }
            Statement::PatternLet {
                token,
                pattern,
                value_type,
                value,
            } => {
                patterns::check_let_pattern(
                    token,
                    pattern,
                    value_type.as_ref(),
                    value,
                    &mut context(scopes, globals, names, out),
                );
            }
            Statement::LetElse {
                token,
                pattern,
                value_type,
                value,
                else_token,
                alternative,
            } => {
                let pending = patterns::begin_let_pattern(
                    token,
                    pattern,
                    value_type.as_ref(),
                    value,
                    &mut context(scopes, globals, names, out),
                );
                let exits_before = out.defer_names.forbidden_exits;
                analyze_block(alternative, scopes, globals, names, return_type, out);
                let invalid_deferred_exit = !out.defer_names.references.is_empty()
                    && exits_before != out.defer_names.forbidden_exits;
                if !invalid_deferred_exit && !returns::block_always_leaves(alternative) {
                    out.diagnostics.push(Diagnostic::new(
                        "the `else` block of `let`-`else` must end with `return`, `break`, or `continue`",
                        else_token.span,
                    ));
                }
                patterns::finish_let_pattern(
                    pending,
                    patterns::LetPatternKind::Else,
                    &mut context(scopes, globals, names, out),
                );
            }
            Statement::TupleLet {
                names: bindings,
                value,
                ..
            } => {
                let ids: Vec<_> = bindings
                    .iter()
                    .map(|name| {
                        declare_local_binding(name, Mutability::Immutable, scopes, names, out)
                    })
                    .collect();
                let ty = resolve_let_type(value, None, &mut context(scopes, globals, names, out));
                let elements = tuple_binding_elements(&ty, bindings.len(), value.span(), out);
                for (index, (name, id)) in bindings.iter().zip(ids).enumerate() {
                    let declared =
                        elements.map_or(ResolvedType::Unknown, |elements| elements[index].clone());
                    finish_local_binding(name, id, declared, scopes, out);
                }
            }
            Statement::Return {
                token,
                return_value,
            } => {
                let forbidden = out.defer_names.forbidden_exit(token);
                let deferred = forbidden.is_some();
                out.diagnostics.extend(forbidden);
                if let Some(value) = return_value {
                    let mut cx = context(scopes, globals, names, out);
                    if deferred {
                        let expectation = typing::hint_or_failed(
                            value,
                            (!return_type.contains_unknown()).then_some(return_type),
                            globals,
                        );
                        typing::resolve_value(value, expectation, &mut cx);
                    } else {
                        check_returned_value(value, return_type, &mut cx);
                    }
                } else if !deferred
                    && *return_type != ResolvedType::Unit
                    && !return_type.contains_unknown()
                {
                    out.diagnostics.push(Diagnostic::new(
                        "bare return requires a `Unit` return type",
                        token.span,
                    ));
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                check_condition(condition, &mut context(scopes, globals, names, out));
                out.loop_depth += 1;
                analyze_block(body, scopes, globals, names, return_type, out);
                out.loop_depth -= 1;
            }
            Statement::ForEach {
                token,
                header,
                binding,
                source,
                body,
            } => {
                range_foreach::analyze(
                    (token.span, *header, binding, source, body),
                    scopes,
                    globals,
                    names,
                    return_type,
                    out,
                );
            }
            Statement::For {
                initializer,
                condition,
                update,
                body,
                ..
            } => analyze_c_for(
                (
                    initializer.as_deref(),
                    condition.as_ref(),
                    update.as_deref(),
                    body,
                ),
                scopes,
                globals,
                names,
                return_type,
                out,
            ),
            // 文としての `if` はここで扱う。値としての `if` は型付けが未対応として拒否する
            Statement::Expression {
                expression:
                    Expression::If {
                        condition,
                        consequence,
                        alternative,
                        ..
                    },
                ..
            } => {
                check_condition(condition, &mut context(scopes, globals, names, out));
                analyze_block(consequence, scopes, globals, names, return_type, out);
                if let Some(alternative) = alternative {
                    analyze_block(alternative, scopes, globals, names, return_type, out);
                }
            }
            Statement::Expression { expression, .. } => {
                typing::resolve_value(
                    expression,
                    typing::Expectation::Statement,
                    &mut context(scopes, globals, names, out),
                );
            }
            Statement::BorrowText { .. } => {
                borrow_text::analyze(statement, scopes, globals, names, return_type, out)
            }
            Statement::Match {
                token,
                scrutinee,
                arms,
                close,
            } => analyze_match_statement(
                (Span::new(token.span.start, close.end), scrutinee, arms),
                scopes,
                globals,
                names,
                return_type,
                out,
            ),
            Statement::Break { token } => check_loop_exit(token, "break", out),
            Statement::Continue { token } => check_loop_exit(token, "continue", out),
        }
    }
    out.statement_depth -= 1;
}

fn check_loop_exit(token: &crate::token::Token, keyword: &str, out: &mut BodyOutputs<'_>) {
    if let Some(error) = out.defer_names.forbidden_exit(token) {
        out.diagnostics.push(error);
    }
    if out.loop_depth == 0 {
        out.diagnostics.push(Diagnostic::new(
            format!("`{keyword}` outside of a loop"),
            token.span,
        ));
    }
}

/// `let (a, b) = value;` の各名前に割り当てる要素型。数が合わなければ診断して `None`。
fn tuple_binding_elements<'t>(
    ty: &'t ResolvedType,
    count: usize,
    value: Span,
    out: &mut BodyOutputs<'_>,
) -> Option<&'t [ResolvedType]> {
    match ty {
        ResolvedType::Tuple(elements) if elements.len() == count => {
            record_used_type(out.used_types, ty);
            Some(elements)
        }
        _ if ty.contains_unknown() => None,
        ResolvedType::Tuple(elements) => {
            out.diagnostics.push(Diagnostic::new(
                format!(
                    "tuple binding requires {count} elements, found {}",
                    elements.len()
                ),
                value,
            ));
            None
        }
        _ => {
            out.diagnostics.push(Diagnostic::new(
                "tuple binding requires a tuple value",
                value,
            ));
            None
        }
    }
}

type CForParts<'s> = (
    Option<&'s Statement>,
    Option<&'s Expression>,
    Option<&'s Expression>,
    &'s BlockStatement,
);

fn analyze_c_for<'a>(
    (initializer, condition, update, body): CForParts<'_>,
    scopes: &mut ScopeStack,
    globals: &ResolvedGlobals,
    names: &ModuleScopeNames<'a>,
    return_type: &ResolvedType,
    out: &mut BodyOutputs<'_>,
) {
    scopes.enter_scope();
    out.defer_names.frames.push(HashMap::new());
    if let Some(initializer) = initializer {
        if let Statement::Expression { expression, .. } = initializer {
            typing::resolve_value(
                expression,
                typing::Expectation::Statement,
                &mut context(scopes, globals, names, out),
            );
        } else {
            analyze_statements(
                std::slice::from_ref(initializer),
                scopes,
                globals,
                names,
                return_type,
                out,
            );
        }
    }
    if let Some(condition) = condition {
        check_condition(condition, &mut context(scopes, globals, names, out));
    }
    if let Some(update) = update {
        typing::resolve_value(
            update,
            typing::Expectation::Statement,
            &mut context(scopes, globals, names, out),
        );
    }
    out.loop_depth += 1;
    analyze_block(body, scopes, globals, names, return_type, out);
    out.loop_depth -= 1;
    scopes.leave_scope();
    out.defer_names.frames.pop();
}

fn analyze_match_statement<'a>(
    (match_span, scrutinee, arms): (Span, &Expression, &[crate::ast::MatchArm<BlockStatement>]),
    scopes: &mut ScopeStack,
    globals: &ResolvedGlobals,
    names: &ModuleScopeNames<'a>,
    return_type: &ResolvedType,
    out: &mut BodyOutputs<'_>,
) {
    let matched = {
        let mut cx = context(scopes, globals, names, out);
        tagged_unions::MatchTyping::begin(scrutinee, &mut cx)
    };
    let mut resolved_arms = Vec::with_capacity(arms.len());
    for arm in arms {
        scopes.enter_scope();
        out.defer_names.push_frame();
        {
            let mut cx = context(scopes, globals, names, out);
            resolved_arms.push(matched.check_arm(&arm.pattern, arm.guard.as_deref(), &mut cx));
        }
        analyze_block(&arm.body, scopes, globals, names, return_type, out);
        out.defer_names.pop_frame();
        scopes.leave_scope();
    }
    let resolved_arms = resolved_arms.into_iter().collect::<Option<Vec<_>>>();
    let mut cx = context(scopes, globals, names, out);
    if let Some(site) = matched.finish(
        match_span,
        resolved_arms,
        Some(&ResolvedType::Unit),
        &mut cx,
    ) {
        cx.matches.record(match_span, site);
    }
}

#[cfg(test)]
mod tests {
    use super::scopes::tests::{declare_ready, i32_ty, ident};
    use super::*;
    use crate::ast::Program;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::types::{CheckedOp, TypeSyntax};

    fn parse_ok(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "unexpected parser diagnostics: {:?}",
            parser.diagnostics
        );
        program
    }

    #[test]
    fn strview_parameter_declarations() {
        for source in [
            "fn accept(t: strview) {}",
            "fn accept<T>(t: strview, x: T) {}",
            "struct S {} impl S { fn accept(s: &Self, t: strview) {} }",
        ] {
            let program = parse_ok(source);
            assert!(
                crate::validated::analyze_program(&program, None, None).is_ok(),
                "{source}: {:?}",
                crate::validated::analyze_program(&program, None, None).err()
            );
        }
        assert_eq!(primitive_type("strview"), Some(ResolvedType::StrView));
        assert_eq!(
            object_size_lower_bound(&ResolvedType::StrView, &HashMap::new()),
            9
        );
    }

    #[test]
    fn strview_declaration_positions_reject_unused_signatures() {
        for source in [
            "fn f() -> strview {}",
            "fn f<T>(x: T) -> strview {}",
            "fn f(x: &strview) {}",
            "fn f(x: &mut strview) {}",
            "fn f<T>(x: &strview, y: T) {}",
            "fn f<T>(x: &mut strview, y: T) {}",
            "fn f(x: [strview; 2]) {}",
            "fn f<T>(x: [strview; 2], y: T) {}",
            "fn f(x: &[strview]) {}",
            "fn f<T>(x: &[strview], y: T) {}",
            "fn f(x: (strview, i32)) {}",
            "fn f<T>(x: (strview, T)) {}",
            "struct S { x: strview }",
            "struct S<T> { x: strview, y: T }",
            "enum E { V(strview) }",
            "enum E<T> { V(strview), W(T) }",
            "struct S<T> { x: T } fn f(x: S<strview>) {}",
            "fn f<T>() {} fn main() { f::<strview>(); }",
            "fn main() { let x: strview = 0; }",
            "fn main() { let f = fn(x: strview) -> Unit {}; }",
            "fn main() { let f = fn() -> strview {}; }",
            "fn f(x: fn(strview) -> Unit) {}",
            "fn f<T>(x: fn(strview) -> Unit, y: T) {}",
            "extern \"C\" fn f(x: strview);",
            "#[export] fn f(x: strview) {}",
        ] {
            let program = parse_ok(source);
            let diagnostics = crate::validated::analyze_program(&program, None, None).unwrap_err();
            let start = source.find("strview").unwrap();
            let actual: Vec<_> = diagnostics
                .iter()
                .map(|d| (d.message.as_str(), d.span))
                .collect();
            assert_eq!(
                actual,
                [(
                    "`strview` is only allowed as a function parameter type",
                    Span::new(start, start + 7)
                )],
                "{source}"
            );
        }
    }

    #[test]
    fn strview_is_reserved_at_declaration_names() {
        for (source, expected) in [
            (
                "struct strview {}",
                "reserved type name `strview` cannot be used as a struct name",
            ),
            (
                "enum strview { V }",
                "reserved type name `strview` cannot be used as a enum name",
            ),
            (
                "fn strview() {}",
                "reserved type name `strview` cannot be used as a function name",
            ),
            (
                "fn f(strview: i32) {}",
                "reserved type name `strview` cannot be used as a parameter name",
            ),
            (
                "fn f<strview>() {}",
                "reserved type name `strview` cannot be used as a type parameter name",
            ),
            (
                "enum E { strview }",
                "reserved type name `strview` cannot be used as a variant name",
            ),
            (
                "fn main() { let strview = 0; }",
                "reserved type name `strview` cannot be used as a variable name",
            ),
        ] {
            let program = parse_ok(source);
            let diagnostics = crate::validated::analyze_program(&program, None, None).unwrap_err();
            let start = source.find("strview").unwrap();
            let actual: Vec<_> = diagnostics
                .iter()
                .map(|d| (d.message.as_str(), d.span))
                .collect();
            assert_eq!(
                actual,
                [(expected, Span::new(start, start + 7))],
                "{source}"
            );
        }
    }

    #[test]
    fn strview_mutable_parameter_is_rejected() {
        for source in [
            "fn f(mut t: strview) {}",
            "fn f<T>(mut t: strview, x: T) {}",
        ] {
            let program = parse_ok(source);
            let diagnostics = crate::validated::analyze_program(&program, None, None).unwrap_err();
            let start = source.find("mut").unwrap();
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].span, Span::new(start, start + 3));
            assert_eq!(diagnostics[0].message, "mutable parameter is unsupported");
        }
    }

    fn named_type_name(ty: &TypeSyntax) -> &str {
        match ty {
            TypeSyntax::Named { name, .. } => name,
            other => panic!("expected a named type, got {other:?}"),
        }
    }

    #[test]
    fn collects_all_later_globals_and_preserves_unresolved_type_syntax() {
        let program = parse_ok(
            "struct Holder { later: Later }\n\
             struct Later { value: i32 }\n\
             fn caller(value: Later) -> Later { return callee(value); }\n\
             fn callee(value: Later) -> Later { return value; }",
        );
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert!(diagnostics.is_empty());
        assert_eq!(
            index.struct_names,
            vec![
                ((ModuleId(0), "Holder".to_string()), StructId(0)),
                ((ModuleId(0), "Later".to_string()), StructId(1)),
            ]
        );
        assert_eq!(
            index.function_names,
            vec![
                ((ModuleId(0), "caller".to_string()), FunctionId(0)),
                ((ModuleId(0), "callee".to_string()), FunctionId(1)),
            ]
        );
        assert_eq!(named_type_name(&index.struct_fields[0][0].1), "Later");
        assert_eq!(
            named_type_name(&index.raw_signatures[0].params[0].1),
            "Later"
        );
        assert_eq!(
            index.raw_signatures[0]
                .return_type
                .as_ref()
                .map(named_type_name),
            Some("Later")
        );
        assert_eq!(
            index.struct_fields[0][0].1,
            program.structs[0].fields[0].field_type
        );
        assert_eq!(
            index.raw_signatures[0].params[0].1,
            program.functions[0].params[0].param_type
        );
        assert_eq!(
            index.raw_signatures[0].return_type,
            program.functions[0].return_type
        );
    }

    #[test]
    fn duplicate_struct_definition_reports_the_second_name_span() {
        let program = parse_ok("struct Item { value: i32 } struct Item { other: bool }");
        let expected_span = program.structs[1].name.token.span;
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, expected_span);
        assert!(diagnostics[0].message.contains("struct"));
        assert!(diagnostics[0].message.contains("Item"));
        assert_eq!(index.struct_names.len(), 1);
        assert_eq!(index.struct_fields.len(), 1);
    }

    #[test]
    fn duplicate_function_definition_reports_the_second_name_span() {
        let program = parse_ok("fn run() { return 0; } fn run() { return 1; }");
        let expected_span = program.functions[1].name.token.span;
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, expected_span);
        assert!(diagnostics[0].message.contains("function"));
        assert!(diagnostics[0].message.contains("run"));
        assert_eq!(index.function_names.len(), 1);
        // シグネチャは定義ごとに採る。索引へ載る名前だけが1件に絞られる。
        assert_eq!(index.raw_signatures.len(), 2);
    }

    #[test]
    fn duplicate_parameter_reports_the_second_name_span() {
        let program = parse_ok("fn run(value: i32, value: bool) { return value; }");
        let expected_span = program.functions[0].params[1].span();
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, expected_span);
        assert!(diagnostics[0].message.contains("parameter"));
        assert!(diagnostics[0].message.contains("value"));
        assert_eq!(index.raw_signatures[0].params.len(), 2);
    }

    #[test]
    fn duplicate_field_reports_the_second_name_span() {
        let program = parse_ok("struct Item { value: i32, value: bool }");
        let expected_span = program.structs[0].fields[1].name.token.span;
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, expected_span);
        assert!(diagnostics[0].message.contains("field"));
        assert!(diagnostics[0].message.contains("value"));
        assert_eq!(index.struct_fields[0].len(), 1);
    }

    #[test]
    fn duplicate_globals_still_aggregate_nested_duplicates_and_keep_dense_tables() {
        let program = parse_ok(
            "struct Record { kept: i32 }\n\
             struct Record { duplicate: i32, duplicate: bool }\n\
             struct Next { value: bool }\n\
             fn use(kept: i32) { return kept; }\n\
             fn use(duplicate: i32, duplicate: bool) { return duplicate; }\n\
             fn next(value: bool) { return value; }",
        );
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 4);
        assert!(diagnostics.iter().any(|d| d.message.contains("struct")));
        assert!(diagnostics.iter().any(|d| d.message.contains("field")));
        assert!(diagnostics.iter().any(|d| d.message.contains("function")));
        assert!(diagnostics.iter().any(|d| d.message.contains("parameter")));
        assert_eq!(
            index.struct_names,
            vec![
                ((ModuleId(0), "Record".to_string()), StructId(0)),
                ((ModuleId(0), "Next".to_string()), StructId(1)),
            ]
        );
        assert_eq!(index.struct_fields.len(), 2);
        assert_eq!(index.struct_fields[0][0].0.value, "kept");
        assert_eq!(
            index.function_names,
            vec![
                ((ModuleId(0), "use".to_string()), FunctionId(0)),
                ((ModuleId(0), "next".to_string()), FunctionId(2)),
            ]
        );
        assert_eq!(index.raw_signatures.len(), 3);
        assert_eq!(
            index.raw_signatures[0].params[0]
                .0
                .binding_name()
                .unwrap()
                .value,
            "kept"
        );
    }

    #[test]
    fn reserved_unit_is_rejected_at_each_global_declaration_name_position() {
        let cases = [
            ("struct Unit { value: i32 }", "struct"),
            ("fn Unit() { return 0; }", "function"),
            ("fn use(Unit: i32) { return Unit; }", "parameter"),
        ];

        for (source, subject) in cases {
            let program = parse_ok(source);
            let expected_span = match subject {
                "struct" => program.structs[0].name.token.span,
                "function" => program.functions[0].name.token.span,
                "parameter" => program.functions[0].params[0].span(),
                _ => unreachable!(),
            };
            let mut diagnostics = Vec::new();

            collect_globals(&program, &mut diagnostics);

            assert_eq!(
                diagnostics.len(),
                1,
                "expected exactly one diagnostic for {subject}, got {diagnostics:?}"
            );
            assert_eq!(diagnostics[0].span, expected_span);
            assert!(diagnostics[0].message.contains("Unit"));
            assert!(diagnostics[0].message.contains("reserved"));
        }
    }

    #[test]
    fn function_and_parameter_names_colliding_with_a_later_struct_are_rejected() {
        let program = parse_ok(
            "fn Widget() { return 0; }\n\
             fn consume(Widget: i32) { return Widget; }\n\
             struct Widget { value: i32 }",
        );
        let function_span = program.functions[0].name.token.span;
        let parameter_span = program.functions[1].params[0].span();
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 2, "got {diagnostics:?}");
        assert_eq!(diagnostics[0].span, function_span);
        assert_eq!(diagnostics[1].span, parameter_span);
        assert!(diagnostics.iter().all(|d| d.message.contains("Widget")));
        assert!(diagnostics.iter().all(|d| d.message.contains("struct")));
        // 拒否した関数名は索引へ載せず、別に覚える。載せると呼び出し位置で
        // 引数個数まで検査され、1つの誤りに2件目が付く。シグネチャ自体は
        // 本体走査が要るので定義ごとに残る。
        assert_eq!(
            index.function_names,
            vec![((ModuleId(0), "consume".to_string()), FunctionId(1))]
        );
        assert_eq!(
            index.rejected_function_names,
            vec![(ModuleId(0), "Widget".to_string())]
        );
        assert_eq!(index.raw_signatures.len(), 2);
        assert_eq!(
            index.raw_signatures[1].params[0]
                .0
                .binding_name()
                .unwrap()
                .value,
            "Widget"
        );
    }

    #[test]
    fn mutable_parameter_is_rejected_at_the_mut_token() {
        let program = parse_ok("fn f(mut a: i32) -> i32 { return a; }");
        let mut_span = program.functions[0].params[0]
            .mut_span
            .expect("mut token must be recorded");
        let mut diagnostics = Vec::new();

        collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 1, "got {diagnostics:?}");
        assert_eq!(diagnostics[0].span, mut_span);
        assert_eq!(diagnostics[0].message, "mutable parameter is unsupported");
    }

    #[test]
    fn mutable_array_parameter_reports_only_the_mutable_parameter_diagnostic() {
        let program = parse_ok("fn f(mut a: [i32; 2]) {}");
        let mut_span = program.functions[0].params[0]
            .mut_span
            .expect("mut token must be recorded");
        let mut diagnostics = Vec::new();

        collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 1, "got {diagnostics:?}");
        assert_eq!(diagnostics[0].span, mut_span);
        assert_eq!(diagnostics[0].message, "mutable parameter is unsupported");
    }

    #[test]
    fn assignment_to_a_mutable_parameter_yields_only_the_unsupported_diagnostic() {
        // `mut` 付き仮引数は可変として登録されるので、原因は `mut` の未対応だけで、
        // 代入に仮引数更新の診断は重ならない。
        let program = parse_ok("fn f(mut a: i32) { a = a + 1; }");

        let diagnostics = analyze_semantics(&program).expect_err("mut parameter is unsupported");

        assert_eq!(diagnostics.len(), 1, "got {diagnostics:?}");
        assert_eq!(diagnostics[0].message, "mutable parameter is unsupported");
    }

    #[test]
    fn nested_array_parameter_and_return_type_are_accepted_and_kept_in_the_raw_table() {
        let program =
            parse_ok("fn transform(values: [[i32; 3]; 2]) -> [[bool; 4]; 5] { return values; }");
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert!(diagnostics.is_empty(), "got {diagnostics:?}");
        assert_eq!(
            index.raw_signatures[0].params[0].1,
            program.functions[0].params[0].param_type
        );
        assert_eq!(
            index.raw_signatures[0].return_type,
            program.functions[0].return_type
        );
    }

    #[test]
    fn independent_rejections_aggregate_without_misaligning_raw_tables() {
        let program = parse_ok(
            "struct Unit { value: i32 }\n\
             struct Record { nested: [[i32; 3]; 2] }\n\
             fn Record(Unit: [i32; 2], Record: bool) -> [bool; 4] { return Unit; }\n\
             fn kept(value: i32) { return value; }",
        );
        let expected_spans = [
            program.structs[0].name.token.span,
            program.functions[0].name.token.span,
            program.functions[0].params[0].span(),
            program.functions[0].params[1].span(),
        ];
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(
            diagnostics.len(),
            expected_spans.len(),
            "got {diagnostics:?}"
        );
        for expected in expected_spans {
            assert_eq!(
                diagnostics.iter().filter(|d| d.span == expected).count(),
                1,
                "expected one diagnostic at {expected:?}, got {diagnostics:?}"
            );
        }
        assert_eq!(
            index.struct_names,
            vec![((ModuleId(0), "Record".to_string()), StructId(0))]
        );
        assert_eq!(index.struct_fields.len(), 1);
        // `FunctionId` は定義の位置。拒否した `Record` が0を占めるので `kept` は1。
        assert_eq!(
            index.function_names,
            vec![((ModuleId(0), "kept".to_string()), FunctionId(1))]
        );
        assert_eq!(
            index.rejected_function_names,
            vec![(ModuleId(0), "Record".to_string())]
        );
        assert_eq!(index.raw_signatures.len(), 2);
        assert_eq!(
            index.raw_signatures[1].params[0]
                .0
                .binding_name()
                .unwrap()
                .value,
            "value"
        );
        assert_eq!(index.raw_signatures[1].return_type, None);
    }

    #[test]
    fn raw_struct_arrays_and_omitted_returns_are_preserved_without_resolution() {
        let program = parse_ok(
            "struct Matrix { cells: [[i32; 3]; 2] }\n\
             fn no_return_type(value: i32) { return value; }",
        );
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert!(diagnostics.is_empty());
        assert_eq!(
            index.struct_fields[0][0].1,
            program.structs[0].fields[0].field_type
        );
        assert!(matches!(
            index.struct_fields[0][0].1,
            TypeSyntax::Array { .. }
        ));
        assert_eq!(index.raw_signatures[0].return_type, None);
    }

    #[test]
    fn duplicate_parameter_diagnostic_is_not_suppressed_by_struct_name_collision() {
        let program = parse_ok(
            "struct X { value: i32 }\n\
             fn use(X: i32, X: i32) { return X; }",
        );
        let first_span = program.functions[0].params[0].span();
        let second_span = program.functions[0].params[1].span();
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 3, "got {diagnostics:?}");
        let first = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.span == first_span)
            .collect::<Vec<_>>();
        assert_eq!(first.len(), 1, "got {first:?}");
        assert!(first[0].message.contains("conflicts with struct"));

        let second = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.span == second_span)
            .collect::<Vec<_>>();
        assert_eq!(second.len(), 2, "got {second:?}");
        assert!(
            second
                .iter()
                .any(|diagnostic| diagnostic.message.contains("conflicts with struct"))
        );
        assert!(
            second
                .iter()
                .any(|diagnostic| diagnostic.message.contains("duplicate parameter"))
        );
        assert_eq!(index.raw_signatures[0].params.len(), 2);
    }

    #[test]
    fn duplicate_function_diagnostic_is_not_suppressed_by_struct_name_collision() {
        let program = parse_ok(
            "struct X { value: i32 }\n\
             fn X() { return 0; }\n\
             fn X() { return 1; }",
        );
        let first_span = program.functions[0].name.token.span;
        let second_span = program.functions[1].name.token.span;
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 3, "got {diagnostics:?}");
        assert_eq!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.span == first_span)
                .count(),
            1
        );
        let second = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.span == second_span)
            .collect::<Vec<_>>();
        assert_eq!(second.len(), 2, "got {second:?}");
        assert!(
            second
                .iter()
                .any(|diagnostic| diagnostic.message.contains("conflicts with struct"))
        );
        assert!(
            second
                .iter()
                .any(|diagnostic| diagnostic.message.contains("duplicate function"))
        );
        // 名前が構造体と衝突しているので索引へは載らない。
        // シグネチャは本体走査が要るので定義ごとに残る。
        assert!(index.function_names.is_empty());
        assert_eq!(
            index.rejected_function_names,
            vec![(ModuleId(0), "X".to_string())]
        );
        assert_eq!(index.raw_signatures.len(), 2);
    }

    #[test]
    fn duplicate_diagnostics_remain_independent_of_reserved_unit_on_all_collector_paths() {
        let program = parse_ok(
            "struct Unit { first: i32 }\n\
             struct Unit { second: i32 }\n\
             fn Unit() { return 0; }\n\
             fn Unit() { return 1; }\n\
             fn use(Unit: i32, Unit: bool) { return Unit; }",
        );
        let declaration_spans = [
            (program.structs[0].name.token.span, 1, "duplicate struct"),
            (program.structs[1].name.token.span, 2, "duplicate struct"),
            (
                program.functions[0].name.token.span,
                1,
                "duplicate function",
            ),
            (
                program.functions[1].name.token.span,
                2,
                "duplicate function",
            ),
            (
                program.functions[2].params[0].span(),
                1,
                "duplicate parameter",
            ),
            (
                program.functions[2].params[1].span(),
                2,
                "duplicate parameter",
            ),
        ];
        let mut diagnostics = Vec::new();

        let index = collect_globals(&program, &mut diagnostics);

        assert_eq!(diagnostics.len(), 9, "got {diagnostics:?}");
        for (span, expected_count, duplicate_message) in declaration_spans {
            let at_span = diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.span == span)
                .collect::<Vec<_>>();
            assert_eq!(at_span.len(), expected_count, "got {at_span:?}");
            assert!(
                at_span
                    .iter()
                    .any(|diagnostic| diagnostic.message.contains("reserved type name `Unit`"))
            );
            assert_eq!(
                at_span
                    .iter()
                    .filter(|diagnostic| diagnostic.message.contains(duplicate_message))
                    .count(),
                usize::from(expected_count == 2)
            );
        }
        assert!(index.struct_names.is_empty());
        // 拒否した `Unit` 2件が定義0と1を占めるので `use` は2。
        assert_eq!(
            index.function_names,
            vec![((ModuleId(0), "use".to_string()), FunctionId(2))]
        );
        assert_eq!(
            index.rejected_function_names,
            vec![(ModuleId(0), "Unit".to_string())]
        );
        assert_eq!(index.raw_signatures[2].params.len(), 2);
    }

    // --- 4.3 型注釈を解決済みの型へ変換する ---
    //
    // 解決処理を直接呼ぶ。実経路への接続は後続タスクが行う。

    use crate::diagnostic::Span;
    use crate::numeric::{IntegerRadix, parse_integer_literal};
    use crate::types::{ArrayLengthSyntax, IntWidth, ResolvedType};

    fn named_ty(name: &str, start: usize) -> TypeSyntax {
        TypeSyntax::Named {
            name: name.to_string(),
            module: None,
            arguments: Vec::new(),
            span: Span::new(start, start + name.len()),
        }
    }

    fn array_ty(element: TypeSyntax, length: u64, length_span: Span, whole: Span) -> TypeSyntax {
        TypeSyntax::Array {
            element: Box::new(element),
            length: ArrayLengthSyntax::Literal {
                magnitude: parse_integer_literal(&length.to_string(), IntegerRadix::Decimal)
                    .expect("length must parse")
                    .magnitude,
                span: length_span,
            },
            span: whole,
        }
    }

    const ALL_POSITIONS: [TypePosition; 4] = [
        TypePosition::LetAnnotation,
        TypePosition::Parameter,
        TypePosition::StructField,
        TypePosition::ReturnType,
    ];

    fn resolve_alone(
        syntax: &TypeSyntax,
        position: TypePosition,
        struct_names: &[(String, StructId)],
    ) -> (ResolvedType, Vec<Diagnostic>) {
        let mut diagnostics = Vec::new();
        let resolved = resolve_type(
            syntax,
            position,
            ModuleId(0),
            &struct_names,
            &mut diagnostics,
        );
        (resolved, diagnostics)
    }

    fn expect_single_rejection(
        syntax: &TypeSyntax,
        position: TypePosition,
        struct_names: &[(String, StructId)],
        expected_span: Span,
        label: &str,
    ) {
        let (resolved, diagnostics) = resolve_alone(syntax, position, struct_names);
        assert_eq!(resolved, ResolvedType::Unknown, "{label} at {position:?}");
        assert_eq!(
            diagnostics.len(),
            1,
            "{label} at {position:?}: {diagnostics:?}"
        );
        assert_eq!(
            diagnostics[0].span, expected_span,
            "{label} at {position:?}"
        );
    }

    fn int_ty(width: IntWidth, signed: bool) -> ResolvedType {
        ResolvedType::Int { width, signed }
    }

    #[test]
    fn every_primitive_name_maps_to_its_width_and_sign_in_all_four_positions() {
        // 幅と符号の対応表を全数で固定する。1つでも取り違えると、その型を書いた宣言が
        // 別の幅のC宣言子になる。
        let cases = [
            ("i8", int_ty(IntWidth::W8, true)),
            ("i16", int_ty(IntWidth::W16, true)),
            ("i32", int_ty(IntWidth::W32, true)),
            ("i64", int_ty(IntWidth::W64, true)),
            ("u8", int_ty(IntWidth::W8, false)),
            ("u16", int_ty(IntWidth::W16, false)),
            ("u32", int_ty(IntWidth::W32, false)),
            ("u64", int_ty(IntWidth::W64, false)),
            ("f32", ResolvedType::Float(FloatWidth::F32)),
            ("f64", ResolvedType::Float(FloatWidth::F64)),
            ("bool", ResolvedType::Bool),
        ];

        for (name, expected) in cases {
            for position in ALL_POSITIONS {
                let (resolved, diagnostics) = resolve_alone(&named_ty(name, 0), position, &[]);
                assert_eq!(resolved, expected, "`{name}` at {position:?}");
                assert!(
                    diagnostics.is_empty(),
                    "`{name}` at {position:?}: {diagnostics:?}"
                );
            }
        }
    }

    #[test]
    fn unit_resolves_in_storage_and_return_positions() {
        for position in [
            TypePosition::LetAnnotation,
            TypePosition::Parameter,
            TypePosition::StructField,
            TypePosition::EnumPayload,
            TypePosition::ArrayElement,
            TypePosition::LocalArrayElement,
            TypePosition::TupleElement,
            TypePosition::TypeArgument,
            TypePosition::ReturnType,
            TypePosition::BoundaryReturn,
            TypePosition::ClosureReturn,
        ] {
            let (ty, diagnostics) = resolve_alone(&named_ty("Unit", 0), position, &[]);
            assert_eq!(ty, ResolvedType::Unit, "{position:?}");
            assert!(diagnostics.is_empty(), "{position:?}: {diagnostics:?}");
        }
    }

    /// 書かれた位置によらず拒否される注釈と、診断が指すべき位置。
    ///
    /// 解決は位置を跨いで同じ再帰を通るので、1位置だけ確かめても他の3位置は未検証になる。
    fn position_independent_rejections() -> Vec<(&'static str, TypeSyntax, Span)> {
        vec![
            ("void", named_ty("void", 0), Span::new(0, 4)),
            (
                "undefined struct name",
                named_ty("Missing", 7),
                Span::new(7, 14),
            ),
            (
                "outer zero length",
                array_ty(named_ty("i32", 1), 0, Span::new(6, 7), Span::new(0, 8)),
                Span::new(6, 7),
            ),
            (
                "inner zero length",
                array_ty(
                    array_ty(named_ty("i32", 2), 0, Span::new(7, 8), Span::new(1, 9)),
                    2,
                    Span::new(11, 12),
                    Span::new(0, 13),
                ),
                Span::new(7, 8),
            ),
        ]
    }

    #[test]
    fn every_rejection_reports_once_at_its_own_position_in_all_four_positions() {
        for (label, syntax, expected_span) in position_independent_rejections() {
            for position in ALL_POSITIONS {
                expect_single_rejection(&syntax, position, &[], expected_span, label);
            }
        }
    }

    #[test]
    fn a_valid_nested_array_keeps_its_element_type_and_each_length() {
        for (name, ty) in [
            ("i32", int_ty(IntWidth::W32, true)),
            ("Unit", ResolvedType::Unit),
        ] {
            let nested = array_ty(
                array_ty(named_ty(name, 2), 3, Span::new(8, 9), Span::new(1, 10)),
                2,
                Span::new(12, 13),
                Span::new(0, 14),
            );
            for position in ALL_POSITIONS {
                let (resolved, diagnostics) = resolve_alone(&nested, position, &[]);
                assert!(diagnostics.is_empty(), "{diagnostics:?}");
                assert_eq!(
                    resolved,
                    ResolvedType::Array {
                        element: Box::new(ResolvedType::Array {
                            element: Box::new(ty.clone()),
                            length: 3,
                        }),
                        length: 2,
                    }
                );
            }
        }
    }

    #[test]
    fn an_explicit_unit_return_and_an_omitted_one_resolve_alike() {
        let names: &[(String, StructId)] = &[];
        let mut explicit_diagnostics = Vec::new();
        let explicit = resolve_return_type(
            Some(&named_ty("Unit", 0)),
            None,
            ModuleId(0),
            &names,
            &mut explicit_diagnostics,
        );

        let mut omitted_diagnostics = Vec::new();
        let omitted =
            resolve_return_type(None, None, ModuleId(0), &names, &mut omitted_diagnostics);

        assert_eq!(explicit, ResolvedType::Unit);
        assert_eq!(explicit, omitted);
        assert!(explicit_diagnostics.is_empty(), "{explicit_diagnostics:?}");
        assert!(omitted_diagnostics.is_empty(), "{omitted_diagnostics:?}");
    }

    #[test]
    fn signature_type_position_follows_the_abi_table() {
        let cases = [
            (
                Some(FunctionAbi::External),
                SignatureSlot::Parameter,
                TypePosition::BoundaryParameter,
            ),
            (
                Some(FunctionAbi::External),
                SignatureSlot::Return,
                TypePosition::BoundaryReturn,
            ),
            (
                Some(FunctionAbi::External),
                SignatureSlot::ReferenceTarget,
                TypePosition::ExternReferenceTarget,
            ),
            (
                Some(FunctionAbi::Exported),
                SignatureSlot::Parameter,
                TypePosition::BoundaryParameter,
            ),
            (
                Some(FunctionAbi::Exported),
                SignatureSlot::Return,
                TypePosition::BoundaryReturn,
            ),
            (
                Some(FunctionAbi::Exported),
                SignatureSlot::ReferenceTarget,
                TypePosition::ExternReferenceTarget,
            ),
            (None, SignatureSlot::Parameter, TypePosition::Parameter),
            (None, SignatureSlot::Return, TypePosition::ReturnType),
            (
                None,
                SignatureSlot::ReferenceTarget,
                TypePosition::ReferenceTarget,
            ),
        ];

        for (abi, slot, expected) in cases {
            assert_eq!(
                signature_type_position(abi, slot),
                expected,
                "abi={abi:?}, slot={slot:?}"
            );
        }
    }

    #[test]
    fn a_struct_defined_after_its_use_still_resolves() {
        // 名前表はbody解析より前に完成しているので、定義位置の前後は解決に影響しない
        let names = vec![("Point".to_string(), StructId(0))];

        for position in ALL_POSITIONS {
            let (resolved, diagnostics) = resolve_alone(&named_ty("Point", 0), position, &names);
            assert_eq!(resolved, ResolvedType::Struct(StructId(0)));
            assert!(diagnostics.is_empty(), "{position:?}: {diagnostics:?}");
        }
    }

    #[test]
    fn a_forward_call_reaches_its_signature_through_the_function_name_index() {
        // 4.6の呼び出し検査は名前しか持たない。名前からIDへ、IDからシグネチャへ辿れないと
        // 引数個数を照合できないため、その経路を固定する。
        let program = parse_ok(concat!(
            "fn caller() -> i32 { return callee(1, 2); }\n",
            "fn callee(first: i32, second: i32) -> i32 { return first; }\n"
        ));
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (resolved, _) = resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        let signature = resolved
            .signature_of("callee")
            .expect("a defined function must be reachable by name");

        assert_eq!(signature.params.len(), 2);
        assert_eq!(
            signature.params,
            vec![
                ParameterType {
                    ty: int_ty(IntWidth::W32, true),
                    passing: ParameterPassing::Value
                };
                2
            ]
        );
        assert_eq!(signature.return_type, int_ty(IntWidth::W32, true));
        assert!(resolved.signature_of("missing").is_none());
    }

    #[test]
    fn resolving_globals_produces_schemas_and_signatures_from_the_name_table_alone() {
        let program = parse_ok(concat!(
            "struct Point { x: i32, y: Later }\n",
            "struct Later { flag: bool }\n",
            "fn identity(value: Point) -> Later { return value; }\n",
            "fn nothing() { let ignored: i32 = 0; }\n"
        ));
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        let mut declarations = DeclarationTypes::default();
        let (resolved, _) = resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(resolved.structs[0].name, "Point");
        assert_eq!(
            resolved.structs[0].fields[1].ty,
            ResolvedType::Struct(StructId(1))
        );
        assert_eq!(
            resolved.signatures[0].params,
            vec![ParameterType {
                ty: ResolvedType::Struct(StructId(0)),
                passing: ParameterPassing::Value
            }]
        );
        assert_eq!(
            resolved.signatures[0].return_type,
            ResolvedType::Struct(StructId(1))
        );
        assert_eq!(resolved.signatures[1].return_type, ResolvedType::Unit);
    }

    // --- 4.6 本体走査で名前と呼び出しを検査する ---

    /// ソースを構文解析し、global収集・型解決・本体走査まで通した診断を返します。
    fn analyze_source(source: &str) -> Vec<Diagnostic> {
        let program = parse_ok(source);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, move_kinds) =
            resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        analyze_bodies(
            &program,
            &globals,
            &move_kinds,
            &mut declarations,
            &mut references::ReferenceTable::default(),
            &mut diagnostics,
        );
        diagnostics
    }

    fn analyze_ok(source: &str) -> SemanticModel {
        analyze_semantics(&parse_ok(source))
            .unwrap_or_else(|diagnostics| panic!("unexpected diagnostics: {diagnostics:?}"))
    }

    fn assert_object_size_errors(source: &str, spans: &[Span]) {
        let actual = analyze_semantics(&parse_ok(source)).unwrap_err();
        let expected: Vec<_> = spans
            .iter()
            .map(|&span| {
                Diagnostic::new(
                    "object size exceeds the Cytlus limit of 9223372036854775807 bytes",
                    span,
                )
            })
            .collect();
        assert_eq!(
            actual,
            expected
                .into_iter()
                .map(|d| d.diagnostic)
                .collect::<Vec<_>>(),
            "{source}"
        );
    }

    #[test]
    fn unit_storage_counts_one_byte_in_nested_aggregates() {
        let sizes = HashMap::new();
        let size = |ty: &ResolvedType| object_size_lower_bound(ty, &sizes);
        let array = |element, length| ResolvedType::Array {
            element: Box::new(element),
            length,
        };
        assert_eq!(size(&ResolvedType::Unit), 1);
        let row = array(ResolvedType::Unit, 3);
        assert_eq!(size(&array(row.clone(), 2)), 6);
        let huge = array(row, OBJECT_SIZE_LIMIT / 3 + 1);
        assert!(aggregate_size_exceeds_limit(&huge, &sizes));
        assert!(!aggregate_size_exceeds_limit(&array(huge, 2), &sizes));

        let full = array(ResolvedType::Unit, OBJECT_SIZE_LIMIT);
        assert_eq!(size(&full), OBJECT_SIZE_LIMIT);
        let tuple = ResolvedType::Tuple(vec![full, ResolvedType::Unit]);
        assert!(aggregate_size_exceeds_limit(&tuple, &sizes));
    }

    #[test]
    fn object_size_array_boundaries_follow_c_representation_widths() {
        const LIMIT: u64 = 9_223_372_036_854_775_807;
        for (element, bytes) in [
            ("u8", 1),
            ("i8", 1),
            ("bool", 1),
            ("Empty", 1),
            ("i16", 2),
            ("u16", 2),
            ("i32", 4),
            ("u32", 4),
            ("f32", 4),
            ("i64", 8),
            ("u64", 8),
            ("f64", 8),
            ("Tag", 8),
            ("str", 9),
        ] {
            let max_count = LIMIT / bytes;
            for len in [max_count - 1, max_count] {
                analyze_ok(&format!(
                    "struct Empty {{}} enum Tag {{ Only }} fn unused(p: [{element}; {len}]) {{}}"
                ));
            }
            if bytes > 1 {
                let array = format!("[{element}; {}]", max_count + 1);
                let source =
                    format!("struct Empty {{}} enum Tag {{ Only }} fn unused(p: {array}) {{}}");
                assert_object_size_errors(&source, &[at(&source, &array)]);
            }
        }
    }

    #[test]
    fn object_size_struct_sums_and_enum_max_payload_include_only_value_bytes() {
        for (array_len, rejected) in [
            (9_223_372_036_854_775_805_u64, false),
            (9_223_372_036_854_775_806, false),
            (9_223_372_036_854_775_807, true),
        ] {
            let source = format!("struct Total {{ a: [u8; {array_len}], b: u8 }}");
            if rejected {
                assert_object_size_errors(&source, &[at(&source, "Total")]);
            } else {
                analyze_ok(&source);
            }
        }
        for (array_len, rejected) in [
            (9_223_372_036_854_775_798_u64, false),
            (9_223_372_036_854_775_799, false),
            (9_223_372_036_854_775_800, true),
        ] {
            let source = format!("enum Total {{ Small(u64), Large([u8; {array_len}]), Empty }}");
            if rejected {
                assert_object_size_errors(&source, &[at(&source, "Total")]);
            } else {
                analyze_ok(&source);
            }
        }
        analyze_ok("enum Total { Large([u8; 9223372036854775798], u8), Small(u64) }");
        let source = "enum Total { Large([u8; 9223372036854775799], u8) }";
        assert_object_size_errors(source, &[at(source, "Total")]);
        analyze_ok("struct Padded { a: u8, b: u64, c: [u8; 9223372036854775798] }");
    }

    #[test]
    fn object_size_nested_products_report_only_the_violating_dimension() {
        let array = "[[u8; 9223372036854775807]; 3]";
        let source = format!("struct Big {{ items: {array} }}");
        assert_object_size_errors(&source, &[at(&source, array)]);

        let inner = "[i64; 1152921504606846976]";
        let source =
            format!("struct Big {{ items: [{inner}; 3] }} enum Outer {{ Value([Big; 2]) }}");
        assert_object_size_errors(&source, &[at(&source, inner)]);

        let source = "struct Big { a: [u8; 9223372036854775807], b: bool }
                      struct Wrapper { value: Big } enum Outer { Value([Wrapper; 2]) }";
        assert_object_size_errors(source, &[at(source, "Big")]);
    }

    #[test]
    fn object_size_diagnostics_point_to_types_in_signatures_and_locals() {
        let array = "[i64; 1152921504606846976]";
        let source = format!(
            "fn take(x: &{array}) {{}} fn make(x: {array}) -> {array} {{
                 let local: {array} = x; return local;
             }}"
        );
        let spans: Vec<_> = source
            .match_indices(array)
            .map(|(start, _)| Span::new(start, start + array.len()))
            .collect();
        assert_eq!(spans.len(), 4);
        assert_object_size_errors(&source, &spans);
    }

    #[test]
    fn used_types_records_struct_literals() {
        let source = "struct Item { value: i32 } fn example() { Item { value: 1 }; }";
        let program = parse_ok(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        assert!(
            validated
                .used_types_of(at(source, "example"))
                .contains(&ResolvedType::Struct(StructId(0)))
        );
    }

    #[test]
    fn used_types_records_array_literals_in_arguments() {
        let source = "fn consume(values: [[i32; 2]; 1]) {} \
                      fn example() { consume([[1, 2]]); }";
        let program = parse_ok(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        let used = validated.used_types_of(at(source, "example"));
        let row = ResolvedType::Array {
            element: Box::new(i32_ty()),
            length: 2,
        };
        assert!(used.contains(&row));
        assert!(used.contains(&ResolvedType::Array {
            element: Box::new(row),
            length: 1,
        }));
    }

    #[test]
    fn used_types_records_string_literals() {
        let source = "fn example() { \"hello\"; }";
        let program = parse_ok(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        assert!(
            validated
                .used_types_of(at(source, "example"))
                .contains(&ResolvedType::Str)
        );
    }

    #[test]
    fn used_types_records_resolved_unannotated_lets() {
        let source = "fn example() { let number = 1; let fraction = 1.5; }";
        let program = parse_ok(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        let used = validated.used_types_of(at(source, "example"));
        assert!(used.contains(&i32_ty()));
        assert!(used.contains(&ResolvedType::Float(crate::types::FloatWidth::F64)));
    }

    #[test]
    fn used_types_records_structs_from_callee_return_types() {
        let source = "struct Item { value: i32 } \
                      fn make() -> Item { return Item { value: 1 }; } \
                      fn example() -> i32 { return make().value; }";
        let program = parse_ok(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        assert!(
            validated
                .used_types_of(at(source, "example"))
                .contains(&ResolvedType::Struct(StructId(0)))
        );
    }

    #[test]
    fn used_types_do_not_mix_between_functions() {
        let source = "fn text() { \"hello\"; } fn flag() { true; } fn empty() {}";
        let program = parse_ok(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        let text = validated.used_types_of(at(source, "text"));
        let flag = validated.used_types_of(at(source, "flag"));
        assert!(text.contains(&ResolvedType::Str));
        assert!(!text.contains(&ResolvedType::Bool));
        assert!(flag.contains(&ResolvedType::Bool));
        assert!(!flag.contains(&ResolvedType::Str));
        assert_eq!(
            validated.used_types_of(at(source, "empty")),
            &[ResolvedType::Unit]
        );
    }

    #[test]
    fn used_types_records_unused_parameters_return_types_and_annotated_lets() {
        let source = "struct Input { value: bool } \
                      fn example(unused: Input) -> i16 { let number: u8 = 1; return 0; }";
        let program = parse_ok(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        let used = validated.used_types_of(at(source, "example"));
        assert!(used.contains(&ResolvedType::Struct(StructId(0))));
        assert!(used.contains(&ResolvedType::Int {
            width: crate::types::IntWidth::W16,
            signed: true,
        }));
        assert!(used.contains(&ResolvedType::Int {
            width: crate::types::IntWidth::W8,
            signed: false,
        }));
    }

    #[test]
    fn used_types_accumulates_across_contexts_without_duplicates() {
        let source = "fn example() -> bool { \
                      let number = 1u8; let text = \"hello\"; \
                      if true { let repeated = \"hello\"; } \
                      while false { 1u16; } return true; }";
        let program = parse_ok(source);
        let validated = crate::validated::validate_program(&program).unwrap();
        let used = validated.used_types_of(at(source, "example"));
        assert_eq!(used.len(), 4, "{used:?}");
        for ty in [
            ResolvedType::Bool,
            ResolvedType::Str,
            ResolvedType::Int {
                width: crate::types::IntWidth::W8,
                signed: false,
            },
            ResolvedType::Int {
                width: crate::types::IntWidth::W16,
                signed: false,
            },
        ] {
            assert!(used.contains(&ty), "missing {ty:?} in {used:?}");
        }
    }

    /// ソース中でその部分文字列が最後に現れる位置を返します。
    ///
    /// 呼び出し位置を指すために使います。同じ関数名は定義側にも現れるので、最初の出現を
    /// 取ると定義の方を指してしまいます。
    fn at_last(source: &str, needle: &str) -> Span {
        let start = source
            .rfind(needle)
            .expect("needle must appear in the source");
        Span::new(start, start + needle.len())
    }

    /// ソース中でその部分文字列が最初に現れる位置を返します。
    fn at(source: &str, needle: &str) -> Span {
        let start = source
            .find(needle)
            .expect("needle must appear in the source");
        Span::new(start, start + needle.len())
    }

    #[derive(Debug, PartialEq, Eq)]
    struct RecordedCallResult {
        function: String,
        chain: Span,
        call: Span,
        ty: ResolvedType,
    }

    /// CallResultRecorder単体の出力を、まだSemanticModelへ公開せずに検査します。
    fn call_result_records(source: &str) -> Vec<RecordedCallResult> {
        let program = parse_ok(source);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, move_kinds) =
            resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        let bodies = analyze_bodies(
            &program,
            &globals,
            &move_kinds,
            &mut declarations,
            &mut references::ReferenceTable::default(),
            &mut diagnostics,
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        let mut records = bodies
            .call_results
            .sites()
            .iter()
            .map(|(chain, plan)| {
                let owner = program
                    .functions
                    .iter()
                    .find(|definition| {
                        definition.body.token.span.start <= chain.start
                            && chain.end <= definition.body.close.end
                    })
                    .unwrap_or_else(|| panic!("no function owns call-result chain {chain:?}"));
                RecordedCallResult {
                    function: owner.name.value.clone(),
                    chain: *chain,
                    call: plan.call,
                    ty: plan.ty.clone(),
                }
            })
            .collect::<Vec<_>>();
        records.sort_by_key(|record| record.chain.start);
        records
    }

    fn assert_call_result_records(source: &str, mut expected: Vec<RecordedCallResult>) {
        expected.sort_by_key(|record| record.chain.start);
        assert_eq!(call_result_records(source), expected);
    }

    fn call_record(
        source: &str,
        function: &str,
        chain: &str,
        call: &str,
        ty: ResolvedType,
    ) -> RecordedCallResult {
        RecordedCallResult {
            function: function.to_string(),
            chain: at_last(source, chain),
            call: at_last(source, call),
            ty,
        }
    }

    #[test]
    fn an_undefined_variable_is_reported_once_at_its_reference() {
        let source = "fn main() -> i32 { return missing; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "missing"));
    }

    #[test]
    fn an_undefined_name_inside_a_larger_expression_adds_no_diagnostic_to_the_enclosing_form() {
        // 上位の式へ派生診断を積まない。名前1つにつき1件で終わる。
        let source = "fn main() -> i32 { return missing + 1; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "missing"));
    }

    #[test]
    fn an_undefined_function_is_reported_once_at_the_call() {
        let source = "fn main() -> i32 { return absent(1); }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "absent"));
    }

    #[test]
    fn a_call_with_the_wrong_argument_count_is_reported_at_the_call() {
        let too_few =
            "fn take(a: i32, b: i32) -> i32 { return a; }\nfn main() -> i32 { return take(1); }\n";
        let too_many = "fn take(a: i32, b: i32) -> i32 { return a; }\nfn main() -> i32 { return take(1, 2, 3); }\n";

        for source in [too_few, too_many] {
            let diagnostics = analyze_source(source);

            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].span, at_last(source, "take"));
        }
    }

    #[test]
    fn a_call_whose_argument_count_matches_is_not_rejected() {
        let source = "fn take(a: i32, b: i32) -> i32 { return a; }\nfn main() -> i32 { return take(1, 2); }\n";

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn a_parameter_reference_is_not_rejected() {
        let source = "fn identity(value: i32) -> i32 { return value; }\n";

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn a_call_written_before_the_definition_is_not_rejected() {
        // global収集が本体走査より前に完成しているので、前後関係は理由にならない
        let source = "fn main() -> i32 { return later(1); }\nfn later(value: i32) -> i32 { return value; }\n";

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn arguments_are_checked_even_when_the_callee_is_unknown() {
        // 呼び出し先が引けなくても、引数の中の独立した誤りは失われない
        let source = "fn main() -> i32 { return absent(missing); }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "absent"));
        assert_eq!(diagnostics[1].span, at(source, "missing"));
    }

    #[test]
    fn a_local_is_visible_to_later_statements_in_the_same_body() {
        let source = "fn main() -> i32 { let x: i32 = 1; return x; }\n";

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn a_reference_inside_a_nested_block_reaches_the_enclosing_scope() {
        let source = "fn main() -> i32 { let x: i32 = 1; while (x > 0) { return x; } return 0; }\n";

        assert!(analyze_source(source).is_empty());
    }

    // --- レビュー指摘への回帰 ---

    #[test]
    fn a_rejected_parameter_name_is_reported_once_across_all_passes() {
        // 仮引数名の検査はglobal収集が持つ。本体走査が同じ検査を繰り返すと、
        // 1つの誤りに2件の診断が出る。
        for source in [
            "fn f(Unit: i32) -> i32 { return 0; }\n",
            "struct Point { x: i32 }\nfn g(Point: i32) -> i32 { return 0; }\n",
            "fn h(x: i32, x: i32) -> i32 { return 0; }\n",
        ] {
            let diagnostics = analyze_source(source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        }
    }

    #[test]
    fn an_expression_yields_no_type_when_a_name_inside_it_failed_to_resolve() {
        // 失敗を式の外へ返さないと、初期値が失敗した束縛を無効にできない
        let program = parse_ok("fn main() -> i32 { return 0; }\n");
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let mut declarations = DeclarationTypes::default();
        let (globals, move_kinds) =
            resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);

        let mut scopes = ScopeStack::new();
        scopes.enter_scope();
        declare_ready(&mut scopes, &ident("known", 0), i32_ty(), &mut diagnostics);
        let empty_names = HashSet::new();
        let mut literals = typing::LiteralTable::default();
        let mut call_functions = typing::CallFunctionTable::default();
        let mut struct_literals = typing::StructLiteralTable::default();
        let mut cx = typing::TypingContext {
            owner: typing::TypingOwner::Body(crate::types::BodyId::Function(
                crate::types::BodyOwner::Concrete(FunctionId(0)),
            )),
            body_analyses: &mut crate::semantic::bodies::BodyTable::testing(),
            checked_operations: None,
            instance_typing: None,
            iterator_check: Default::default(),
            recovering_call_arguments: false,
            unusable_generic_calls: 0,
            move_kinds: &move_kinds,
            references: &mut references::ReferenceTable::default(),
            defer_names: &mut DeferShadowFrames::default(),
            used_types: &mut Vec::new(),
            scopes: &mut scopes,
            globals: &globals,
            struct_names: &empty_names,
            import_names: &empty_names,
            current_module: ModuleId(0),
            declarations: &mut declarations,
            literals: &mut literals,
            casts: &mut typing::CastTable::default(),
            arithmetic: &mut typing::ArithmeticTable::default(),
            array_assignments: &mut typing::ArrayAssignmentTable::default(),
            array_literal_values: &mut typing::ArrayLiteralValueTable::default(),
            call_results: &mut typing::CallResultTable::default(),
            call_functions: &mut call_functions,
            struct_literals: &mut struct_literals,
            constructors: &mut tagged_unions::ConstructorTable::default(),
            matches: &mut tagged_unions::MatchTable::default(),
            strings: &mut typing::StringTable::default(),
            bounds_sites: &mut Vec::new(),
            evaluation: &mut evaluation::EvaluationCandidates::default(),
            diagnostics: &mut diagnostics,
        };

        let resolved = typing::resolve_value(
            &Expression::Identifier(ident("known", 10)),
            typing::Expectation::AnyValue,
            &mut cx,
        );
        let unresolved = typing::resolve_value(
            &Expression::Identifier(ident("missing", 20)),
            typing::Expectation::AnyValue,
            &mut cx,
        );

        assert_eq!(resolved, Some(i32_ty()));
        assert_eq!(unresolved, None);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    }

    #[test]
    fn independent_name_failures_do_not_gain_a_parent_type_diagnostic() {
        // 子が2件とも解決に失敗している。親の `+` は型の不一致を足さない
        let source = "fn main() -> i32 { let n = missing_a + missing_b; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.message.contains("undefined variable")),
            "{diagnostics:?}"
        );
    }

    // --- 型注釈のない変数宣言を初期値の型で推論する ---

    /// ソースを解析し、最初の `let` の宣言型と診断を返します。
    fn inferred_let_type(
        source: &str,
    ) -> (Option<ResolvedType>, Vec<crate::diagnostic::Diagnostic>) {
        let program = parse_ok(source);
        let declaration = match &program.functions[0].body.statements[0] {
            Statement::Let { name, .. } => name.token.span,
            other => panic!("expected a let statement, got {other:?}"),
        };

        match analyze_semantics(&program) {
            Ok(model) => (
                Some(model.resolved_type_at(declaration).clone()),
                Vec::new(),
            ),
            Err(diagnostics) => (None, diagnostics),
        }
    }

    #[test]
    fn an_unannotated_array_literal_is_rejected_as_unsupported() {
        let source = "fn main() -> i32 { let values = [1, 2, 3]; return 0; }\n";

        let (inferred, diagnostics) = inferred_let_type(source);

        assert_eq!(inferred, None);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "[1, 2, 3]"));
        // 対象機能を指す語と未対応である旨の両方を含める
        assert!(diagnostics[0].message.contains("array"), "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("unsupported"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn an_unannotated_struct_literal_takes_that_struct_type() {
        let source =
            "struct Point { x: i32 }\nfn main() -> i32 { let p = Point { x: 1 }; return 0; }\n";

        let (inferred, diagnostics) = inferred_let_type(source);

        assert_eq!(inferred, Some(ResolvedType::Struct(StructId(0))));
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn an_unannotated_declaration_takes_the_type_of_its_initializer() {
        // 初期値の実型がそのまま宣言の型になる。`bool` も `f64` も i32 へ丸めない
        for (source, expected) in [
            (
                "fn main() -> i32 { let n = 1; return 0; }\n",
                int_ty(IntWidth::W32, true),
            ),
            (
                "fn main() -> i32 { let n = 1 + 2; return 0; }\n",
                int_ty(IntWidth::W32, true),
            ),
            (
                "fn main() -> i32 { let n = true; return 0; }\n",
                ResolvedType::Bool,
            ),
            (
                "fn main() -> i32 { let n = 1.5; return 0; }\n",
                ResolvedType::Float(FloatWidth::F64),
            ),
            (
                "fn main() -> i32 { let n = 1u64; return 0; }\n",
                int_ty(IntWidth::W64, false),
            ),
        ] {
            let (inferred, diagnostics) = inferred_let_type(source);

            assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
            assert_eq!(inferred, Some(expected), "{source}");
        }
    }

    #[test]
    fn an_unannotated_literal_of_an_undefined_struct_adds_no_second_diagnostic() {
        // 未定義の構造体名は名前解決が報告する。推論はそこへ重ねない。
        let source = "fn main() -> i32 { let p = Missing { x: 1 }; return 0; }\n";

        let (inferred, diagnostics) = inferred_let_type(source);

        assert_eq!(inferred, None);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("undefined struct"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn an_annotated_array_literal_is_not_rejected_by_the_unannotated_rule() {
        // 規則が働くのは型注釈が無い宣言だけ。注釈があれば要素型が供給される。
        let source = "fn main() -> i32 { let values: [i32; 3] = [1, 2, 3]; return 0; }
";

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn the_unannotated_array_rejection_reaches_the_body_walk() {
        let source = "fn main() -> i32 { let values = [1, 2, 3]; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "[1, 2, 3]"));
    }

    // --- 4.8 型注釈付きのローカル宣言を解決する ---

    #[test]
    fn a_valid_local_annotation_is_accepted_in_every_supported_shape() {
        // 初期値は注釈の型に合わせる。合わない初期値だと、注釈が解決できたかではなく
        // 初期値との不一致を測ってしまう
        for (annotation, initializer) in [
            ("i8", "0"),
            ("i16", "0"),
            ("i32", "0"),
            ("i64", "0"),
            ("u8", "0"),
            ("u16", "0"),
            ("u32", "0"),
            ("u64", "0"),
            ("f32", "0.0"),
            ("f64", "0.0"),
            ("bool", "true"),
            ("[i32; 3]", "[1, 2, 3]"),
            ("[[i32; 3]; 2]", "[[1, 2, 3], [4, 5, 6]]"),
        ] {
            let source = format!(
                "fn main() -> i32 {{ let value: {annotation} = {initializer}; return 0; }}\n"
            );

            assert!(
                analyze_source(&source).is_empty(),
                "{annotation}: {:?}",
                analyze_source(&source)
            );
        }
    }

    #[test]
    fn a_local_annotation_naming_a_struct_resolves_even_when_defined_later() {
        let source = "fn main() -> i32 { let p: Point = Point { x: 1 }; return 0; }\nstruct Point { x: i32 }\n";

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn every_invalid_local_annotation_is_rejected_once_at_its_own_position() {
        // 4.3 が位置ごとの規則を持つ。ここではローカル注釈がその規則を通ることを確かめる。
        let cases = [
            (
                "void",
                "fn main() -> i32 { let x: void = 0; return 0; }\n",
                "void",
            ),
            (
                "zero length",
                "fn main() -> i32 { let x: [i32; 0] = 0; return 0; }\n",
                "0]",
            ),
            (
                "undefined struct",
                "fn main() -> i32 { let x: Missing = 0; return 0; }\n",
                "Missing",
            ),
        ];

        for (label, source, needle) in cases {
            let diagnostics = analyze_source(source);

            assert_eq!(diagnostics.len(), 1, "{label}: {diagnostics:?}");
            let expected_start = source.find(needle).expect("needle must appear");
            assert_eq!(
                diagnostics[0].span.start, expected_start,
                "{label}: {diagnostics:?}"
            );
        }
    }

    #[test]
    fn an_invalid_local_annotation_does_not_add_a_second_diagnostic_when_referenced() {
        // 宣言で1件出しているので、以降の参照で未定義を重ねない
        let source = "fn main() -> i32 { let x: Missing = 0; return x; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "Missing"));
    }

    // --- 4.9 4つの宣言位置を解決済み型の表へ登録する ---

    fn declarations_of(source: &str) -> (DeclarationTypes, Vec<Diagnostic>) {
        let program = parse_ok(source);
        let mut diagnostics = Vec::new();
        let mut declarations = DeclarationTypes::default();
        let raw = collect_globals(&program, &mut diagnostics);
        let (globals, move_kinds) =
            resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        analyze_bodies(
            &program,
            &globals,
            &move_kinds,
            &mut declarations,
            &mut references::ReferenceTable::default(),
            &mut diagnostics,
        );
        (declarations, diagnostics)
    }

    #[test]
    fn each_of_the_four_declaration_positions_is_reachable_from_its_name_span() {
        let source = concat!(
            "struct Point { px: i32 }\n",
            "fn take(value: bool) -> Point { let local: u8 = 0; return Point { px: 1 }; }\n"
        );

        let (declarations, diagnostics) = declarations_of(source);

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            *declarations.resolved_type_at(at(source, "px")),
            int_ty(IntWidth::W32, true),
            "struct field"
        );
        assert_eq!(
            *declarations.resolved_type_at(at(source, "value")),
            ResolvedType::Bool,
            "parameter"
        );
        assert_eq!(
            *declarations.resolved_type_at(at(source, "take")),
            ResolvedType::Struct(StructId(0)),
            "function return type, keyed by the function name"
        );
        assert_eq!(
            *declarations.resolved_type_at(at(source, "local")),
            int_ty(IntWidth::W8, false),
            "local variable"
        );
    }

    #[test]
    fn a_function_with_an_omitted_return_type_is_keyed_by_its_name_to_unit() {
        // 戻り値型が省略された関数には型注釈のSpanが無い。鍵を宣言の名前にしてあるので
        // 省略時でも一意に引ける。
        let source = "fn nothing() { let ignored: i32 = 0; }\n";

        let (declarations, diagnostics) = declarations_of(source);

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            *declarations.resolved_type_at(at(source, "nothing")),
            ResolvedType::Unit
        );
    }

    #[test]
    fn an_unannotated_local_is_registered_with_the_inferred_type() {
        let source = "fn main() -> i32 { let count = 1; return 0; }\n";

        let (declarations, diagnostics) = declarations_of(source);

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            *declarations.resolved_type_at(at(source, "count")),
            int_ty(IntWidth::W32, true)
        );
    }

    #[test]
    fn a_nested_array_annotation_is_registered_with_each_dimension() {
        let source =
            "fn main() -> i32 { let grid: [[i32; 3]; 2] = [[1, 2, 3], [4, 5, 6]]; return 0; }\n";

        let (declarations, diagnostics) = declarations_of(source);

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(
            *declarations.resolved_type_at(at(source, "grid")),
            ResolvedType::Array {
                element: Box::new(ResolvedType::Array {
                    element: Box::new(int_ty(IntWidth::W32, true)),
                    length: 3,
                }),
                length: 2,
            }
        );
    }

    #[test]
    #[should_panic(expected = "declaration")]
    fn looking_up_an_unregistered_span_is_an_invariant_violation() {
        // 生成側は登録済みの宣言しか引かない。引けない鍵が来たのは表の構築漏れなので、
        // 黙って既定値を返さずに落とす。
        let (declarations, _) = declarations_of("fn main() -> i32 { return 0; }\n");

        declarations.resolved_type_at(Span::new(9999, 10000));
    }

    // --- 4.10 構造体リテラルの名前とフィールドを検査する ---

    const POINT: &str = "struct Point { x: i32, y: i32 }\n";

    #[test]
    fn a_literal_of_an_undefined_struct_is_reported_at_its_name() {
        let source = "fn main() -> i32 { let p = Missing { x: 1 }; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "Missing"));
    }

    #[test]
    fn a_literal_naming_a_field_the_struct_does_not_declare_is_reported_at_that_field() {
        let source = format!(
            "{POINT}fn main() -> i32 {{ let p = Point {{ x: 1, y: 2, z: 3 }}; return 0; }}\n"
        );

        let diagnostics = analyze_source(&source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(&source, "z"));
    }

    #[test]
    fn a_literal_leaving_a_declared_field_unspecified_names_what_is_missing() {
        let source = format!("{POINT}fn main() -> i32 {{ let p = Point {{ x: 1 }}; return 0; }}\n");

        let diagnostics = analyze_source(&source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains('y'), "{diagnostics:?}");
    }

    #[test]
    fn a_literal_specifying_the_same_field_twice_is_reported_at_the_repeat() {
        let source = format!(
            "{POINT}fn main() -> i32 {{ let p = Point {{ x: 1, y: 2, x: 3 }}; return 0; }}\n"
        );

        let diagnostics = analyze_source(&source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at_last(&source, "x"));
    }

    #[test]
    fn an_unknown_field_and_a_missing_one_are_reported_independently() {
        // 片方をもう片方の派生として抑止しない。独立した2つの誤りである。
        let source =
            format!("{POINT}fn main() -> i32 {{ let p = Point {{ x: 1, z: 3 }}; return 0; }}\n");

        let diagnostics = analyze_source(&source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    }

    #[test]
    fn a_complete_literal_of_a_struct_defined_later_is_not_rejected() {
        let source = "fn main() -> i32 { let p = Point { x: 1, y: 2 }; return 0; }\nstruct Point { x: i32, y: i32 }\n";

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn field_values_are_still_walked_when_the_struct_name_is_unknown() {
        let source = "fn main() -> i32 { let p = Missing { x: absent }; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "Missing"));
        assert_eq!(diagnostics[1].span, at(source, "absent"));
    }

    // --- 4.11 メンバアクセスを検査し、カスケードを抑止する ---

    #[test]
    fn an_unknown_member_of_an_annotated_binding_is_reported_at_the_access() {
        let source = format!(
            "{POINT}fn main() -> i32 {{ let p: Point = Point {{ x: 1, y: 2 }}; return p.z; }}\n"
        );

        let diagnostics = analyze_source(&source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at_last(&source, "z"));
    }

    #[test]
    fn a_declared_member_of_an_annotated_binding_is_accepted() {
        let source = format!(
            "{POINT}fn main() -> i32 {{ let p: Point = Point {{ x: 1, y: 2 }}; return p.x; }}\n"
        );

        assert!(analyze_source(&source).is_empty());
    }

    #[test]
    fn an_unknown_member_is_found_through_an_unannotated_struct_literal_initializer() {
        // 型が確定するのは型注釈か構造体リテラルの初期値から分かる場合に限る
        let source =
            format!("{POINT}fn main() -> i32 {{ let p = Point {{ x: 1, y: 2 }}; return p.z; }}\n");

        let diagnostics = analyze_source(&source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at_last(&source, "z"));
    }

    #[test]
    fn a_member_access_on_an_unresolved_name_adds_no_derived_diagnostic() {
        let source = "fn main() -> i32 { return missing.z; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "missing"));
    }

    #[test]
    fn a_member_access_on_a_value_that_is_not_a_struct_is_rejected() {
        let source = "fn main() -> i32 { let n = 1; return n.z; }\n";

        let diagnostics = analyze_source(source);

        // 対象が構造体でないことが主診断。戻り値との不一致は足さない
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains("i32"), "{diagnostics:?}");
        // 位置は対象そのもの。`n.z` の `n`
        let access = at(source, "n.z");
        assert_eq!(
            diagnostics[0].span,
            Span::new(access.start, access.start + 1)
        );
    }

    #[test]
    fn a_nested_member_access_follows_the_declared_field_type() {
        let source = concat!(
            "struct Inner { value: i32 }\n",
            "struct Outer { inner: Inner }\n",
            "fn main() -> i32 { let o: Outer = Outer { inner: Inner { value: 1 } }; return o.inner.missing; }\n"
        );

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "missing"));
    }

    #[test]
    fn a_nested_member_access_that_names_a_declared_field_is_accepted() {
        let source = concat!(
            "struct Inner { value: i32 }\n",
            "struct Outer { inner: Inner }\n",
            "fn main() -> i32 { let o: Outer = Outer { inner: Inner { value: 1 } }; return o.inner.value; }\n"
        );

        assert!(analyze_source(source).is_empty());
    }

    // --- 4.12 意味解析の入口と pass継続規則 ---

    #[test]
    fn a_clean_program_yields_a_model_with_declarations_and_an_emission_order() {
        let source = concat!(
            "struct Inner { value: i32 }\n",
            "struct Outer { inner: Inner }\n",
            "fn take(flag: bool) -> Inner { let local: u8 = 0; return Inner { value: 1 }; }\n"
        );

        let model = analyze_semantics(&parse_ok(source)).expect("a clean program must resolve");

        assert_eq!(
            *model.resolved_type_at(at(source, "flag")),
            ResolvedType::Bool
        );
        assert_eq!(
            *model.resolved_type_at(at(source, "local")),
            int_ty(IntWidth::W8, false)
        );
        // 含まれる側が先に出る。全構造体がちょうど1回現れる。
        let struct_order = model
            .type_definitions()
            .iter()
            .filter_map(|definition| match definition {
                TypeDefinition::Struct(id) => Some(*id),
                TypeDefinition::Array(_)
                | TypeDefinition::Tuple(_)
                | TypeDefinition::Enum(_)
                | TypeDefinition::Slice(_) => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            struct_order,
            vec![StructId(0), StructId(1)],
            "Inner must precede Outer"
        );
    }

    #[test]
    fn passes_do_not_short_circuit_one_another() {
        // P2の未解決フィールド型とP4の未定義変数は独立した誤りで、両方報告される
        let source = concat!(
            "struct Holder { field: Missing }\n",
            "fn main() -> i32 { return absent; }\n"
        );

        let diagnostics =
            analyze_semantics(&parse_ok(source)).expect_err("both mistakes must be reported");

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "Missing"));
        assert_eq!(diagnostics[1].span, at(source, "absent"));
    }

    #[test]
    fn a_cycle_does_not_stop_the_body_walk() {
        // P3が循環を報告しても、P4の独立した誤りは失われない
        let source = concat!(
            "struct Loop { self_field: Loop }\n",
            "fn main() -> i32 { return absent; }\n"
        );

        let diagnostics =
            analyze_semantics(&parse_ok(source)).expect_err("both mistakes must be reported");

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    }

    #[test]
    fn no_model_is_produced_when_any_pass_reported() {
        let source = "fn main() -> i32 { return absent; }\n";

        assert!(analyze_semantics(&parse_ok(source)).is_err());
    }

    #[test]
    fn the_model_carries_every_struct_exactly_once_in_its_emission_order() {
        let source = concat!(
            "struct A { value: i32 }\n",
            "struct B { a: A }\n",
            "struct C { value: i32 }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let model = analyze_semantics(&parse_ok(source)).expect("a clean program must resolve");

        let mut seen = model
            .type_definitions()
            .iter()
            .filter_map(|definition| match definition {
                TypeDefinition::Struct(id) => Some(*id),
                TypeDefinition::Array(_)
                | TypeDefinition::Tuple(_)
                | TypeDefinition::Enum(_)
                | TypeDefinition::Slice(_) => None,
            })
            .collect::<Vec<_>>();
        seen.sort_by_key(|id| id.0);
        assert_eq!(seen, vec![StructId(0), StructId(1), StructId(2)]);
    }

    #[test]
    fn local_wrapper_order_uses_declaration_spans_instead_of_type_table_insertion_order() {
        let source = concat!(
            "fn main() -> i32 {\n",
            "  let first: [[i32; 2]; 3] = [[1, 2], [3, 4], [5, 6]];\n",
            "  let second: [bool; 4] = [true, false, true, false];\n",
            "  return 0;\n",
            "}\n",
        );
        let model = analyze_semantics(&parse_ok(source)).expect("a clean program must resolve");
        let mut reordered = model.declarations.clone();
        reordered.entries.reverse();

        let reordered_definitions = crate::struct_graph::definition_order(
            &model.structs,
            &[],
            &[],
            reordered.declared_aggregate_types_in_declaration_order(&model.structs, &model.enums),
        );

        assert_eq!(reordered_definitions, model.type_definitions());
        assert_eq!(
            model.type_definitions().len(),
            3,
            "the nested first local contributes two wrappers and the second contributes one"
        );
    }

    #[test]
    fn array_signatures_are_accepted_and_each_layer_is_defined_once() {
        let source = concat!(
            "fn pass(a: [[i32; 3]; 2], b: [[i32; 3]; 2]) -> [[bool; 1]; 1] {\n",
            "  return [[true]];\n",
            "}\n",
        );

        let model = analyze_semantics(&parse_ok(source))
            .expect("array parameters, returns and nested signatures must be accepted");

        let array = |element: ResolvedType, length| ResolvedType::Array {
            element: Box::new(element),
            length,
        };
        let int = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };
        let bool_row = array(ResolvedType::Bool, 1);
        let int_row = array(int, 3);
        // 戻り値型は関数名の位置を鍵にするので、parameterより先に並ぶ。
        assert_eq!(
            model.type_definitions(),
            [
                TypeDefinition::Array(bool_row.clone()),
                TypeDefinition::Array(array(bool_row, 1)),
                TypeDefinition::Array(int_row.clone()),
                TypeDefinition::Array(array(int_row, 2)),
            ]
        );
    }

    // --- 拒否済みglobal宣言のカスケード抑止 ---

    #[test]
    fn a_call_to_a_rejected_function_adds_no_derived_diagnostic() {
        // 宣言で1件出している。呼び出し位置で引数個数まで重ねると、1つの誤りが2件になる。
        for source in [
            "struct S { x: i32 }\nfn S() -> i32 { return 0; }\nfn main() -> i32 { return S(1); }\n",
            "fn Unit() -> i32 { return 0; }\nfn main() -> i32 { return Unit(1); }\n",
        ] {
            let diagnostics = analyze_source(source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
        }
    }

    #[test]
    fn a_literal_of_a_rejected_struct_adds_no_derived_diagnostic() {
        let source =
            "struct Unit { x: i32 }\nfn main() -> i32 { let p = Unit { x: 1 }; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("reserved"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_genuinely_undefined_name_is_still_reported() {
        // 拒否済みの抑止が、本当に未定義な名前まで黙らせてはいけない
        let undefined_call = "fn main() -> i32 { return absent(1); }\n";
        let undefined_literal = "fn main() -> i32 { let p = Absent { x: 1 }; return 0; }\n";

        let call_diagnostics = analyze_source(undefined_call);
        assert_eq!(call_diagnostics.len(), 1, "{call_diagnostics:?}");
        assert!(
            call_diagnostics[0].message.contains("undefined function"),
            "{call_diagnostics:?}"
        );

        let literal_diagnostics = analyze_source(undefined_literal);
        assert_eq!(literal_diagnostics.len(), 1, "{literal_diagnostics:?}");
        assert!(
            literal_diagnostics[0].message.contains("undefined struct"),
            "{literal_diagnostics:?}"
        );
    }

    // --- 索引から外した宣言も型位置は検査する ---

    #[test]
    fn type_positions_of_a_rejected_declaration_are_still_checked() {
        // 名前索引から外すことと、宣言の中身を検査対象から外すことは別の判断である。
        // 予約名と、パラメータ・戻り値の未知型は互いに独立した誤り。
        let source = "fn Unit(x: Missing) -> AlsoMissing { return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
    }

    #[test]
    fn type_positions_of_a_rejected_struct_are_still_checked() {
        let source = "struct Unit { x: Missing }\nfn main() -> i32 { return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    }

    #[test]
    fn type_positions_of_a_duplicate_declaration_are_still_checked() {
        for source in [
            "struct S { x: i32 }\nstruct S { y: Missing }\nfn main() -> i32 { return 0; }\n",
            "fn g() -> i32 { return 0; }\nfn g(x: Missing) -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n",
        ] {
            let diagnostics = analyze_source(source);
            assert_eq!(diagnostics.len(), 2, "{source}: {diagnostics:?}");
        }
    }

    // --- 呼び出し位置の識別子もスコープを通す ---

    #[test]
    fn calling_a_name_inside_its_own_initializer_is_used_before_initialization() {
        // ここでglobal関数へ落とすと、生成Cは `i32 f = f();` になりgccが通らない。
        let source =
            "fn f() -> i32 { return 1; }\nfn main() -> i32 { let f: i32 = f(); return f; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("before it is initialized"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn calling_an_initialized_local_is_rejected_as_not_a_function() {
        let source =
            "fn f() -> i32 { return 1; }\nfn main() -> i32 { let g: i32 = 1; return g(); }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("not a function"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_parameter_shadowing_a_function_is_not_callable() {
        let source = "fn f() -> i32 { return 1; }\nfn main(f: i32) -> i32 { return f(); }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("not a function"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_global_function_is_callable_when_no_local_shadows_it() {
        let source = "fn f() -> i32 { return 1; }\nfn main() -> i32 { return f(); }\n";

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn calling_a_local_rejected_at_its_declaration_adds_no_derived_diagnostic() {
        let source = "struct S { x: i32 }\nfn main() -> i32 { let S: i32 = 1; return S(); }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    }

    // --- 呼び出し先が引けなくても引数は検査する ---

    #[test]
    fn arguments_are_checked_when_an_initialized_local_shadows_the_callee() {
        // 呼び出し先が関数でないことと、引数が未定義であることは独立した誤り。
        let source = "fn main() -> i32 { let g: i32 = 0; return g(absent); }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("not a function"),
            "{diagnostics:?}"
        );
        assert!(
            diagnostics[1]
                .message
                .contains("undefined variable `absent`"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn arguments_are_checked_when_the_callee_is_the_binding_being_initialized() {
        let source = "fn main() -> i32 { let f: i32 = f(absent); return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("before it is initialized"),
            "{diagnostics:?}"
        );
        assert!(
            diagnostics[1]
                .message
                .contains("undefined variable `absent`"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn arguments_are_checked_when_the_callee_is_a_local_rejected_at_its_declaration() {
        // 呼び出し位置では派生診断を足さないが、引数の誤りは派生ではない。
        let source = "fn main() -> i32 { let a = absent; return a(nope); }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("undefined variable `absent`"),
            "{diagnostics:?}"
        );
        assert!(
            diagnostics[1].message.contains("undefined variable `nope`"),
            "{diagnostics:?}"
        );
    }

    // --- 重複したフィールドの型も検査する ---

    #[test]
    fn a_duplicate_struct_field_still_has_its_type_resolved() {
        // 名前が重複していることと、書かれた型が引けないことは独立した誤り。
        let source = "struct S { x: i32, x: Missing }\nfn main() -> i32 { return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("duplicate field"),
            "{diagnostics:?}"
        );
        assert!(
            diagnostics[1]
                .message
                .contains("undefined type name `Missing`"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_duplicate_unit_field_reports_only_the_duplicate_name() {
        let source = "struct S { x: i32, x: Unit }";
        let start = source.rfind('x').unwrap();
        assert_eq!(
            analyze_source(source),
            [Diagnostic::new(
                "duplicate field declaration `x`",
                Span::new(start, start + 1)
            )]
        );
    }

    #[test]
    fn a_duplicate_field_inside_a_rejected_struct_still_has_its_type_resolved() {
        let source = "struct Unit { x: i32, x: Missing }\nfn main() -> i32 { return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 3, "{diagnostics:?}");
    }

    // --- 本体走査は定義自身のシグネチャを使う ---

    #[test]
    fn a_rejected_function_still_analyses_its_body_with_its_declared_parameter_types() {
        // 名前を索引から外すのは参照の引き当てを止めるためで、その定義の本体を
        // 検査対象から外すためではない。名前の衝突と未知フィールドは独立した誤り。
        let source = concat!(
            "struct S { x: i32 }\n",
            "fn S(p: S) -> i32 { return p.bad; }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("conflicts with struct name"),
            "{diagnostics:?}"
        );
        assert!(
            diagnostics[1].message.contains("has no field `bad`"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_duplicate_function_does_not_borrow_the_other_definitions_signature() {
        // 2つ目の `f` の `p` は B。1つ目の A を流用すると、正しい記述へ誤った診断が付く。
        let source = concat!(
            "struct A { x: i32 }\n",
            "struct B { y: i32 }\n",
            "fn f(p: A) -> i32 { return p.x; }\n",
            "fn f(p: B) -> i32 { return p.y; }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("duplicate function"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_duplicate_function_reports_its_own_body_error_against_its_own_types() {
        let source = concat!(
            "struct A { x: i32 }\n",
            "struct B { y: i32 }\n",
            "fn f(p: A) -> i32 { return p.x; }\n",
            "fn f(p: B) -> i32 { return p.bad; }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[1].message.contains("`B` has no field `bad`"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_function_named_unit_still_analyses_its_body() {
        let source = concat!(
            "struct S { x: i32 }\n",
            "fn Unit(p: S) -> i32 { return p.bad; }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
    }

    // --- 注釈は初期値へ期待型として届く ---

    #[test]
    fn an_initializer_of_another_type_is_rejected_at_the_initializer() {
        for (source, initializer, expected) in [
            (
                "struct Point { x: i32 }\nfn main() -> i32 { let p: Point = 0; return 0; }\n",
                "= 0",
                "expected `Point`, found `i32`",
            ),
            (
                "fn main() -> i32 { let v: [i32; 2] = 0; return 0; }\n",
                "= 0",
                "expected `[i32; 2]`, found `i32`",
            ),
            (
                "fn main() -> i32 { let b: bool = 1; return 0; }\n",
                "= 1",
                "expected `bool`, found `i32`",
            ),
            (
                "fn main() -> i32 { let f: f32 = 1; return 0; }\n",
                "= 1",
                "expected `f32`, found `i32`",
            ),
        ] {
            let diagnostics = analyze_source(source);
            let value = at(source, initializer);

            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, expected, "{source}");
            // 位置は初期値そのもの。`= ` の2文字ぶん先から始まる
            assert_eq!(
                diagnostics[0].span,
                Span::new(value.start + 2, value.end),
                "{source}"
            );
        }
    }

    #[test]
    fn an_annotation_reaches_the_literals_inside_the_initializer() {
        // 注釈の型が式の奥のリテラルまで届く。届かなければ既定の i32 と噛み合わない
        for source in [
            "fn main() -> i32 { let n: u64 = 1 + 2; return 0; }\n",
            "fn main() -> i32 { let v: [u64; 2] = [1, 2]; return 0; }\n",
            "fn main() -> i32 { let f: f32 = 1.5; return 0; }\n",
        ] {
            assert!(analyze_source(source).is_empty(), "{source}");
        }
    }

    #[test]
    fn an_array_element_of_another_type_is_rejected_at_that_element() {
        let source = "fn main() -> i32 { let v: [i32; 2] = [1, true]; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "expected `i32`, found `bool`");
        assert_eq!(diagnostics[0].span, at(source, "true"));
    }

    #[test]
    fn an_array_literal_with_the_wrong_element_count_is_rejected_at_the_literal() {
        let source = "fn main() -> i32 { let v: [i32; 3] = [1, 2]; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains('3') && diagnostics[0].message.contains('2'),
            "{diagnostics:?}"
        );
        assert_eq!(diagnostics[0].span, at(source, "[1, 2]"));
    }

    #[test]
    fn a_declaration_infers_unit_from_a_call() {
        let source = "fn nothing() { }\nfn main() -> i32 { let x = nothing(); x; return 0; }\n";
        let diagnostics = analyze_source(source);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn an_assignment_inside_an_initializer_checks_both_sides() {
        // 代入は左辺の型を右辺へ供給する
        let mismatch =
            "fn main() -> i32 { let mut y: i32 = 0; let x: i32 = y = true; return 0; }\n";
        let diagnostics = analyze_source(mismatch);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "expected `i32`, found `bool`");
        assert_eq!(diagnostics[0].span, at(mismatch, "true"));

        // 型が合っていても代入は値を持たないので、値が要る位置には置けない
        let value_position =
            "fn main() -> i32 { let mut y: i32 = 0; let x: i32 = y = 1; return 0; }\n";
        let diagnostics = analyze_source(value_position);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "assignment does not produce a value"
        );
        assert_eq!(diagnostics[0].span, at(value_position, "y = 1"));
    }

    #[test]
    fn a_declaration_whose_initializer_failed_to_resolve_adds_no_type_diagnostic() {
        let source = "fn main() -> i32 { let x: i32 = absent; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("undefined variable"),
            "{diagnostics:?}"
        );
    }

    // --- return・代入・条件式・式文の型整合 ---

    #[test]
    fn a_returned_value_of_another_type_is_rejected_at_that_value() {
        let source = "fn main() -> i32 { return true; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "expected `i32`, found `bool`");
        assert_eq!(diagnostics[0].span, at(source, "true"));
    }

    #[test]
    fn the_return_type_reaches_the_literals_inside_the_returned_value() {
        assert!(analyze_source("fn wide() -> u64 { return 1 + 2; }\n").is_empty());
    }

    #[test]
    fn unit_returns_reject_a_number_at_the_returned_expression() {
        for source in [
            "fn nothing() { return 1; }",
            "fn nothing() -> Unit { return 1; }",
        ] {
            let diagnostics = analyze_source(source);

            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "expected `Unit`, found `i32`");
            assert_eq!(diagnostics[0].span, at(source, "1"));
        }
    }

    #[test]
    fn an_assignment_supplies_the_left_type_to_the_right_side() {
        let source = "fn main() -> i32 { let mut x: i32 = 0; x = true; return x; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "expected `i32`, found `bool`");
        assert_eq!(diagnostics[0].span, at(source, "true"));

        // 型が合っていれば通る。右辺のリテラルは左辺の型で確定する
        assert!(
            analyze_source("fn main() -> u64 { let mut x: u64 = 0; x = 1 + 2; return x; }\n")
                .is_empty()
        );
    }

    // --- 代入検査: 場所・配列型・可変性 ---

    #[test]
    fn direct_assignment_to_an_immutable_local_is_rejected() {
        let source = "fn main() -> i32 { let n: i32 = 0; n = 1; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to immutable variable `n`"
        );
        let assign = at(source, "n = 1");
        assert_eq!(
            diagnostics[0].span,
            Span::new(assign.start, assign.start + 1)
        );
    }

    #[test]
    fn field_assignment_to_an_immutable_local_root_is_rejected() {
        let source = "struct Point { x: i32, y: i32 }\n\
             fn main() -> i32 { let p: Point = Point { x: 1, y: 2 }; p.x = 3; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to a field or element of immutable variable `p`"
        );
        assert_eq!(diagnostics[0].span, at(source, "p.x"));
    }

    #[test]
    fn direct_assignment_to_a_parameter_is_rejected() {
        let source = "fn f(n: i32) -> i32 { n = 1; return n; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to parameter `n`; parameters are immutable"
        );
        let assign = at(source, "n = 1");
        assert_eq!(
            diagnostics[0].span,
            Span::new(assign.start, assign.start + 1)
        );
    }

    #[test]
    fn field_assignment_to_a_parameter_root_is_rejected() {
        let source = "struct Point { x: i32, y: i32 }\n\
             fn f(p: Point) -> i32 { p.x = 3; return p.x; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to a field or element of parameter `p`; parameters are immutable"
        );
        assert_eq!(diagnostics[0].span, at(source, "p.x"));
    }

    #[test]
    fn assigning_to_a_non_place_expression_is_rejected() {
        for (source, fragment) in [
            (
                "fn g() -> i32 { return 0; } fn main() -> i32 { g() = 1; return 0; }\n",
                "g()",
            ),
            (
                "fn main() -> i32 { let x: i32 = 1; x + 1 = 2; return 0; }\n",
                "x + 1",
            ),
            ("fn g() {} fn main() -> i32 { g() = 1; return 0; }\n", "g()"),
            // 代入できない式との型不一致は、代入先の誤りから派生するので重ねない
            (
                "fn g() -> i32 { return 0; } fn main() -> i32 { g() = true; return 0; }\n",
                "g()",
            ),
            // 右辺のリテラルは左辺の型を手掛かりに型付けするので、既定型での派生診断は出ない
            (
                "fn g() -> i64 { return 0; } fn main() -> i32 { g() = 3000000000; return 0; }\n",
                "g()",
            ),
            (
                "struct B { xs: [i32; 2] } fn g() -> B { return B { xs: [1, 2] }; } fn main() -> i32 { g().xs = [3, 4]; return 0; }\n",
                "g().xs",
            ),
        ] {
            let diagnostics = analyze_source(source);

            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(
                diagnostics[0].message, "invalid left-hand side of assignment",
                "{source}"
            );
            assert_eq!(diagnostics[0].span, at_last(source, fragment), "{source}");
        }
    }

    #[test]
    fn assignment_as_a_destination_is_neither_a_place_nor_a_value() {
        let source = "fn main() -> i32 { let mut x: i32 = 0; (x = 1) = 2; return 0; }\n";
        let diagnostics = analyze_source(source);
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "invalid left-hand side of assignment"
        );
        assert_eq!(
            diagnostics[1].message,
            "assignment does not produce a value"
        );
        for diagnostic in diagnostics {
            assert_eq!(diagnostic.span, at(source, "x = 1"));
        }
    }

    #[test]
    fn array_typed_assignment_uses_the_existing_mutability_rule() {
        let mutable =
            "fn main() -> i32 { let mut xs: [i32; 2] = [1, 2]; xs = [3, 4]; return 0; }\n";
        assert!(analyze_source(mutable).is_empty(), "{mutable}");

        let immutable = "fn main() -> i32 { let xs: [i32; 2] = [1, 2]; xs = [3, 4]; return 0; }\n";
        let diagnostics = analyze_source(immutable);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to immutable variable `xs`"
        );
        let assign = at(immutable, "xs = [3, 4]");
        assert_eq!(
            diagnostics[0].span,
            Span::new(assign.start, assign.start + 2)
        );
    }

    #[test]
    fn mutable_array_typed_field_and_row_assignments_are_accepted() {
        let field_source = "struct Boxed { values: [i32; 2] }\n\
             fn main() -> i32 { let mut b: Boxed = Boxed { values: [1, 2] }; b.values = [3, 4]; return 0; }\n";
        assert!(
            analyze_source(field_source).is_empty(),
            "{:?}",
            analyze_source(field_source)
        );

        let row_source = "fn main() -> i32 { let mut m: [[i32; 2]; 2] = [[1, 2], [3, 4]]; m[0] = [5, 6]; return 0; }\n";
        assert!(
            analyze_source(row_source).is_empty(),
            "{:?}",
            analyze_source(row_source)
        );
    }

    #[test]
    fn array_typed_field_assignment_through_a_parameter_uses_parameter_mutability() {
        let source = "struct Boxed { values: [i32; 2] }\n\
             fn replace(b: Boxed) { b.values = [3, 4]; }\n";
        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to a field or element of parameter `b`; parameters are immutable"
        );
        assert_eq!(diagnostics[0].span, at(source, "b.values"));
    }

    #[test]
    fn array_assignment_length_mismatch_reports_only_the_existing_type_diagnostic() {
        let source =
            "fn main() -> i32 { let mut xs: [i32; 2] = [1, 2]; xs = [1, 2, 3]; return 0; }\n";
        let program = parse_ok(source);

        let diagnostics = analyze_semantics(&program).expect_err("the mismatch must be reported");

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("expected 2 elements")
                && diagnostics[0].message.contains("found 3"),
            "{diagnostics:?}"
        );
        assert_eq!(diagnostics[0].span, at(source, "[1, 2, 3]"));
    }

    #[test]
    fn immutable_array_assignment_reports_mutability_and_type_mismatch_independently() {
        let source = "fn main() -> i32 { let xs: [i32; 2] = [1, 2]; xs = [1, 2, 3]; return 0; }\n";
        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to immutable variable `xs`"
        );
        assert!(
            diagnostics[1].message.contains("expected 2 elements")
                && diagnostics[1].message.contains("found 3"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn call_result_plans_cover_array_struct_and_scalar_access_but_not_a_bare_call() {
        let source = "struct Matrix { grid: [[i32; 2]; 2], values: [i32; 2], x: i32 }\n\
             struct Holder { matrix: Matrix }\n\
             fn make_values() -> Matrix { return Matrix { grid: [[1, 2], [3, 4]], values: [5, 6], x: 7 }; }\n\
             fn make_grid() -> Matrix { return Matrix { grid: [[1, 2], [3, 4]], values: [5, 6], x: 7 }; }\n\
             fn make_scalar() -> Matrix { return Matrix { grid: [[1, 2], [3, 4]], values: [5, 6], x: 7 }; }\n\
             fn make_struct() -> Holder { return Holder { matrix: Matrix { grid: [[1, 2], [3, 4]], values: [5, 6], x: 7 } }; }\n\
             fn make_plain() -> Matrix { return Matrix { grid: [[1, 2], [3, 4]], values: [5, 6], x: 7 }; }\n\
             fn index() -> i32 { return 0; }\n\
             fn reads() -> i32 {\n\
                 let values: [i32; 2] = make_values().values;\n\
                 let row: [i32; 2] = make_grid().grid[index()];\n\
                 let scalar: i32 = make_scalar().x;\n\
                 let nested: Matrix = make_struct().matrix;\n\
                 let whole: Matrix = make_plain();\n\
                 return scalar;\n\
             }\n";
        let matrix = ResolvedType::Struct(StructId(0));

        assert_call_result_records(
            source,
            vec![
                call_record(
                    source,
                    "reads",
                    "make_values().values",
                    "make_values()",
                    matrix.clone(),
                ),
                call_record(
                    source,
                    "reads",
                    "make_grid().grid[index()]",
                    "make_grid()",
                    matrix.clone(),
                ),
                call_record(source, "reads", "make_scalar().x", "make_scalar()", matrix),
                call_record(
                    source,
                    "reads",
                    "make_struct().matrix",
                    "make_struct()",
                    ResolvedType::Struct(StructId(1)),
                ),
            ],
        );
    }

    #[test]
    fn call_result_plans_keep_independent_index_and_argument_chains() {
        let source = "struct Matrix { grid: [[i32; 2]; 2], values: [i32; 2], x: i32 }\n\
             struct Index { i: i32 }\n\
             fn make_nested() -> Matrix { return Matrix { grid: [[1, 2], [3, 4]], values: [5, 6], x: 7 }; }\n\
             fn make_from(n: i32) -> Matrix { return Matrix { grid: [[1, 2], [3, 4]], values: [5, 6], x: n }; }\n\
             fn pick_nested() -> Index { return Index { i: 0 }; }\n\
             fn pick_argument() -> Index { return Index { i: 1 }; }\n\
             fn nested() -> i32 {\n\
                 let row: [i32; 2] = make_nested().grid[pick_nested().i];\n\
                 return row[0];\n\
             }\n\
             fn argument() -> i32 {\n\
                 let values: [i32; 2] = make_from(pick_argument().i).values;\n\
                 return values[0];\n\
             }\n";
        let matrix = ResolvedType::Struct(StructId(0));
        let index = ResolvedType::Struct(StructId(1));

        assert_call_result_records(
            source,
            vec![
                call_record(
                    source,
                    "nested",
                    "make_nested().grid[pick_nested().i]",
                    "make_nested()",
                    matrix.clone(),
                ),
                call_record(
                    source,
                    "nested",
                    "pick_nested().i",
                    "pick_nested()",
                    index.clone(),
                ),
                call_record(
                    source,
                    "argument",
                    "make_from(pick_argument().i).values",
                    "make_from(pick_argument().i)",
                    matrix,
                ),
                call_record(
                    source,
                    "argument",
                    "pick_argument().i",
                    "pick_argument()",
                    index,
                ),
            ],
        );
    }

    #[test]
    fn call_result_plans_compose_with_an_assignment_anchor_without_nonmaximal_entries() {
        let source = "struct Matrix { grid: [[i32; 2]; 2] }\n\
             struct Index { i: i32 }\n\
             fn make_right() -> Matrix { return Matrix { grid: [[1, 2], [3, 4]] }; }\n\
             fn pick_left() -> Index { return Index { i: 0 }; }\n\
             fn other_right() -> Index { return Index { i: 1 }; }\n\
             fn assign() -> i32 {\n\
                 let mut m: [[i32; 2]; 2] = [[5, 6], [7, 8]];\n\
                 m[pick_left().i] = make_right().grid[other_right().i];\n\
                 return 0;\n\
             }\n";
        let matrix = ResolvedType::Struct(StructId(0));
        let index = ResolvedType::Struct(StructId(1));

        assert_call_result_records(
            source,
            vec![
                call_record(
                    source,
                    "assign",
                    "pick_left().i",
                    "pick_left()",
                    index.clone(),
                ),
                call_record(
                    source,
                    "assign",
                    "make_right().grid[other_right().i]",
                    "make_right()",
                    matrix,
                ),
                call_record(source, "assign", "other_right().i", "other_right()", index),
            ],
        );

        let model = analyze_ok(source);
        let assignment = model
            .array_assignments
            .plan_at(at_last(
                source,
                "m[pick_left().i] = make_right().grid[other_right().i]",
            ))
            .expect("the array assignment must keep its existing plan");
        assert_eq!(assignment.anchors.len(), 1, "{:?}", assignment.anchors);
        assert_eq!(
            assignment.anchors[0].access,
            at_last(source, "m[pick_left().i]")
        );
    }

    #[test]
    fn call_result_plans_record_array_returning_calls_under_index_and_field_access() {
        let source = "struct Point { x: i32, y: i32 }\n\
             struct Index { i: i32 }\n\
             fn make_one() -> [i32; 2] { let xs: [i32; 2] = [1, 2]; return xs; }\n\
             fn make_grid() -> [[i32; 2]; 2] { let g: [[i32; 2]; 2] = [[1, 2], [3, 4]]; return g; }\n\
             fn points() -> [Point; 2] { let ps: [Point; 2] = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }]; return ps; }\n\
             fn make_pick() -> [i32; 2] { let xs: [i32; 2] = [5, 6]; return xs; }\n\
             fn pick() -> Index { return Index { i: 0 }; }\n\
             fn reads() -> i32 {\n\
                 let a: i32 = make_one()[1];\n\
                 let b: i32 = make_grid()[0][1];\n\
                 let c: i32 = points()[0].x;\n\
                 let d: i32 = make_pick()[pick().i];\n\
                 return a;\n\
             }\n";
        let i32_ty = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };
        let array = |element: ResolvedType, length: u64| ResolvedType::Array {
            element: Box::new(element),
            length,
        };
        let row = array(i32_ty, 2);

        assert_call_result_records(
            source,
            vec![
                call_record(source, "reads", "make_one()[1]", "make_one()", row.clone()),
                call_record(
                    source,
                    "reads",
                    "make_grid()[0][1]",
                    "make_grid()",
                    array(row.clone(), 2),
                ),
                call_record(
                    source,
                    "reads",
                    "points()[0].x",
                    "points()",
                    array(ResolvedType::Struct(StructId(0)), 2),
                ),
                call_record(source, "reads", "make_pick()[pick().i]", "make_pick()", row),
                call_record(
                    source,
                    "reads",
                    "pick().i",
                    "pick()",
                    ResolvedType::Struct(StructId(1)),
                ),
            ],
        );
    }

    #[test]
    fn call_result_plans_skip_array_returning_calls_without_access() {
        let source = "fn make_one() -> [i32; 2] { let xs: [i32; 2] = [1, 2]; return xs; }\n\
             fn take(xs: [i32; 2]) -> i32 { return xs[0]; }\n\
             fn relay() -> [i32; 2] { return make_one(); }\n\
             fn bare() -> i32 {\n\
                 let whole: [i32; 2] = make_one();\n\
                 let n: i32 = take(make_one());\n\
                 return n;\n\
             }\n";

        assert_call_result_records(source, vec![]);
    }

    #[test]
    fn array_assignment_plans_cover_direct_field_literal_and_exclude_scalar_assignment() {
        let source = "struct Boxed { values: [i32; 2] }\n\
             fn main() -> i32 {\n\
                 let mut xs: [i32; 2] = [1, 2];\n\
                 let ys: [i32; 2] = [3, 4];\n\
                 xs = ys;\n\
                 xs = [5, 6];\n\
                 let mut b: Boxed = Boxed { values: [7, 8] };\n\
                 b.values = ys;\n\
                 let mut n: i32 = 0;\n\
                 n = 1;\n\
                 return 0;\n\
             }\n";
        let model = analyze_ok(source);
        let array_ty = ResolvedType::Array {
            element: Box::new(i32_ty()),
            length: 2,
        };

        let direct = model
            .array_assignments
            .plan_at(at(source, "xs = ys"))
            .expect("direct array assignment must have a plan");
        assert_eq!(direct.ty, array_ty);
        assert!(direct.anchors.is_empty());
        assert_eq!(direct.literal, None);

        let literal = model
            .array_assignments
            .plan_at(at(source, "xs = [5, 6]"))
            .expect("array literal assignment must have a plan");
        assert!(literal.anchors.is_empty());
        assert_eq!(literal.literal, Some(at(source, "[5, 6]")));

        let field = model
            .array_assignments
            .plan_at(at(source, "b.values = ys"))
            .expect("array field assignment must have a plan");
        assert!(field.anchors.is_empty());
        assert_eq!(field.literal, None);

        assert_eq!(model.array_assignments.plan_at(at(source, "n = 1")), None);
        assert_eq!(model.array_assignments.sites().len(), 3);
    }

    #[test]
    fn array_assignment_anchors_follow_only_the_left_hand_main_path() {
        let source = "fn f() -> i32 { return 0; }\n\
             fn g() -> i32 { return 1; }\n\
             fn main() -> i32 {\n\
                 let mut m: [[i32; 2]; 2] = [[1, 2], [3, 4]];\n\
                 let row: [i32; 2] = [5, 6];\n\
                 let i: i32 = 0;\n\
                 let indices: [i32; 2] = [0, 1];\n\
                 m[0] = row;\n\
                 m[i] = row;\n\
                 m[f()] = row;\n\
                 m[i + 1] = row;\n\
                 m[indices[f()]] = row;\n\
                 return 0;\n\
             }\n";
        let model = analyze_ok(source);

        assert!(
            model
                .array_assignments
                .plan_at(at(source, "m[0] = row"))
                .expect("row assignment must have a plan")
                .anchors
                .is_empty()
        );
        for (assignment, access) in [
            ("m[i] = row", "m[i]"),
            ("m[f()] = row", "m[f()]"),
            ("m[i + 1] = row", "m[i + 1]"),
            ("m[indices[f()]] = row", "m[indices[f()]]"),
        ] {
            let anchors = &model
                .array_assignments
                .plan_at(at(source, assignment))
                .expect("computed-index row assignment must have a plan")
                .anchors;
            assert_eq!(anchors.len(), 1, "{assignment}: {anchors:?}");
            assert_eq!(anchors[0].access, at(source, access));
        }
        assert_eq!(model.checked_operation_sites().len(), 1);
    }

    #[test]
    fn nested_array_assignment_anchors_keep_root_order_types_and_shadowing() {
        let source = "struct Point { values: [i32; 2] }\n\
             fn f() -> i32 { return 0; }\n\
             fn g() -> i32 { return 1; }\n\
             fn main() -> i32 {\n\
                 let mut m3: [[[i32; 2]; 2]; 2] = [[[1, 2], [3, 4]], [[5, 6], [7, 8]]];\n\
                 let row: [i32; 2] = [9, 10];\n\
                 m3[f()][g()] = row;\n\
                 m3[0][g()] = row;\n\
                 let mut ps: [Point; 2] = [Point { values: [1, 2] }, Point { values: [3, 4] }];\n\
                 ps[f()].values = row;\n\
                 let mut shadow: i32 = 0;\n\
                 if true {\n\
                     let mut shadow: [[[i32; 2]; 2]; 2] = [[[1, 2], [3, 4]], [[5, 6], [7, 8]]];\n\
                     shadow[f()][g()] = row;\n\
                 }\n\
                 return 0;\n\
             }\n";
        let model = analyze_ok(source);
        let row_ty = ResolvedType::Array {
            element: Box::new(i32_ty()),
            length: 2,
        };
        let matrix_ty = ResolvedType::Array {
            element: Box::new(row_ty.clone()),
            length: 2,
        };

        let first_assignment = at(source, "m3[f()][g()] = row");
        let first = model.array_assignments.plan_at(first_assignment).unwrap();
        assert_eq!(first.anchors.len(), 2, "{:?}", first.anchors);
        assert_eq!(first.anchors[0].access, at(source, "m3[f()]"));
        assert_eq!(first.anchors[1].access, at(source, "m3[f()][g()]"));
        assert_eq!(first.anchors[0].ty, matrix_ty);
        assert_eq!(first.anchors[1].ty, row_ty);

        let literal_outer = model
            .array_assignments
            .plan_at(at(source, "m3[0][g()] = row"))
            .unwrap();
        assert_eq!(literal_outer.anchors.len(), 1);
        assert_eq!(literal_outer.anchors[0].access, at(source, "m3[0][g()]"));
        assert_eq!(literal_outer.anchors[0].ty, row_ty);

        let field = model
            .array_assignments
            .plan_at(at(source, "ps[f()].values = row"))
            .unwrap();
        assert_eq!(field.anchors.len(), 1);
        assert_eq!(field.anchors[0].access, at(source, "ps[f()]"));
        assert_eq!(field.anchors[0].ty, ResolvedType::Struct(StructId(0)));

        let shadowed = model
            .array_assignments
            .plan_at(at(source, "shadow[f()][g()] = row"))
            .unwrap();
        assert_eq!(shadowed.anchors.len(), 2);
        assert_eq!(shadowed.anchors[0].access, at(source, "shadow[f()]"));
        assert_eq!(shadowed.anchors[1].access, at(source, "shadow[f()][g()]"));
        assert_eq!(shadowed.anchors[0].ty, matrix_ty);
        assert_eq!(shadowed.anchors[1].ty, row_ty);
    }

    #[test]
    fn mutable_root_updates_are_accepted_directly_by_field_by_element_and_across_multiple_levels() {
        let source = "struct Point { x: i32, y: i32 }\n\
             struct Boxed { values: [i32; 2] }\n\
             fn main() -> i32 {\n\
                 let mut n: i32 = 0;\n\
                 n = 1;\n\
                 let mut p: Point = Point { x: 1, y: 2 };\n\
                 p.x = 3;\n\
                 let mut xs: [i32; 2] = [1, 2];\n\
                 xs[0] = 5;\n\
                 let mut b: Boxed = Boxed { values: [1, 2] };\n\
                 b.values[0] = 9;\n\
                 return 0;\n\
             }\n";

        assert!(
            analyze_source(source).is_empty(),
            "{:?}",
            analyze_source(source)
        );
    }

    #[test]
    fn an_undefined_assignment_target_reports_only_the_undefined_name() {
        let source = "fn main() -> i32 { missing = 1; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("undefined variable"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn an_undefined_field_assignment_target_reports_only_the_undefined_field() {
        let source = "struct Point { x: i32 }\n\
             fn main() -> i32 { let p: Point = Point { x: 1 }; p.z = 1; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("has no field `z`"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_rejected_redeclaration_does_not_add_a_mutability_diagnostic() {
        // 再宣言が拒否されると先の束縛が残る。どちらかに`mut`があれば利用者は可変を意図して
        // いるので、先の束縛の可変性で代入を咎めると再宣言から派生した診断になる
        for source in [
            "fn f(a: i32, mut a: i32) { a = 1; }\n",
            "fn f(mut a: i32, a: i32) { a = 1; }\n",
            "fn f(a: i32) { let mut a = 1; a = 2; }\n",
            "fn main() -> i32 { let a = 1; let mut a = 2; a = 3; return a; }\n",
            "fn main() -> i32 { let mut a = 1; let a = 2; a = 3; return a; }\n",
        ] {
            let diagnostics = analyze_source(source);

            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message.starts_with("duplicate")),
                "{source}: {diagnostics:?}"
            );
            assert!(
                !diagnostics
                    .iter()
                    .any(|d| d.message.starts_with("cannot assign")),
                "{source}: {diagnostics:?}"
            );
        }
    }

    #[test]
    fn a_redeclaration_without_mut_still_rejects_the_update() {
        let source = "fn main() -> i32 { let a = 1; let a = 2; a = 3; return a; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.starts_with("duplicate"),
            "{diagnostics:?}"
        );
        assert_eq!(
            diagnostics[1].message,
            "cannot assign to immutable variable `a`"
        );
    }

    #[test]
    fn a_badly_typed_index_assignment_target_reports_only_the_index_error() {
        let source = "fn main() -> i32 { let xs: [i32; 2] = [1, 2]; xs[true] = 1; return 0; }\n";

        // 不変rootにしておかないと、添字の失敗後に型付けが続いても可変性の診断が出ず区別できない
        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "true"), "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("an array index does not accept"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn an_immutable_local_with_a_mismatched_value_reports_both_in_source_order() {
        let source = "fn main() -> i32 { let n: i32 = 0; n = true; return 0; }\n";
        let program = parse_ok(source);

        let diagnostics =
            analyze_semantics(&program).expect_err("both diagnostics must be reported");

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to immutable variable `n`"
        );
        assert_eq!(diagnostics[1].message, "expected `i32`, found `bool`");
        assert!(diagnostics[0].span.start < diagnostics[1].span.start);
    }

    #[test]
    fn two_independent_immutable_assignments_are_both_reported_in_source_order() {
        let source =
            "fn main() -> i32 { let n: i32 = 0; let m: i32 = 0; n = 1; m = 2; return 0; }\n";
        let program = parse_ok(source);

        let diagnostics =
            analyze_semantics(&program).expect_err("both violations must be reported");

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to immutable variable `n`"
        );
        assert_eq!(
            diagnostics[1].message,
            "cannot assign to immutable variable `m`"
        );
        assert!(diagnostics[0].span.start < diagnostics[1].span.start);
    }

    #[test]
    fn scalar_and_struct_array_elements_are_judged_by_mutability_only() {
        // 配列のscalar要素は、代入先の型が配列ではなくscalarなのでmutabilityだけで判定される。
        let mutable_scalar =
            "fn main() -> i32 { let mut xs: [i32; 2] = [1, 2]; xs[0] = 5; return 0; }\n";
        assert!(analyze_source(mutable_scalar).is_empty());

        let immutable_scalar =
            "fn main() -> i32 { let xs: [i32; 2] = [1, 2]; xs[0] = 5; return 0; }\n";
        let diagnostics = analyze_source(immutable_scalar);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to a field or element of immutable variable `xs`"
        );

        // 配列のstruct要素も同様に、代入先の型はstructなのでmutabilityだけで判定される。
        let struct_decl = "struct Point { x: i32, y: i32 }\n";
        let mutable_struct_element = format!(
            "{struct_decl}fn main() -> i32 {{ let mut ps: [Point; 2] = [Point {{ x: 1, y: 2 }}, Point {{ x: 3, y: 4 }}]; ps[0] = Point {{ x: 5, y: 6 }}; return 0; }}\n"
        );
        assert!(
            analyze_source(&mutable_struct_element).is_empty(),
            "{:?}",
            analyze_source(&mutable_struct_element)
        );

        let immutable_struct_element = format!(
            "{struct_decl}fn main() -> i32 {{ let ps: [Point; 2] = [Point {{ x: 1, y: 2 }}, Point {{ x: 3, y: 4 }}]; ps[0] = Point {{ x: 5, y: 6 }}; return 0; }}\n"
        );
        let diagnostics = analyze_source(&immutable_struct_element);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to a field or element of immutable variable `ps`"
        );
    }

    #[test]
    fn whole_struct_with_an_array_field_is_judged_by_mutability_only() {
        let struct_decl = "struct Boxed { values: [i32; 2] }\n";

        let mutable = format!(
            "{struct_decl}fn main() -> i32 {{ let mut b: Boxed = Boxed {{ values: [1, 2] }}; let c: Boxed = Boxed {{ values: [3, 4] }}; b = c; return 0; }}\n"
        );
        assert!(
            analyze_source(&mutable).is_empty(),
            "{:?}",
            analyze_source(&mutable)
        );

        let immutable = format!(
            "{struct_decl}fn main() -> i32 {{ let b: Boxed = Boxed {{ values: [1, 2] }}; let c: Boxed = Boxed {{ values: [3, 4] }}; b = c; return 0; }}\n"
        );
        let diagnostics = analyze_source(&immutable);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to immutable variable `b`"
        );
    }

    #[test]
    fn assignment_mutability_follows_the_shadowing_resolved_binding_in_both_directions() {
        // 外側が不変でも、内側の可変な同名shadowingへの代入は受理される。
        let inner_mutable = "fn main() -> i32 {\n\
             let x: i32 = 1;\n\
             if true {\n\
                 let mut x: i32 = 2;\n\
                 x = 3;\n\
             }\n\
             return 0;\n\
             }\n";
        assert!(
            analyze_source(inner_mutable).is_empty(),
            "{:?}",
            analyze_source(inner_mutable)
        );

        // 外側が可変でも、内側の不変な同名shadowingへの代入は拒否される。
        let inner_immutable = "fn main() -> i32 {\n\
             let mut x: i32 = 1;\n\
             if true {\n\
                 let x: i32 = 2;\n\
                 x = 3;\n\
             }\n\
             return 0;\n\
             }\n";
        let diagnostics = analyze_source(inner_immutable);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "cannot assign to immutable variable `x`"
        );
        let assign = at(inner_immutable, "x = 3");
        assert_eq!(
            diagnostics[0].span,
            Span::new(assign.start, assign.start + 1)
        );
    }

    #[test]
    fn a_condition_that_is_not_bool_is_rejected_at_the_condition() {
        for (source, fragment) in [
            ("fn main() -> i32 { if 1 { return 1; } return 0; }\n", "1 {"),
            (
                "fn main() -> i32 { while 1 { return 1; } return 0; }\n",
                "1 {",
            ),
        ] {
            let diagnostics = analyze_source(source);
            let found = at(source, fragment);

            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(
                diagnostics[0].message, "expected `bool`, found `i32`",
                "{source}"
            );
            assert_eq!(
                diagnostics[0].span,
                Span::new(found.start, found.start + 1),
                "{source}"
            );
        }
    }

    #[test]
    fn a_statement_may_discard_a_unit_call() {
        let source = "fn nothing() { }\nfn main() -> i32 { nothing(); return 0; }\n";

        assert!(
            analyze_source(source).is_empty(),
            "{:?}",
            analyze_source(source)
        );
    }

    #[test]
    fn the_highest_ranked_cause_is_the_only_diagnostic() {
        // `bool + i32` は演算子が受理しない型領域。親の不一致は足さない
        let source = "fn main() -> i32 { let b: bool = true; let n = b + 1; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("does not accept"),
            "{diagnostics:?}"
        );
    }

    // --- 非 Unit 関数の全経路 return ---

    #[test]
    fn a_function_with_a_path_that_returns_no_value_is_rejected_at_its_name() {
        let source = "fn f() -> i32 { let x: i32 = 1; }\nfn main() -> i32 { return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("does not return a value"),
            "{diagnostics:?}"
        );
        // 位置は関数名。`fn` の `f` ではない
        assert_eq!(
            diagnostics[0].span,
            Span::new(at(source, "f()").start, at(source, "f()").start + 1)
        );
    }

    #[test]
    fn a_function_returning_on_every_path_is_accepted() {
        for source in [
            "fn f() -> i32 { return 1; }\nfn main() -> i32 { return 0; }\n",
            concat!(
                "fn f() -> i32 { if true { return 1; } else { return 2; } }\n",
                "fn main() -> i32 { return 0; }\n"
            ),
            concat!(
                "fn f() -> i32 { if true { return 1; } return 2; }\n",
                "fn main() -> i32 { return 0; }\n"
            ),
        ] {
            assert!(analyze_source(source).is_empty(), "{source}");
        }
    }

    #[test]
    fn a_function_without_a_return_type_needs_no_returning_path() {
        let source = "fn nothing() { let x: i32 = 1; }\nfn main() -> i32 { return 0; }\n";

        assert!(
            analyze_source(source).is_empty(),
            "{:?}",
            analyze_source(source)
        );
    }

    #[test]
    fn a_loop_is_not_counted_as_a_returning_path() {
        // 条件が定数でも数えない。数えると判定が定数畳み込みの範囲に依存する
        let source = "fn f() -> i32 { while true { return 1; } }\nfn main() -> i32 { return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        // 位置は関数名。`fn` の `f` ではない
        assert_eq!(
            diagnostics[0].span,
            Span::new(at(source, "f()").start, at(source, "f()").start + 1)
        );
    }

    // --- 明示変換の型検査（Task 4.2） ---

    #[test]
    fn a_conversion_between_integer_types_is_accepted() {
        for source in [
            "fn main() -> i32 { let n: i64 = 1; let m: i32 = n as i32; return m; }\n",
            "fn main() -> i32 { let n: u8 = 1; let m: u64 = n as u64; return 0; }\n",
            "fn main() -> i32 { let n: i64 = 1; let m: u8 = n as i32 as u8; return 0; }\n",
        ] {
            assert!(
                analyze_source(source).is_empty(),
                "{source}: {:?}",
                analyze_source(source)
            );
        }
    }

    #[test]
    fn a_conversion_whose_source_or_target_is_not_an_integer_is_unsupported() {
        for (source, fragment) in [
            (
                "fn main() -> i32 { let x: i32 = 1.5 as i32; return 0; }\n",
                "1.5 as i32",
            ),
            (
                "fn main() -> i32 { let n: i32 = 1; let x: f64 = n as f64; return 0; }\n",
                "n as f64",
            ),
            (
                "fn main() -> i32 { let b: bool = true; let x: i32 = b as i32; return 0; }\n",
                "b as i32",
            ),
        ] {
            let diagnostics = analyze_source(source);

            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert!(
                diagnostics[0].message.contains("unsupported"),
                "{source}: {diagnostics:?}"
            );
            // 位置は変換式の全体
            assert_eq!(diagnostics[0].span, at(source, fragment), "{source}");
        }
    }

    #[test]
    fn a_constant_that_does_not_fit_the_target_is_rejected_at_the_whole_conversion() {
        for (source, fragment) in [
            (
                "fn main() -> i32 { let x: u8 = 300 as u8; return 0; }\n",
                "300 as u8",
            ),
            (
                "fn main() -> i32 { let x: u8 = -1 as u8; return 0; }\n",
                "-1 as u8",
            ),
        ] {
            let diagnostics = analyze_source(source);

            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert!(
                diagnostics[0].message.contains("u8"),
                "{source}: {diagnostics:?}"
            );
            assert_eq!(diagnostics[0].span, at(source, fragment), "{source}");
        }
    }

    #[test]
    fn a_negative_constant_conversion_does_not_become_a_unary_minus_error() {
        // 変換先をオペランドへ伝播させると、`-1` が u8 として型付けされ
        // 「符号なし整数への単項マイナス」という別の誤りに化ける
        let source = "fn main() -> i32 { let x: u8 = -1 as u8; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert!(!diagnostics[0].message.contains("unary"), "{diagnostics:?}");
    }

    #[test]
    fn a_constant_inside_the_target_range_is_accepted() {
        for source in [
            "fn main() -> i32 { let x: u8 = 255 as u8; return 0; }\n",
            "fn main() -> i32 { let x: i8 = -128 as i8; return 0; }\n",
        ] {
            assert!(
                analyze_source(source).is_empty(),
                "{source}: {:?}",
                analyze_source(source)
            );
        }
    }

    #[test]
    fn the_gate_carries_the_source_type_of_each_conversion() {
        let source = "fn main() -> i32 { let n: i64 = 1; let m: i32 = n as i32; return m; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let plan = model.cast_plan_at(at(source, "n as i32"));

        assert_eq!(plan.source, int_ty(IntWidth::W64, true));
        assert_eq!(plan.target, int_ty(IntWidth::W32, true));
    }

    #[test]
    fn the_gate_lists_the_conversion_pairs_in_a_deterministic_order() {
        // 同じ組は 1 度だけ。順序は入力の書き方に依存しない
        let source = concat!(
            "fn main() -> i32 {
",
            "    let a: i64 = 1;
",
            "    let b: u8 = a as u8;
",
            "    let c: i32 = a as i32;
",
            "    let d: u8 = a as u8;
",
            "    return 0;
",
            "}
"
        );
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let pairs: Vec<(ResolvedType, ResolvedType)> = model
            .integer_cast_pairs()
            .iter()
            .map(|plan| (plan.source.clone(), plan.target.clone()))
            .collect();

        assert_eq!(
            pairs,
            vec![
                (int_ty(IntWidth::W64, true), int_ty(IntWidth::W32, true)),
                (int_ty(IntWidth::W64, true), int_ty(IntWidth::W8, false)),
            ]
        );
    }

    #[test]
    fn a_program_without_conversions_lists_no_pairs() {
        let program = parse_ok("fn main() -> i32 { return 0; }\n");

        let model = analyze_semantics(&program).expect("a valid program");

        assert!(model.integer_cast_pairs().is_empty());
    }

    // --- 型が確定した演算をその場で記録する ---

    #[test]
    fn a_binary_arithmetic_operation_on_a_resolved_integer_type_gets_a_plan() {
        let source =
            "fn main() -> i32 { let a: i32 = 1; let b: i32 = 2; let x: i32 = a + b; return x; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let plan = model
            .arithmetic_plan_at(at(source, "a + b"))
            .expect("addition on a resolved integer type must carry a plan");

        assert_eq!(plan.op, CheckedOp::Add);
        assert_eq!(plan.ty, int_ty(IntWidth::W32, true));
    }

    #[test]
    fn each_checked_binary_operator_maps_to_its_own_op() {
        let cases = [
            ("a + b", CheckedOp::Add),
            ("a - b", CheckedOp::Sub),
            ("a * b", CheckedOp::Mul),
            ("a / b", CheckedOp::Div),
            ("a % b", CheckedOp::Rem),
        ];
        for (fragment, expected) in cases {
            let source = format!(
                "fn main() -> i32 {{ let a: i32 = 4; let b: i32 = 2; let x: i32 = {fragment}; return x; }}\n"
            );
            let program = parse_ok(&source);

            let model = analyze_semantics(&program).expect("a valid program");
            let plan = model
                .arithmetic_plan_at(at(&source, fragment))
                .unwrap_or_else(|| panic!("{fragment} must carry a plan"));

            assert_eq!(plan.op, expected, "{fragment}");
        }
    }

    #[test]
    fn unary_minus_on_a_signed_integer_gets_a_neg_plan() {
        let source = "fn main() -> i32 { let a: i32 = 1; let x: i32 = -a; return x; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let plan = model
            .arithmetic_plan_at(at(source, "-a"))
            .expect("unary minus on a signed integer must carry a plan");

        assert_eq!(plan.op, CheckedOp::Neg);
        assert_eq!(plan.ty, int_ty(IntWidth::W32, true));
    }

    #[test]
    fn floating_point_arithmetic_gets_no_plan() {
        let source = "fn main() -> i32 { let a: f64 = 1.0; let b: f64 = 2.0; let x: f64 = a + b; return 0; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");

        assert_eq!(model.arithmetic_plan_at(at(source, "a + b")), None);
    }

    #[test]
    fn comparison_and_logical_operators_get_no_plan() {
        let source = "fn main() -> i32 { let a: i32 = 1; let b: i32 = 2; let c: bool = a < b; let d: bool = c && c; return 0; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");

        assert_eq!(model.arithmetic_plan_at(at(source, "a < b")), None);
        assert_eq!(model.arithmetic_plan_at(at(source, "c && c")), None);
    }

    // --- 確定待ちの保留群が検査付き演算の位置も運ぶ ---

    #[test]
    fn a_pending_literal_addition_gets_a_plan_once_the_default_type_is_chosen() {
        let source = "fn main() -> i32 { return 2 + 3; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let plan = model
            .arithmetic_plan_at(at(source, "2 + 3"))
            .expect("a pending addition finalized to i32 must carry a plan");

        assert_eq!(plan.op, CheckedOp::Add);
        assert_eq!(plan.ty, int_ty(IntWidth::W32, true));
    }

    #[test]
    fn a_pending_literal_addition_gets_a_plan_at_the_annotated_type() {
        let source = "fn main() -> i32 { let x: u64 = 1 + 2; return 0; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let plan = model
            .arithmetic_plan_at(at(source, "1 + 2"))
            .expect("a pending addition finalized to u64 must carry a plan");

        assert_eq!(plan.op, CheckedOp::Add);
        assert_eq!(plan.ty, int_ty(IntWidth::W64, false));
    }

    #[test]
    fn an_unannotated_pending_addition_gets_a_plan_at_the_default_type() {
        // 注釈が無いので式全体が保留のまま `type_infix` を抜ける。持ち上げ経路が
        // 演算の位置を運ばないと、既定型 `i32` へ確定してもここに計画が残らない
        let source = "fn main() -> i32 { let x = 1 + 2; return x; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let plan = model
            .arithmetic_plan_at(at(source, "1 + 2"))
            .expect("a pending addition without annotation must still carry a plan");

        assert_eq!(plan.op, CheckedOp::Add);
        assert_eq!(plan.ty, int_ty(IntWidth::W32, true));
    }

    #[test]
    fn every_level_of_an_unannotated_nested_pending_expression_gets_its_own_plan() {
        // 内側の `1 + 2` も外側の `(1 + 2) + 3` も、注釈が無いまま持ち上げを繰り返す。
        // 入れ子の途中で 1 か所でも演算の位置を落とすと、確定時にそこだけ計画が付かない
        let source = "fn main() -> i32 { let x = 1 + 2 + 3; return x; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let i32_ty = int_ty(IntWidth::W32, true);

        let outer = model
            .arithmetic_plan_at(at(source, "1 + 2 + 3"))
            .expect("the outer addition must carry a plan");
        assert_eq!(outer.op, CheckedOp::Add);
        assert_eq!(outer.ty, i32_ty);

        let inner = model
            .arithmetic_plan_at(at(source, "1 + 2"))
            .expect("the inner addition must carry a plan");
        assert_eq!(inner.op, CheckedOp::Add);
        assert_eq!(inner.ty, i32_ty);
    }

    #[test]
    fn a_pending_merge_keeps_the_operations_of_both_branches() {
        // 左結合の連鎖では右側の保留群が常に空なので、合流で片側を落としても気づけない。
        let source = "fn main() -> i32 { let x = (1 + 2) + (3 + 4); return x; }
";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("a valid program");
        let i32_ty = int_ty(IntWidth::W32, true);

        for operation in ["1 + 2", "3 + 4"] {
            let plan = model
                .arithmetic_plan_at(at(source, operation))
                .unwrap_or_else(|| panic!("`{operation}` must carry a plan"));
            assert_eq!(plan.op, CheckedOp::Add);
            assert_eq!(plan.ty, i32_ty);
        }

        let sites = model.checked_operation_sites();
        assert_eq!(sites.len(), 3, "{sites:?}");
        for (_, plan) in sites {
            assert_eq!(plan.op, CheckedOp::Add);
            assert_eq!(plan.ty, i32_ty);
        }
    }

    #[test]
    fn an_overflowing_integer_constant_expression_is_still_accepted_at_compile_time() {
        // 桁あふれの検査は実行時に置く。ここで拒否すると、これまで受理していた
        // `i32::MAX + 1` が拒否へ変わる
        let source = "fn main() -> i32 { let x: i32 = 2147483647 + 1; return x; }\n";

        let diagnostics = analyze_source(source);

        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn a_constant_division_by_zero_still_reports_exactly_one_diagnostic() {
        let source = "fn main() -> i32 { let x: i32 = 1 / 0; return x; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].message.contains("division by zero"));
    }

    #[test]
    fn an_unannotated_constant_shift_count_is_checked_after_defaulting_to_i32() {
        for operator in ["<<", ">>"] {
            let source = format!("fn main() -> i32 {{ let z = 1 {operator} 40; return 0; }}\n");

            let diagnostics = analyze_source(&source);

            assert_eq!(diagnostics.len(), 1, "{operator}: {diagnostics:?}");
            assert_eq!(
                diagnostics[0].message,
                "shift count `40` is out of range for `i32`: expected 0 to 31",
                "{operator}"
            );
            assert_eq!(diagnostics[0].span, at(&source, "40"), "{operator}");
        }
    }

    #[test]
    fn a_pending_shift_takes_the_comparison_operands_type_before_count_validation() {
        for (operator, checked) in [("<<", CheckedOp::Shl), (">>", CheckedOp::Shr)] {
            let accepted =
                format!("fn compare(y: u64) -> bool {{ return (1 {operator} 40) < y; }}\n");
            let program = parse_ok(&accepted);
            let model = analyze_semantics(&program).expect("40 is a valid u64 shift count");
            let fragment = format!("1 {operator} 40");
            let site = at(&accepted, &fragment);
            let plan = model
                .arithmetic_plan_at(site)
                .expect("the inner shift must carry a plan");
            assert_eq!(plan.op, checked, "{operator}");
            assert_eq!(plan.ty, int_ty(IntWidth::W64, false), "{operator}");
            assert!(
                model
                    .checked_operation_sites()
                    .iter()
                    .any(|(recorded, plan)| *recorded == site && plan.op == checked),
                "{operator}: {:?}",
                model.checked_operation_sites()
            );

            let rejected =
                format!("fn compare(y: u8) -> bool {{ return (1 {operator} 8) < y; }}\n");
            let diagnostics = analyze_source(&rejected);
            assert_eq!(diagnostics.len(), 1, "{operator}: {diagnostics:?}");
            assert_eq!(
                diagnostics[0].message, "shift count `8` is out of range for `u8`: expected 0 to 7",
                "{operator}"
            );
            assert_eq!(diagnostics[0].span, at_last(&rejected, "8"), "{operator}");
        }
    }

    #[test]
    fn an_annotated_shift_uses_that_integer_type_for_the_count_and_plan() {
        let source = "fn main() -> i32 { let x: u64 = 1 << 40; return 0; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("40 is a valid u64 shift count");
        let plan = model
            .arithmetic_plan_at(at(source, "1 << 40"))
            .expect("an accepted shift must carry a plan");

        assert_eq!(plan.op, CheckedOp::Shl);
        assert_eq!(plan.ty, int_ty(IntWidth::W64, false));

        let returned = "fn shifted() -> i32 { return 1 << 3; }\n";
        let program = parse_ok(returned);
        let model = analyze_semantics(&program).expect("the return type supplies i32");
        let plan = model
            .arithmetic_plan_at(at(returned, "1 << 3"))
            .expect("a shift in return position must carry a plan");
        assert_eq!(plan.op, CheckedOp::Shl);
        assert_eq!(plan.ty, int_ty(IntWidth::W32, true));
    }

    #[test]
    fn known_shift_operands_preserve_type_and_literal_diagnostic_order() {
        let cases = [
            (
                "fn main() -> i32 { let x: u8 = 1u8 << 8; return 0; }\n",
                "shift count `8` is out of range for `u8`: expected 0 to 7",
            ),
            (
                "fn main() -> i32 { let x: i32 = 1i32 >> -1; return 0; }\n",
                "shift count `-1` is out of range for `i32`: expected 0 to 31",
            ),
            (
                "fn main() -> i32 { let x: u8 = 1u8 << -1; return 0; }\n",
                "unary `-` does not accept `u8`",
            ),
            (
                "fn main() -> i32 { let x: i8 = 1i8 << 8i32; return 0; }\n",
                "expected `i8`, found `i32`",
            ),
            (
                "fn main() -> i32 { let x: i8 = 1i8 >> 200; return 0; }\n",
                "`200` does not fit in `i8`",
            ),
        ];

        for (source, expected) in cases {
            let diagnostics = analyze_source(source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, expected, "{source}");
            if expected.contains("shift count") {
                let count = if expected.contains("-1") { "-1" } else { "8" };
                assert_eq!(diagnostics[0].span, at_last(source, count), "{source}");
            }
        }
    }

    #[test]
    fn a_shift_count_diagnostic_suppresses_context_and_group_fallback_diagnostics() {
        let boolean_context = "fn main() -> i32 { let b: bool = 1 << 40; return 0; }\n";
        let diagnostics = analyze_source(boolean_context);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "shift count `40` is out of range for `i32`: expected 0 to 31"
        );

        let annotated = "fn main() -> i32 { let z: i32 = (1 << 40) + 3000000000; return 0; }\n";
        let diagnostics = analyze_source(annotated);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "shift count `40` is out of range for `i32`: expected 0 to 31"
        );

        let unannotated = "fn main() -> i32 { let z = (1 << 40) + 3000000000; return 0; }\n";
        let diagnostics = analyze_source(unannotated);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("3000000000")
                && diagnostics[0].message.contains("does not fit in `i32`")
                && !diagnostics[0].message.contains("shift count"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn non_integer_shifts_report_without_entering_float_arithmetic() {
        for source in [
            "fn main() -> i32 { let x = 1.0 << 2.0; return 0; }\n",
            "fn main() -> i32 { let x = 1 << 2.0; return 0; }\n",
            "fn main() -> i32 { let x: i32 = 1.0 << 2.0; return 0; }\n",
            "fn main() -> i32 { let x: i32 = 1.0 >> 2.0; return 0; }\n",
        ] {
            let diagnostics = analyze_source(source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert!(
                diagnostics[0].message.contains("does not accept `f64`"),
                "{source}: {diagnostics:?}"
            );
            let operator = if source.contains("<<") { "<<" } else { ">>" };
            assert_eq!(diagnostics[0].span, at(source, operator), "{source}");
        }

        let booleans = "fn main() -> i32 { let x = true << false; return 0; }\n";
        let diagnostics = analyze_source(booleans);
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(booleans, "true"));
        assert_eq!(diagnostics[1].span, at(booleans, "false"));
        assert!(
            diagnostics
                .iter()
                .all(|diagnostic| diagnostic.message == "`<<` does not accept `bool`"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn runtime_counts_and_binary_right_operands_are_not_constant_folded() {
        let runtime = "fn shift(x: i8, n: i8) -> i8 { return x << n; }\n";
        let program = parse_ok(runtime);
        let model = analyze_semantics(&program).expect("a runtime count is accepted");
        let plan = model
            .arithmetic_plan_at(at(runtime, "x << n"))
            .expect("an accepted runtime shift must carry a plan");
        assert_eq!(plan.op, CheckedOp::Shl);
        assert_eq!(plan.ty, int_ty(IntWidth::W8, true));

        let binary = "fn main() -> i32 { let x = 1 << (1 << 2); return x; }\n";
        let program = parse_ok(binary);
        let model = analyze_semantics(&program).expect("a binary right operand is not folded");
        let sites = model.checked_operation_sites();
        assert_eq!(sites.len(), 2, "{sites:?}");
        assert!(sites.iter().all(|(_, plan)| {
            plan.op == CheckedOp::Shl && plan.ty == int_ty(IntWidth::W32, true)
        }));
    }

    #[test]
    fn pending_shifts_keep_nested_plans_from_both_branches() {
        let source = "fn main() -> i32 { let z = (1 << 3) + (2 >> 1); return z; }\n";
        let program = parse_ok(source);

        let model = analyze_semantics(&program).expect("all counts are in range");
        for (fragment, op) in [("1 << 3", CheckedOp::Shl), ("2 >> 1", CheckedOp::Shr)] {
            let plan = model
                .arithmetic_plan_at(at(source, fragment))
                .unwrap_or_else(|| panic!("`{fragment}` must carry a plan"));
            assert_eq!(plan.op, op, "{fragment}");
            assert_eq!(plan.ty, int_ty(IntWidth::W32, true), "{fragment}");
        }
        let left = at(source, "1 << 3");
        let right = at(source, "2 >> 1");
        let outer = model
            .arithmetic_plan_at(Span::new(left.start, right.end))
            .expect("the outer addition must carry a plan");
        assert_eq!(outer.op, CheckedOp::Add);
        assert_eq!(outer.ty, int_ty(IntWidth::W32, true));
        assert_eq!(model.checked_operation_sites().len(), 3);
    }

    // --- C が名前として置けない語を宣言名の位置で拒否する ---

    #[test]
    fn a_c_keyword_is_rejected_at_every_declaration_position() {
        let cases = [
            "fn switch() -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n",
            "struct switch { x: i32 }\nfn main() -> i32 { return 0; }\n",
            "fn f(switch: i32) -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n",
            "fn main() -> i32 { let switch: i32 = 1; return 0; }\n",
        ];

        for source in cases {
            let diagnostics = analyze_source(source);

            assert_eq!(diagnostics.len(), 1, "{source}{diagnostics:?}");
            assert!(
                diagnostics[0].message.contains("is a C keyword"),
                "{source}{diagnostics:?}"
            );
            assert_eq!(diagnostics[0].span, at(source, "switch"), "{source}");
        }
    }

    #[test]
    fn a_prelude_type_name_is_rejected_only_where_it_lands_at_file_scope() {
        // 生成 C が typedef する名前なので、ファイルスコープでだけ再宣言になる。
        let file_scope = "fn int8_t() -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n";

        let diagnostics = analyze_source(file_scope);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("is a type name the generated code defines"),
            "{diagnostics:?}"
        );

        let block_scope = "fn main() -> i32 { let int8_t: i32 = 1; return 0; }\n";

        assert!(analyze_source(block_scope).is_empty());
    }

    #[test]
    fn a_header_macro_is_rejected_in_a_block_too() {
        // マクロは前処理の段階で効くので、C のスコープ規則では避けられない。
        let source = "fn main() -> i32 { let NULL: i32 = 1; return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("is a macro from a C header the generated code includes"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_rejected_parameter_is_registered_as_an_invalid_binding() {
        // 仮引数の型を戻り値型と食い違わせて参照する。束縛が `Invalid` でなければ、
        // 1 つの誤りへ 2 件目として型の診断が付く。`switch: i32` では型が合うので
        // 登録が `Invalid` かどうかを区別できない。
        let source = concat!(
            "fn f(NULL: bool) -> i32 { return NULL; }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("is a macro from a C header"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_name_c_only_reserves_for_renaming_stays_accepted() {
        // `abs` は改名する名前であって拒否する名前ではない。既存 fixture が依存している。
        let source = concat!(
            "fn abs(v: i32) -> i32 { return v; }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        assert!(analyze_source(source).is_empty());
    }

    #[test]
    fn a_name_the_earlier_spec_already_rejected_keeps_its_own_reason() {
        let source = "fn Unit() -> i32 { return 0; }\nfn main() -> i32 { return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("reserved type name `Unit`"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn c_reserved_struct_fields_obey_the_member_name_space() {
        for source in [
            "struct S { switch: i32 }\nfn main() -> i32 { return 0; }\n",
            "struct S { NULL: i32 }\nfn main() -> i32 { return 0; }\n",
        ] {
            let diagnostics = analyze_source(source);

            assert_eq!(diagnostics.len(), 1, "{source}{diagnostics:?}");
            assert!(
                diagnostics[0].message.contains("as a field name"),
                "{source}{diagnostics:?}"
            );
        }

        // prelude の型名はファイルスコープの予約なので、メンバ名前空間には届かない。
        let allowed = "struct S { Unit: i32 }\nfn main() -> i32 { return 0; }\n";

        assert!(analyze_source(allowed).is_empty());
    }

    #[test]
    fn a_rejected_field_stays_in_the_schema_so_its_uses_are_not_reported_again() {
        // スキーマから外すと、参照側が「そんなフィールドは無い」として 2 件目を付ける。
        let source = concat!(
            "struct S { switch: i32 }\n",
            "fn f(p: S) -> i32 { return p.switch; }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("is a C keyword"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_duplicate_field_does_not_also_collect_the_c_name_reason() {
        let source = "struct S { switch: i32, switch: i32 }\nfn main() -> i32 { return 0; }\n";

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("is a C keyword"),
            "{diagnostics:?}"
        );
        assert!(
            diagnostics[1].message.contains("duplicate field"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn a_duplicate_declaration_does_not_also_collect_the_c_name_reason() {
        let source = concat!(
            "fn switch() -> i32 { return 0; }\n",
            "fn switch() -> i32 { return 0; }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let diagnostics = analyze_source(source);

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("is a C keyword"),
            "{diagnostics:?}"
        );
        assert!(
            diagnostics[1].message.contains("duplicate function"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn break_outside_of_loop_is_rejected() {
        let diagnostics = analyze_source("fn main() { break; }");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "`break` outside of a loop");
    }

    #[test]
    fn continue_outside_of_loop_is_rejected() {
        let diagnostics = analyze_source("fn main() { continue; }");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "`continue` outside of a loop");
    }

    #[test]
    fn break_and_continue_inside_defer_are_rejected() {
        let diagnostics = analyze_source("fn main() { while true { defer break; } }");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "`break` is not allowed inside `defer`"
        );

        let diagnostics = analyze_source("fn main() { while true { defer continue; } }");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "`continue` is not allowed inside `defer`"
        );
    }

    #[test]
    fn loop_nested_inside_defer_rejects_break_and_continue() {
        let diagnostics = analyze_source("fn main() { defer { while true { break; } } }");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "`break` is not allowed inside `defer`"
        );

        let diagnostics = analyze_source("fn main() { defer { while true { continue; } } }");
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "`continue` is not allowed inside `defer`"
        );
    }

    #[test]
    fn analysis_continues_after_break_outside_loop() {
        let diagnostics = analyze_source("fn main() { break; let x: i32 = true; }");
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(diagnostics[0].message, "`break` outside of a loop");
        assert_eq!(diagnostics[1].message, "expected `i32`, found `bool`");
    }

    #[test]
    fn valid_break_and_continue_pass_semantic_context_checks() {
        let diagnostics = analyze_source("fn main() { while true { break; continue; } }");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        let diagnostics = analyze_source(
            "fn main() { for (let mut i = 0; i < 10; i = i + 1) { break; continue; } }",
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        let diagnostics = analyze_source("fn main() { for i in 0..10 { break; continue; } }");
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn opaque_annotations_resolve_in_both_type_pipelines() {
        let program =
            parse_ok("extern \"C\" type Handle; fn accept(value: Handle) {} fn main() {}");
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let syntax = &program.functions[0].params[0].param_type;
        let ty = resolve_type(
            syntax,
            TypePosition::Parameter,
            ModuleId(0),
            &raw,
            &mut diagnostics,
        );
        assert!(!ty.contains_unknown(), "{diagnostics:?}");
        let generic = generic_types::collect(&program, &mut diagnostics);
        assert!(
            generic
                .bind(
                    syntax,
                    ModuleId(0),
                    &[],
                    TypePosition::Parameter,
                    false,
                    &mut diagnostics
                )
                .is_some(),
            "{diagnostics:?}"
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn opaque_tags_have_shared_identity_across_modules_and_distinct_identity_across_tags() {
        let mut program = parse_ok(
            "extern \"C\" type Shared; extern \"C\" type Shared; extern \"C\" type Other; fn take(value: Shared) {} fn other(value: Other) {} fn main() {}",
        );
        program.extern_types[1].module = ModuleId(1);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let shared = raw.opaque_type(ModuleId(0), "Shared").unwrap();
        assert_eq!(shared, raw.opaque_type(ModuleId(1), "Shared").unwrap());
        assert_ne!(shared, raw.opaque_type(ModuleId(0), "Other").unwrap());
        let generic = generic_types::collect(&program, &mut diagnostics);
        for (function, expected) in [
            (&program.functions[0], shared),
            (
                &program.functions[1],
                raw.opaque_type(ModuleId(0), "Other").unwrap(),
            ),
        ] {
            for position in [
                TypePosition::Parameter,
                TypePosition::LetAnnotation,
                TypePosition::ReturnType,
            ] {
                let syntax = &function.params[0].param_type;
                assert_eq!(
                    resolve_type(syntax, position, ModuleId(0), &raw, &mut diagnostics),
                    expected
                );
                assert_eq!(
                    generic.bind(syntax, ModuleId(0), &[], position, false, &mut diagnostics),
                    Some(generic_types::SymbolicType::Primitive(expected.clone()))
                );
            }
        }
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn opaque_declaration_errors_preserve_accepted_schemas() {
        for source in [
            "struct Handle {} extern \"C\" type Handle; fn main() {}",
            "enum Handle { A } extern \"C\" type Handle; fn main() {}",
        ] {
            let program = parse_ok(source);
            let mut diagnostics = Vec::new();
            let raw = collect_globals(&program, &mut diagnostics);
            let syntax = TypeSyntax::Named {
                name: "Handle".into(),
                module: None,
                arguments: vec![],
                span: Span::new(0, 1),
            };
            assert!(
                !resolve_type(
                    &syntax,
                    TypePosition::LetAnnotation,
                    ModuleId(0),
                    &raw,
                    &mut diagnostics
                )
                .contains_unknown()
            );
            let generic = generic_types::collect(&program, &mut Vec::new());
            assert!(
                generic
                    .bind(
                        &syntax,
                        ModuleId(0),
                        &[],
                        TypePosition::LetAnnotation,
                        false,
                        &mut Vec::new()
                    )
                    .is_some()
            );
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert!(diagnostics[0].message.contains("conflicts"));
        }
    }

    #[test]
    fn opaque_fixed_names_reject_duplicates_reserved_names_and_repr_c_tags() {
        for (source, expected) in [
            (
                "extern \"C\" type Handle; extern \"C\" type Handle; fn main() {}",
                "duplicate opaque type declaration `Handle`",
            ),
            (
                "extern \"C\" type _Handle; fn main() {}",
                "opaque type names must be unreserved ASCII C symbols, starting with a letter and at most 31 characters",
            ),
            (
                "extern \"C\" type abcdefghijklmnopqrstuvwxyzabcdef; fn main() {}",
                "opaque type names must be unreserved ASCII C symbols, starting with a letter and at most 31 characters",
            ),
            (
                "extern \"C\" type size_t; fn main() {}",
                "reserved type name `size_t` cannot be used as a opaque type name",
            ),
            (
                "extern \"C\" type Handle; #[repr(C)] struct Handle {} fn main() {}",
                "opaque type tag `Handle` conflicts with a `#[repr(C)]` struct of the same name",
            ),
            (
                "extern \"C\" type Handle; fn Handle() {} fn main() {}",
                "opaque type name `Handle` conflicts with a function of the same name",
            ),
        ] {
            let program = parse_ok(source);
            let mut diagnostics = Vec::new();
            collect_globals(&program, &mut diagnostics);
            let span = program.extern_types.last().unwrap().name.token.span;
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, expected);
            assert_eq!(diagnostics[0].span, span);
            let mut generic_diagnostics = Vec::new();
            generic_types::collect(&program, &mut generic_diagnostics);
            assert_eq!(
                generic_diagnostics.len(),
                1,
                "{source}: {generic_diagnostics:?}"
            );
            assert_eq!(generic_diagnostics[0].message, expected);
            assert_eq!(generic_diagnostics[0].span, span);
        }
    }

    #[test]
    fn opaque_qualified_annotations_use_import_resolution_without_generic_instantiation() {
        let mut program = parse_ok(
            "import support; extern \"C\" type Handle; fn take(value: support.Handle) {} fn main() {}",
        );
        program.extern_types[0].module = ModuleId(1);
        program.imports[0].target_module = ModuleId(1);
        let mut diagnostics = Vec::new();
        let raw = collect_globals(&program, &mut diagnostics);
        let syntax = &program.functions[0].params[0].param_type;
        let expected = raw.opaque_type(ModuleId(1), "Handle").unwrap();
        assert_eq!(
            resolve_type(
                syntax,
                TypePosition::Parameter,
                ModuleId(0),
                &raw,
                &mut diagnostics
            ),
            expected
        );
        let generic = generic_types::collect(&program, &mut diagnostics);
        assert_eq!(
            generic.bind(
                syntax,
                ModuleId(0),
                &[],
                TypePosition::Parameter,
                false,
                &mut diagnostics
            ),
            Some(generic_types::SymbolicType::Primitive(expected))
        );
        assert!(generic.declarations.is_empty());
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
    }

    #[test]
    fn opaque_type_mismatches_have_exact_names() {
        let source = "extern \"C\" type First; extern \"C\" type Second; fn take(value: Second) {} fn relay(value: First) { take(value); } fn main() {}";
        for prefix in ["", "struct Marker<T> {} "] {
            let source = format!("{prefix}{source}");
            let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
            let start = source.rfind("value);").unwrap();
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "expected `Second`, found `First`");
            assert_eq!(diagnostics[0].span, Span::new(start, start + "value".len()));
        }
    }

    #[test]
    fn opaque_external_borrowed_abi_preserves_passing_in_both_pipelines() {
        for prefix in ["", "struct Marker<T> {} "] {
            let source = format!(
                "{prefix}extern \"C\" type Handle; extern \"C\" fn read(value: &Handle); extern \"C\" fn write(value: &mut Handle); fn relay(value: &mut Handle) {{ read(&value); write(&mut value); }} fn main() {{}}"
            );
            analyze_for_compilation(&parse_ok(&source), None).unwrap();
        }
    }

    fn nullable_semantics(
        source: &str,
        function_instances: bool,
    ) -> (
        crate::modules::LoadedProgram,
        Result<SemanticModel, Vec<crate::diagnostic::Diagnostic>>,
    ) {
        let mut modules = crate::modules::InMemoryModuleSource::new();
        modules.add_file("main.cyt", source.to_owned());
        let (mut loaded, standard) =
            crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
        let (checked, formats) = standard
            .map(|std| crate::attach_helpers(&mut loaded, std))
            .unzip();
        let result = if function_instances {
            analyze_function_instances_with_sources(
                &loaded.program,
                checked,
                None,
                Some(&loaded.sources),
                formats.as_ref(),
                false,
            )
            .map(|analysis| analysis.semantic)
        } else {
            analyze_for_compilation_with_sources(
                &loaded.program,
                checked,
                Some(&loaded.sources),
                formats.as_ref(),
            )
        };
        (loaded, result)
    }

    #[test]
    fn opaque_nullable_return_accepts_bundled_standard_option_in_semantic_pipelines() {
        for generic in [false, true] {
            let (extra, body) = if generic {
                (
                    "fn relay<T>(value: T) -> T { return value; }",
                    "let value = relay::<std.Option<Handle>>(acquire());",
                )
            } else {
                ("", "let value = acquire();")
            };
            let source = format!(
                "import std; extern \"C\" type Handle; extern \"C\" type Second; extern \"C\" fn acquire() -> std.Option<Handle>; extern \"C\" fn other() -> std.Option<Second>; {extra} fn main() {{{body}}}"
            );
            let (loaded, result) = nullable_semantics(&source, generic);
            let model = result.unwrap();
            let mut checked = Vec::new();
            for (index, function) in loaded.program.extern_functions.iter().enumerate() {
                if !["acquire", "other"].contains(&function.name.value.as_str()) {
                    continue;
                }
                let abi = model
                    .nullable_opaque_return(FunctionId(loaded.program.functions.len() + index))
                    .unwrap();
                let expected = if function.name.value == "acquire" {
                    "Handle"
                } else {
                    "Second"
                };
                assert_eq!(model.opaque_name(abi.handle), expected);
                let schema = model.enum_schema(abi.option);
                assert_eq!(
                    schema.variant("Some").unwrap().payload[0].ty,
                    ResolvedType::OpaqueHandle(abi.handle)
                );
                assert!(schema.variant("None").unwrap().payload.is_empty());
                checked.push(abi);
            }
            assert_eq!(checked.len(), 2);
            assert_ne!(checked[0].option, checked[1].option);
            assert_ne!(checked[0].handle, checked[1].handle);
        }
    }

    #[test]
    fn opaque_nullable_return_rejects_each_unsupported_boundary() {
        for generic in [false, true] {
            for (declaration, site, kind) in [
                (
                    "extern \"C\" fn bad(value: std.Option<Handle>);",
                    "std.Option<Handle>",
                    "external",
                ),
                (
                    "#[export] fn bad(value: std.Option<Handle>) {}",
                    "std.Option<Handle>",
                    "exported",
                ),
                (
                    "#[export] fn bad() -> std.Option<Handle> { return std.Option::<Handle>::None(); }",
                    "std.Option<Handle>",
                    "exported",
                ),
                (
                    "extern \"C\" fn bad() -> std.Option<std.Option<Handle>>;",
                    "std.Option<std.Option<Handle>>",
                    "external",
                ),
                (
                    "enum Option<T> { Some(T), None } extern \"C\" fn bad() -> Option<Handle>;",
                    "Option<Handle>",
                    "external",
                ),
                (
                    "extern \"C\" fn bad() -> std.Option<i32>;",
                    "std.Option<i32>",
                    "external",
                ),
            ] {
                let extra = if generic {
                    "fn relay<T>(value:T)->T { return value; }"
                } else {
                    ""
                };
                let source = format!(
                    "import std; extern \"C\" type Handle; {declaration} {extra} fn main() {{}}"
                );
                let (loaded, result) = nullable_semantics(&source, generic);
                let diagnostics = result.unwrap_err();
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(
                    diagnostics[0].message,
                    format!(
                        "generic types cannot be used in {kind} function types at the external C boundary"
                    )
                );
                let (file, span) = loaded.sources.locate(diagnostics[0].span);
                assert_eq!(file.display_path, "main.cyt");
                let start = source.find(site).unwrap();
                assert_eq!(span, Span::new(start, start + site.len()), "{source}");
            }
        }
    }

    #[test]
    fn opaque_nullable_return_regular_compilation_uses_pointer_abi() {
        let source = "import std; extern \"C\" type Handle; extern \"C\" fn acquire() -> std.Option<Handle>; fn main() { let value = acquire(); }";
        let mut modules = crate::modules::InMemoryModuleSource::new();
        modules.add_file("main.cyt", source.to_owned());
        let compiled =
            crate::compile_program("main.cyt", &modules, crate::TargetProfile::Hosted).unwrap();
        assert!(compiled.contains("extern struct Handle * acquire(void);"));
    }

    #[test]
    fn opaque_external_borrowed_abi_keeps_scope_and_export_restrictions() {
        for prefix in ["", "struct Marker<T> {} "] {
            for (body, expected, site, length) in [
                (
                    "#[export] fn read(value: &Handle, owned: Handle) {}",
                    "move types cannot be used in exported function types at the external C boundary",
                    "Handle",
                    6,
                ),
                (
                    "extern \"C\" fn consume(value: Handle); extern \"C\" fn read(value: &Handle, n: i32); fn dispose(value: Handle) -> i32 { consume(value); return 0; } fn relay(value: Handle) { read(&value, dispose(value)); }",
                    "reference argument overlaps a move in another argument of the same call",
                    "&value",
                    6,
                ),
            ] {
                let source = format!("{prefix}extern \"C\" type Handle; {body} fn main() {{}}");
                let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
                let start = source.rfind(site).unwrap();
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(diagnostics[0].message, expected, "{source}");
                assert_eq!(
                    diagnostics[0].span,
                    Span::new(start, start + length),
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn opaque_external_owned_abi_preserves_identity_in_both_pipelines() {
        for prefix in ["", "struct Marker<T> {} "] {
            let source = format!(
                "{prefix}extern \"C\" type Handle; extern \"C\" fn acquire() -> Handle; extern \"C\" fn consume(value: Handle); fn main() {{ consume(acquire()); }}"
            );
            analyze_for_compilation(&parse_ok(&source), None).unwrap();
        }
    }

    #[test]
    fn opaque_external_owned_abi_rejects_double_consume_and_exports() {
        for (body, expected, site) in [
            (
                "extern \"C\" fn consume(value: Handle); fn relay(value: Handle) { consume(value); consume(value); }",
                "use of moved value",
                "value);",
            ),
            (
                "#[export] fn take(value: Handle) {}",
                "move types cannot be used in exported function types at the external C boundary",
                "Handle)",
            ),
            (
                "extern \"C\" fn make() -> Handle; #[export] fn relay() -> Handle { return make(); }",
                "move types cannot be used in exported function types at the external C boundary",
                "Handle {",
            ),
        ] {
            for prefix in ["", "struct Marker<T> {} "] {
                let source = format!("{prefix}extern \"C\" type Handle; {body} fn main() {{}}");
                let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
                let start = source.rfind(site).unwrap();
                let length = if site == "value);" { 5 } else { 6 };
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(diagnostics[0].message, expected, "{source}");
                assert_eq!(
                    diagnostics[0].span,
                    Span::new(start, start + length),
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn opaque_external_owned_names_compare_nominal_arguments_and_returns() {
        for prefix in ["", "struct Marker<T> {} "] {
            for declarations in [
                "extern \"C\" fn consume(value: First); extern \"C\" fn consume(value: Second);",
                "extern \"C\" fn acquire() -> First; extern \"C\" fn acquire() -> Second;",
            ] {
                let source = format!(
                    "{prefix}extern \"C\" type First; extern \"C\" type Second; {declarations} fn main() {{}}"
                );
                let mut program = parse_ok(&source);
                program.extern_types[1].module = ModuleId(1);
                program.extern_functions[1].module = ModuleId(1);
                let name = &program.extern_functions[1].name;
                let expected = format!(
                    "extern \"C\" function `{}` has a conflicting signature with an earlier declaration",
                    name.value
                );
                let span = name.token.span;
                let diagnostics = analyze_for_compilation(&program, None).unwrap_err();
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(diagnostics[0].message, expected);
                assert_eq!(diagnostics[0].span, span);
            }
        }
    }

    #[test]
    fn opaque_ownership_rejects_reuse_in_both_pipelines() {
        for prefix in ["", "struct Marker<T> {} "] {
            let source = format!(
                "{prefix}extern \"C\" type Handle; fn take(value: Handle) {{}} fn relay(value: Handle) {{ take(value); take(value); }} fn main() {{}}"
            );
            let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
            let start = source.rfind("value);").unwrap();
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].message, "use of moved value");
            assert_eq!(diagnostics[0].span, Span::new(start, start + 5));
        }
    }

    #[test]
    fn opaque_ownership_accepts_existing_lifetimes_in_both_pipelines() {
        for body in [
            "fn relay(value: Handle) -> Handle { let next = value; return next; }",
            "fn relay(value: Handle) { let abandoned = value; }",
            "fn relay(first: Handle, second: Handle) { let mut value = first; value = second; }",
            "fn relay(first: Handle, second: Handle) { let mut value = first; take(value); value = second; read(&value); write(&mut value); take(value); }",
            "fn relay(value: Handle) { defer take(value); read(&value); }",
            "fn relay(value: Handle) { defer take(value); defer read(&value); }",
            "enum Packet { Item(Handle), Empty } fn relay(value: Handle) { let packet = Packet::Item(value); match (packet) { Packet::Item(handle) => { take(handle); }, Packet::Empty() => {} } }",
        ] {
            for prefix in ["", "struct Marker<T> {} "] {
                let source = format!(
                    "{prefix}extern \"C\" type Handle; fn take(value: Handle) {{}} fn read(value: &Handle) {{}} fn write(value: &mut Handle) {{}} {body} fn main() {{}}"
                );
                analyze_for_compilation(&parse_ok(&source), None).unwrap();
            }
        }
    }

    #[test]
    fn opaque_ownership_and_expression_diagnostics_reach_existing_checks() {
        for (body, expected, site) in [
            (
                "fn relay(first: Handle) { let mut value = first; refs(&mut value, &value); } fn refs(unique: &mut Handle, shared: &Handle) {}",
                "overlapping reference arguments are not allowed when either is mutable",
                "&value",
            ),
            (
                "fn relay(value: Handle) { take(value); defer read(&value); }",
                "use of moved value",
                "value",
            ),
            (
                "enum Packet { Item(Handle), Empty } fn eat(value: Packet) {} fn relay(value: Packet) { eat(value); eat(value); }",
                "use of moved value",
                "value",
            ),
            (
                "enum Packet { Item(Handle), Empty } fn relay(value: Packet) { match (value) { Packet::Item(handle) => { take(handle); take(handle); }, Packet::Empty() => {} } }",
                "use of moved value",
                "handle",
            ),
            (
                "fn relay(value: &mut Handle) { read(&value); take(value); }",
                "cannot move a value through a reference parameter",
                "value",
            ),
            (
                "fn relay(value: (Handle, i32)) {}",
                "tuple element types cannot contain move types",
                "(Handle, i32)",
            ),
            (
                "fn relay(value: Handle) { let next = value; take(value); }",
                "use of moved value",
                "value",
            ),
            (
                "fn relay(value: Handle) { defer read(&value); take(value); }",
                "cannot move a value protected by defer",
                "value",
            ),
            (
                "fn relay(value: Handle) { both(&value, value); } fn both(shared: &Handle, owned: Handle) {}",
                "reference argument overlaps a move in another argument of the same call",
                "&value",
            ),
            (
                "fn relay(value: &Handle) { take(value); }",
                "cannot move a value through a reference parameter",
                "value",
            ),
            (
                "fn relay(value: Handle) { let saved = &value; }",
                "references are only allowed as call arguments",
                "&",
            ),
            (
                "fn relay(value: &Handle) -> &Handle { return value; }",
                "reference types are only allowed as function parameter types",
                "&",
            ),
            (
                "fn relay(value: Handle) { let pair = (value, 1); }",
                "tuple element types cannot contain move types",
                "(value, 1)",
            ),
            (
                "fn relay(value: &[Handle]) {}",
                "array element types cannot contain move types",
                "[Handle]",
            ),
            (
                "fn relay(value: Handle) { value.field; }",
                "member access does not accept `Handle`",
                "value",
            ),
            (
                "fn relay(value: Handle) { value as i32; }",
                "a conversion from `Handle` to `i32` is unsupported",
                "value as i32",
            ),
            (
                "fn relay() { 1 as Handle; }",
                "a conversion from `i32` to `Handle` is unsupported",
                "1 as Handle",
            ),
            (
                "fn relay(value: Handle) { value + 1; }",
                "`+` does not accept `Handle`",
                "value",
            ),
        ] {
            for prefix in ["", "struct Marker<T> {} "] {
                let source = format!(
                    "{prefix}extern \"C\" type Handle; fn take(value: Handle) {{}} fn read(value: &Handle) {{}} {body} fn main() {{}}"
                );
                let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
                let body_start = source.find(body).unwrap();
                let start = body_start + body.rfind(site).unwrap();
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(diagnostics[0].message, expected, "{source}");
                assert_eq!(
                    diagnostics[0].span,
                    Span::new(start, start + site.len()),
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn opaque_ownership_comparison_reports_each_operand_in_order() {
        for operator in ["==", "!=", "<", "<=", ">", ">="] {
            for prefix in ["", "struct Marker<T> {} "] {
                let source = format!(
                    "{prefix}extern \"C\" type Handle; fn relay(left: Handle, right: Handle) {{ left {operator} right; }} fn main() {{}}"
                );
                let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
                assert_eq!(diagnostics.len(), 2, "{source}: {diagnostics:?}");
                for (diagnostic, operand) in diagnostics.iter().zip(["left", "right"]) {
                    let start = source.rfind(operand).unwrap();
                    assert_eq!(
                        diagnostic.message,
                        format!("`{operator}` does not accept `Handle`")
                    );
                    assert_eq!(diagnostic.span, Span::new(start, start + operand.len()));
                }
            }
        }
    }

    #[test]
    fn opaque_ownership_cannot_construct_or_dereference_handles() {
        for prefix in ["", "struct Marker<T> {} "] {
            let source = format!(
                "{prefix}extern \"C\" type Handle; fn relay() {{ let value = Handle {{}}; }} fn main() {{}}"
            );
            let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(
                diagnostics[0].message,
                if prefix.is_empty() {
                    "undefined struct `Handle`"
                } else {
                    "`Handle` is not a struct"
                }
            );
            let start = source.rfind("Handle").unwrap();
            assert_eq!(diagnostics[0].span, Span::new(start, start + 6));

            let source = format!(
                "{prefix}extern \"C\" type Handle; fn relay(value: &Handle) {{ *value; }} fn main() {{}}"
            );
            let mut parser = Parser::new(Lexer::new(source.clone()));
            parser.parse_program();
            let start = source.find('*').unwrap();
            assert_eq!(parser.diagnostics.len(), 1);
            assert_eq!(
                parser.diagnostics[0].message,
                "expected an expression, found `*`"
            );
            assert_eq!(parser.diagnostics[0].span, Span::new(start, start + 1));
        }
    }

    #[test]
    fn opaque_ownership_checks_generic_function_instances_and_copy_bounds() {
        for (body, expected, site) in [
            (
                "fn copied<T: Copy>(value: T) {} fn relay(value: Handle) { copied::<Handle>(value); }",
                "`Handle` does not satisfy built-in bound `Copy`",
                "copied::<Handle>(value)",
            ),
            (
                "enum Packet { Item(Handle), Empty } fn copied<T: Copy>(value: T) {} fn relay(value: Packet) { copied::<Packet>(value); }",
                "`Packet` does not satisfy built-in bound `Copy`",
                "copied::<Packet>(value)",
            ),
            (
                "fn consume<T>(value: T) {} fn relay(value: Handle) { consume::<Handle>(value); consume::<Handle>(value); }",
                "use of moved value",
                "value",
            ),
            (
                "fn consume<T>(value: T) {} enum Packet { Item(Handle), Empty } fn relay(value: Packet) { consume::<Packet>(value); consume::<Packet>(value); }",
                "use of moved value",
                "value",
            ),
        ] {
            let source = format!(r#"extern "C" type Handle; {body} fn main() {{}}"#);
            let diagnostics = analyze_function_instances(&parse_ok(&source), None, None)
                .err()
                .expect("invalid opaque use is rejected");
            let start = source.rfind(site).unwrap();
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(diagnostics[0].message, expected, "{source}");
            assert_eq!(
                diagnostics[0].span,
                Span::new(start, start + site.len()),
                "{source}"
            );
        }
        for body in [
            "fn identity<T>(value: T) -> T { return value; } fn relay(value: Handle) -> Handle { return identity::<Handle>(value); }",
            "fn consume<T>(value: T) {} fn read<T>(value: &T) {} fn relay(first: Handle, second: Handle) { let mut value = first; consume::<Handle>(value); value = second; defer consume::<Handle>(value); read::<Handle>(&value); }",
            "fn identity<T>(value: T) -> T { return value; } enum Packet { Item(Handle), Empty } fn relay(value: Packet) -> Packet { return identity::<Packet>(value); }",
        ] {
            let source = format!(r#"extern "C" type Handle; {body} fn main() {{}}"#);
            analyze_function_instances(&parse_ok(&source), None, None).unwrap();
        }
    }
    #[test]
    fn opaque_storage_rejects_fields_in_both_pipelines() {
        for prefix in ["", "struct Marker<T> {} "] {
            for (definitions, site) in [
                ("struct Holder { slot: Handle }", "Handle }"),
                (
                    "enum Packet { Item(Handle) } struct Holder { slot: Packet }",
                    "Packet }",
                ),
                (
                    "enum Inner { Item(Handle) } enum Outer { Item(Inner) } struct Holder { slot: Outer }",
                    "Outer }",
                ),
                (
                    "struct Inner { slot: Handle } struct Outer { slot: Inner }",
                    "Handle }",
                ),
            ] {
                let source =
                    format!("{prefix}extern \"C\" type Handle; {definitions} fn main() {{}}");
                let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(
                    diagnostics[0].message,
                    "struct fields cannot contain opaque handle values"
                );
                let start = source.rfind(site).unwrap();
                assert_eq!(
                    diagnostics[0].span,
                    Span::new(start, start + site.len() - 2),
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn opaque_storage_rejects_concrete_generic_fields_at_first_use() {
        for (definitions, usage) in [
            ("struct Box<T> { value: T }", "Box<Handle>"),
            ("struct Box<T> { first: T, second: T }", "Box<Handle>"),
            (
                "struct Box<T> { value: T } struct Outer<T> { slot: Box<T> }",
                "Outer<Handle>",
            ),
            (
                "enum Packet<T> { Item(T) } struct Box<T> { value: Packet<T> }",
                "Box<Handle>",
            ),
            (
                "enum Packet<T> { Item(T) } struct Box<T> { value: T }",
                "Box<Packet<Handle>>",
            ),
        ] {
            let source = format!(
                "extern \"C\" type Handle; {definitions} fn relay(value: {usage}) {{}} fn main() {{}}"
            );
            let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            assert_eq!(
                diagnostics[0].message,
                "struct fields cannot contain opaque handle values"
            );
            let start = source.find(usage).unwrap();
            assert_eq!(
                diagnostics[0].span,
                Span::new(start, start + usage.len()),
                "{source}"
            );
        }
    }

    #[test]
    fn opaque_storage_rejects_fields_created_by_generic_function_instances() {
        let source = "extern \"C\" type Handle; struct Box<T> { value: T } fn wrap<T>(value: T) { let wrapped = Box::<T> { value: value }; } fn relay(value: Handle) { wrap::<Handle>(value); } fn main() {}";
        let diagnostics = analyze_function_instances(&parse_ok(source), None, None)
            .err()
            .unwrap();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(
            diagnostics[0].message,
            "struct fields cannot contain opaque handle values (in wrap::<Handle>)"
        );
        let site = "Box::<T> { value: value }";
        let start = source.find(site).unwrap();
        assert_eq!(diagnostics[0].span, Span::new(start, start + site.len()));
    }

    #[test]
    fn opaque_storage_arrays_reuse_move_diagnostics_in_both_pipelines() {
        for prefix in ["", "struct Marker<T> {} "] {
            for (definitions, site) in [
                ("fn relay(value: [Handle; 1]) {}", "[Handle; 1]"),
                (
                    "enum Packet { Item(Handle) } fn relay(value: [Packet; 1]) {}",
                    "[Packet; 1]",
                ),
                (
                    "enum Packet { Item(Handle) } struct Holder { slot: [Packet; 1] }",
                    "[Packet; 1]",
                ),
                (
                    "enum Packet { Item(Handle) } fn relay(value: [[Packet; 1]; 2]) {}",
                    "[Packet; 1]",
                ),
            ] {
                let source =
                    format!("{prefix}extern \"C\" type Handle; {definitions} fn main() {{}}");
                let diagnostics = analyze_for_compilation(&parse_ok(&source), None).unwrap_err();
                assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
                assert_eq!(
                    diagnostics[0].message,
                    "array element types cannot contain move types"
                );
                let start = source.find(site).unwrap();
                assert_eq!(
                    diagnostics[0].span,
                    Span::new(start, start + site.len()),
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn opaque_storage_preserves_nonopaque_fields_and_phantom_arguments() {
        for prefix in ["", "struct Marker<T> {} "] {
            let source = format!(
                "{prefix}extern \"C\" type Handle; #[move] struct Owned {{}} struct Inner {{ slot: Owned }} enum Packet {{ Item(Inner) }} struct Holder {{ slot: Packet }} fn main() {{}}"
            );
            analyze_for_compilation(&parse_ok(&source), None).unwrap();
        }
        let source = "extern \"C\" type Handle; struct Phantom<T> {} struct Holder { slot: Phantom<Handle> } fn relay(value: [Phantom<Handle>; 1]) {} fn main() {}";
        analyze_for_compilation(&parse_ok(source), None).unwrap();
    }

    #[test]
    fn opaque_storage_checks_bundled_option_fields_and_arrays() {
        for (body, expected, site) in [
            (
                "struct Holder { slot: std.Option<Handle> }",
                "struct fields cannot contain opaque handle values",
                "std.Option<Handle>",
            ),
            (
                "struct Box<T> { slot: T } fn relay(value: Box<std.Option<Handle>>) {}",
                "struct fields cannot contain opaque handle values",
                "Box<std.Option<Handle>>",
            ),
            (
                "fn relay(value: [std.Option<Handle>; 1]) {}",
                "array element types cannot contain move types",
                "[std.Option<Handle>; 1]",
            ),
            (
                "struct Holder { slot: [std.Option<Handle>; 1] }",
                "array element types cannot contain move types",
                "[std.Option<Handle>; 1]",
            ),
            (
                "fn relay(value: std.Option<Handle>) -> std.Option<Handle> { let next = value; return next; }",
                "",
                "Handle",
            ),
        ] {
            let source = format!("import std; extern \"C\" type Handle; {body} fn main() {{}}");
            let mut modules = crate::modules::InMemoryModuleSource::new();
            modules.add_file("main.cyt", source.clone());
            let result = crate::compile_program("main.cyt", &modules, crate::TargetProfile::Hosted);
            if expected.is_empty() {
                result.unwrap();
                continue;
            }
            let failure = result.unwrap_err();
            assert_eq!(
                failure.diagnostics.len(),
                1,
                "{source}: {:?}",
                failure.diagnostics
            );
            let diagnostic = &failure.diagnostics[0];
            assert_eq!(diagnostic.message, expected, "{source}");
            let (file, span) = failure.sources.locate(diagnostic.span);
            let start = source.find(site).unwrap();
            assert_eq!(file.display_path, "main.cyt");
            assert_eq!(span, Span::new(start, start + site.len()), "{source}");
        }
    }

    #[test]
    fn opaque_ownership_propagates_through_bundled_option() {
        for (body, expected, site) in [
            (
                "fn relay(value: std.Option<Handle>) { let next = value; take_option(value); }",
                "use of moved value",
                "value",
            ),
            (
                "fn relay(value: std.Option<Handle>) { match (value) { std.Option::Some(handle) => { take(handle); take(handle); }, std.Option::None() => {} } }",
                "use of moved value",
                "handle",
            ),
            (
                "fn copied<T: Copy>(value: T) {} fn relay(value: std.Option<Handle>) { copied::<std.Option<Handle>>(value); }",
                "`std.Option<Handle>` does not satisfy built-in bound `Copy`",
                "copied::<std.Option<Handle>>(value)",
            ),
            (
                "fn relay(value: Handle) -> std.Option<Handle> { return std.Option::<Handle>::Some(value); }",
                "",
                "Handle",
            ),
        ] {
            let source = format!(
                r#"import std; extern "C" type Handle; fn take(value: Handle) {{}} fn take_option(value: std.Option<Handle>) {{}} {body} fn main() {{}}"#
            );
            let mut modules = crate::modules::InMemoryModuleSource::new();
            modules.add_file("main.cyt", source.clone());
            let result = crate::compile_program("main.cyt", &modules, crate::TargetProfile::Hosted);
            if expected.is_empty() {
                result.unwrap();
                continue;
            }
            let failure = result.unwrap_err();
            assert_eq!(
                failure.diagnostics.len(),
                1,
                "{source}: {:?}",
                failure.diagnostics
            );
            let diagnostic = &failure.diagnostics[0];
            assert_eq!(diagnostic.message, expected, "{source}");
            let (file, span) = failure.sources.locate(diagnostic.span);
            let start = source.rfind(site).unwrap();
            assert_eq!(file.display_path, "main.cyt");
            assert_eq!(span, Span::new(start, start + site.len()), "{source}");
        }
    }
}
