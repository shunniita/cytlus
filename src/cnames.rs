use crate::types::StringComparison;
mod allocator;
mod array_repeat;
mod closures;
mod io;
mod owned_array;
pub(crate) use allocator::{
    AllocBlockNames, AllocControlNames, AllocLocalNames, AllocNames, BufferNames,
};
pub(crate) use io::io_header_conflict;
pub(crate) use owned_array::{ArrayElementNames, ArrayMemberNames};

use crate::ast::{BlockStatement, DeferBody, Expression, FunctionDef, ModuleId, Statement};
use crate::cmacros::limits_macro_kind;
use crate::creserved::{
    NamePosition, PORTABLE_EXTERNAL_IDENTIFIER_CHARS, TYPEDEFS, classify_rejected,
    encode_generated_identifier, is_remapped, is_stddef_remapped,
};
use crate::diagnostic::Span;
use crate::entry_point::EntryPointPlan;
use crate::semantic::SemanticModel;
use crate::types::{
    ArithmeticPlan, BitwiseOp, BitwisePlan, BoundsSite, CastPlan, CheckedOp, EnumId,
    EvaluationTempKind, EvaluationTempRequest, ExternArgumentCheck, FloatOp, FloatPlan, FloatWidth,
    FunctionId, ResolvedType, SaturatingOp, SaturatingPlan, StructId, TempKey, TempRole,
    TypeDefinition, VariantId, WrappingOp, WrappingPlan,
};
use crate::validated::{FunctionDeclaration, ValidatedProgram};
use std::collections::{BTreeSet, HashMap, HashSet};

const PORTABLE_INTERNAL_IDENTIFIER_CHARS: usize = 63;

#[cfg(test)]
mod entry_tests;

struct SourceDeclaration<'a> {
    spelling: &'a str,
    position: NamePosition,
}

/// 生成 C で既に使われている識別子と、コンパイラが割り当てた識別子を一元管理します。
pub struct NameRegistry {
    taken: HashSet<String>,
    identifier_chars: usize,
}

impl NameRegistry {
    /// prelude と検証済みプログラムの宣言名から占有集合を作ります。
    fn seed<'a>(source_names: impl IntoIterator<Item = &'a str>, identifier_chars: usize) -> Self {
        let mut taken = HashSet::new();
        for typedef in TYPEDEFS {
            taken.insert(typedef.source.to_string());
            taken.insert(typedef.alias.to_string());
        }
        for source_name in source_names {
            taken.insert(source_name.to_string());
            if source_name.chars().count() > identifier_chars {
                taken.insert(source_name.chars().take(identifier_chars).collect());
            }
        }
        Self {
            taken,
            identifier_chars,
        }
    }

    /// 指定位置で安全かつ未使用の名前を、C の可搬な有効文字数内で確保します。
    pub fn allocate(&mut self, base: &str, position: NamePosition) -> String {
        self.allocate_with_attempt(base, position, &mut None)
    }

    fn allocate_with_attempt(
        &mut self,
        base: &str,
        position: NamePosition,
        attempt: &mut Option<usize>,
    ) -> String {
        assert!(
            base.starts_with("cytlus_"),
            "generated C names must start with `cytlus_`"
        );
        let base = encode_generated_identifier(base);

        loop {
            let candidate = bounded_candidate(&base, *attempt, self.identifier_chars);
            if !self.taken.contains(&candidate)
                && classify_rejected(&candidate, position).is_none()
                && !is_remapped(&candidate, position)
            {
                self.taken.insert(candidate.clone());
                return candidate;
            }
            *attempt = Some(attempt.map_or(0usize, |value| {
                value.checked_add(1).expect("name space exhausted")
            }));
        }
    }
}

fn bounded_candidate(base: &str, attempt: Option<usize>, identifier_chars: usize) -> String {
    if attempt.is_none() && base.chars().count() <= identifier_chars {
        return base.to_string();
    }

    let suffix = format!("_{}", attempt.unwrap_or(0));
    let base_chars = identifier_chars
        .checked_sub(suffix.len())
        .expect("numeric suffix must fit in a portable C identifier");
    let mut candidate: String = base.chars().take(base_chars).collect();
    candidate.push_str(&suffix);
    candidate
}

/// ビット演算1件のヘルパ・オペランドに割り当てた生成 C の識別子です。
///
/// 前置Notは右オペランドを持たないため `right` が `None` になります。生成器は割当て済みの
/// この名前群だけを使い、識別子を自分で組み立てません。
pub(crate) struct BitwiseHelperNames {
    pub function: String,
    pub value: String,
    pub right: Option<String>,
    pub bits: String,
}

/// 折り返し演算1件のヘルパ・オペランドに割り当てた生成 C の識別子です。
///
/// `wrapping_neg` は右オペランドを持たないため `right` が `None` になります。生成器は割当て済みの
/// この名前群だけを使い、識別子を自分で組み立てません。
pub(crate) struct WrappingHelperNames {
    pub function: String,
    pub value: String,
    pub right: Option<String>,
    pub bits: String,
}

pub(crate) struct SaturatingHelperNames {
    pub function: String,
    pub left: String,
    pub right: String,
}

#[derive(Clone)]
pub(crate) struct SubstringNames {
    pub helper: String,
    pub input: String,
    pub start: String,
    pub end: String,
    pub view: String,
    pub status: String,
}

/// 到達した所有文字列ビューの変換と引数に割り当てる名前です。
pub(crate) struct OwnedStringViewNames {
    pub helper: String,
    pub value: String,
}

/// 所有文字列と文字走査が到達した場合だけ割り当てる復号検査用の名前です。
pub(crate) struct OwnedStringNames {
    pub minimum: String,
    pub byte: String,
}

/// 文字列のsupport sectionに割り当てた生成 C の識別子です。
///
/// helper名は使う演算がある場合だけ持ちます。引数名はhelperごとに別スコープなので共有します。
pub(crate) struct StringNames {
    pub checked_next_char: Option<OwnedStringNames>,
    pub owned_view: Option<OwnedStringViewNames>,
    pub substring: Option<SubstringNames>,
    pub ty: String,
    pub bytes: String,
    pub len: String,
    pub eq: Option<String>,
    pub compare: Option<String>,
    pub next_char: Option<String>,
    pub scalar: Option<String>,
    pub remaining: Option<String>,
    pub at_signed: Option<String>,
    pub at_unsigned: Option<String>,
    pub bytes_view: Option<String>,
    pub c_string: Option<String>,
    pub left: String,
    pub right: String,
    pub value: String,
    pub index: String,
}

/// enumのC型名と内部member名です。enumを含まないプログラムでは割り当てません。
pub(crate) struct EnumNames {
    pub types: Vec<String>,
    pub tag: String,
    pub payload: String,
    pub empty: String,
    pub variants: Vec<String>,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CTempType {
    /// 値を退避する一時変数です。
    Value(ResolvedType),
    /// 場所を指す一時変数です。宣言は `T *name` になります。
    PlacePointer(ResolvedType),
    ReadOnlyPlacePointer(ResolvedType),
}

pub(crate) struct ExternThunkNames {
    pub(crate) function: String,
    pub(crate) shadowing_parameter: Option<String>,
}

pub(crate) struct LengthCheckName {
    pub(crate) slice: ResolvedType,
    pub(crate) length: ResolvedType,
    pub(crate) function: String,
}

pub(crate) struct CallbackEntryNames {
    pub(crate) function: String,
    pub(crate) parameters: Vec<String>,
}

pub(crate) struct ExportEntryNames {
    /// C から見える公開名。`function_c_name` は本体の名前を返します。
    pub(crate) function: String,
    /// 本体の仮引数ごとに、入口で使う一時変数。
    pub(crate) parameters: Vec<EntryParameterNames>,
}

pub(crate) enum EntryParameterNames {
    Direct,
    Slice { length: String, empty: String },
    Handle(String),
}

/// ソースの字面と出力位置を、生成 C で使う名前へ写します。
pub struct CNames {
    pub(crate) io: io::IoNames,
    pub(crate) alloc: allocator::AllocNames,
    pub(crate) owned_array: owned_array::ArrayNames,
    pub(crate) closures: closures::ClosureNames,
    renamed: Vec<(String, NamePosition, String)>,
    functions: Vec<(FunctionId, String)>,
    callback_entries: Vec<(FunctionId, CallbackEntryNames)>,
    export_entries: HashMap<FunctionId, ExportEntryNames>,
    extern_thunks: HashMap<FunctionId, ExternThunkNames>,
    extern_length_checks: Vec<LengthCheckName>,
    structs: Vec<(StructId, String)>,
    cast_helpers: Vec<(CastPlan, String)>,
    cast_value: String,
    nullable_opaque_helpers: Vec<(EnumId, String)>,
    arithmetic_helpers: Vec<(ArithmeticPlan, String)>,
    float_helpers: Vec<(FloatPlan, String)>,
    expression_spills: [String; ExpressionSpill::ALL.len()],
    bitwise_helpers: Vec<(BitwisePlan, BitwiseHelperNames)>,
    wrapping_helpers: Vec<(WrappingPlan, WrappingHelperNames)>,
    saturating_helpers: Vec<(SaturatingPlan, SaturatingHelperNames)>,
    trap: String,
    temp_sites: Vec<((FunctionId, TempKey), String)>,
    temps_of_function: Vec<(FunctionId, Vec<(String, CTempType)>)>,
    evaluation_temps_of_function: Vec<(FunctionId, Vec<(String, CTempType)>)>,
    return_names: Vec<(FunctionId, String)>,
    #[cfg(test)]
    function_name_spans: Vec<(Span, FunctionId)>,
    array_types: Vec<(ResolvedType, String)>,
    tuple_types: Vec<(ResolvedType, String)>,
    slice_types: Vec<(ResolvedType, String)>,
    slice_members: Option<(String, String)>,
    tuple_members: Vec<String>,
    array_items: String,
    strings: Option<StringNames>,
    index_signed: Option<String>,
    index_unsigned: Option<String>,
    empty_struct_member: Option<String>,
    enums: Option<EnumNames>,
    entry_result: Option<String>,
    checked_shl_bits: Option<String>,
    size_fits_uintmax: Option<String>,
    repeat: Option<array_repeat::RepeatNames>,
    parameter_names: Vec<(Span, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExpressionSpill {
    F32,
    F64,
    Bool,
    I64,
    U64,
}

impl ExpressionSpill {
    pub(crate) const ALL: [Self; 5] = [Self::F32, Self::F64, Self::Bool, Self::I64, Self::U64];

    fn base_name(self) -> &'static str {
        match self {
            Self::F32 => "cytlus_float_spills_f32",
            Self::F64 => "cytlus_float_spills_f64",
            Self::Bool => "cytlus_short_circuit_guards",
            Self::I64 => "cytlus_prefix_spills_i64",
            Self::U64 => "cytlus_call_spills_u64",
        }
    }

    pub(crate) fn c_type(self) -> &'static str {
        match self {
            Self::F32 => "float",
            Self::F64 => "double",
            Self::Bool => "bool",
            Self::I64 => "i64",
            Self::U64 => "u64",
        }
    }
}

/// 浮動小数点演算の helper 名を、最初に使われた順に1つずつ割り当てます。
fn allocate_float_helpers(
    validated: &ValidatedProgram<'_>,
    registry: &mut NameRegistry,
) -> Vec<(FloatPlan, String)> {
    let mut float_helpers: Vec<(FloatPlan, String)> = Vec::new();
    for (_, plan) in validated
        .emission_body_models()
        .flat_map(SemanticModel::float_operation_sites)
    {
        if float_helpers.iter().any(|(candidate, _)| candidate == plan) {
            continue;
        }
        let op = match plan.op {
            FloatOp::Add => "add",
            FloatOp::Sub => "sub",
            FloatOp::Mul => "mul",
            FloatOp::Div => "div",
        };
        let width = match plan.width {
            FloatWidth::F32 => "f32",
            FloatWidth::F64 => "f64",
        };
        let name = registry.allocate(
            &format!("cytlus_float_{op}_{width}"),
            NamePosition::FileScope,
        );
        float_helpers.push((plan.clone(), name));
    }
    float_helpers
}

/// 1つの関数の一時変数名を、宣言順を保ったまま割り当てます。
struct FunctionTemps<'r> {
    id: FunctionId,
    registry: &'r mut NameRegistry,
    next_temp: &'r mut usize,
    sites: &'r mut Vec<((FunctionId, TempKey), String)>,
    declared: Vec<(String, CTempType)>,
    /// 同じ型の n 番目の一時変数は、完全式をまたいで同じ名前を再利用する。
    slots: Vec<(CTempType, usize, String)>,
}

impl FunctionTemps<'_> {
    fn fresh(&mut self) -> String {
        let base = format!("cytlus_temp{}", *self.next_temp);
        *self.next_temp = self
            .next_temp
            .checked_add(1)
            .expect("temporary name space exhausted");
        self.registry.allocate(&base, NamePosition::BlockScope)
    }

    fn assign_expression(
        &mut self,
        sites_here: Vec<(Span, CTempType)>,
        assigned_sites: &mut HashSet<(usize, usize)>,
    ) {
        let mut counts_by_type: Vec<(CTempType, usize)> = Vec::new();
        for (site, ty) in sites_here {
            assert!(
                assigned_sites.insert((site.start, site.end)),
                "temporary site belongs to more than one complete expression: {site:?}"
            );
            let occurrence = match counts_by_type
                .iter_mut()
                .find(|(candidate, _)| candidate == &ty)
            {
                Some((_, count)) => {
                    let occurrence = *count;
                    *count = count
                        .checked_add(1)
                        .expect("temporary slot count exhausted");
                    occurrence
                }
                None => {
                    counts_by_type.push((ty.clone(), 1));
                    0
                }
            };
            let reused = self
                .slots
                .iter()
                .find(|(candidate, index, _)| candidate == &ty && *index == occurrence)
                .map(|(_, _, name)| name.clone());
            let name = match reused {
                Some(name) => name,
                None => {
                    let name = self.fresh();
                    self.slots.push((ty.clone(), occurrence, name.clone()));
                    self.declared.push((name.clone(), ty));
                    name
                }
            };
            self.sites.push(((self.id, legacy_temp_key(site)), name));
        }
    }
}

impl CNames {
    #[cfg(test)]
    pub fn build(validated: &ValidatedProgram<'_>) -> Self {
        let keep = crate::reachability::KeepSet::compute(validated);
        Self::build_with_entry_plan(validated, &EntryPointPlan::None, &keep)
    }

    pub(crate) fn build_with_entry_plan(
        validated: &ValidatedProgram<'_>,
        entry: &EntryPointPlan,
        keep_set: &crate::reachability::KeepSet,
    ) -> Self {
        let program = validated.program();
        let declarations = source_declarations(validated);
        let identifier_chars = if validated.extern_functions().next().is_none()
            && validated
                .defined_functions()
                .all(|(_, function)| function.export.is_none())
        {
            PORTABLE_INTERNAL_IDENTIFIER_CHARS
        } else {
            PORTABLE_EXTERNAL_IDENTIFIER_CHARS
        };
        let mut registry = NameRegistry::seed(
            declarations.iter().map(|declaration| declaration.spelling),
            identifier_chars,
        );
        let mut renamed = Vec::new();
        let (mut structs, mut functions) = if program.imports.is_empty() {
            let structs = allocate_struct_names(validated, &mut registry, &mut renamed);
            let functions = allocate_function_names(validated, &mut registry, &mut renamed);
            (structs, functions)
        } else {
            let allocated = allocate_module_names(validated, &mut registry, &mut renamed);
            (allocated.structs, allocated.functions)
        };

        let cast_helpers = validated
            .integer_cast_pairs()
            .into_iter()
            .filter(CastPlan::emits_helper)
            .map(|plan| {
                let base = format!(
                    "cytlus_cast_{}_to_{}",
                    integer_name(&plan.source),
                    integer_name(&plan.target)
                );
                let name = registry.allocate(&base, NamePosition::FileScope);
                (plan, name)
            })
            .collect();

        let cast_value = registry.allocate("cytlus_value", NamePosition::BlockScope);

        let arithmetic_helpers = validated
            .checked_operations()
            .into_iter()
            .map(|plan| {
                let base = format!(
                    "cytlus_checked_{}_{}",
                    checked_op_name(&plan.op),
                    integer_name(&plan.ty)
                );
                let name = registry.allocate(&base, NamePosition::FileScope);
                (plan, name)
            })
            .collect();

        let float_helpers = allocate_float_helpers(validated, &mut registry);

        let trap = registry.allocate("cytlus_trap", NamePosition::FileScope);

        let mut binary_sites = group_function_uses(validated.function_uses(binary_temp_sites));
        let mut planned_sites = planned_temp_sites(validated);
        let mut temp_sites = Vec::new();
        let mut temps_of_function = Vec::new();
        let mut next_temp = 0usize;
        for (id, function) in validated.defined_functions() {
            let mut binary_sites = binary_sites.remove(&id).unwrap_or_default();
            // 記録順は型付けの走査順（後行順）で、外側の演算が内側より後に記録される。
            // design.md はソース上の演算位置順を求めるので、位置で並べ直す。
            // 左結合の連鎖は外側と内側の開始位置が一致するため、開始位置だけでは順が
            // 記録順へ落ちて外側が後になる。終端の降順を第 2 鍵にすると全順序になる。
            binary_sites.sort_by_key(|(site, _)| (site.start, std::cmp::Reverse(site.end)));

            let mut temps = FunctionTemps {
                id,
                registry: &mut registry,
                next_temp: &mut next_temp,
                sites: &mut temp_sites,
                declared: Vec::new(),
                slots: Vec::new(),
            };
            for (site, ty) in binary_sites {
                let name = temps.fresh();
                temps
                    .sites
                    .push(((id, legacy_temp_key(site)), name.clone()));
                temps.declared.push((name, CTempType::Value(ty)));
            }

            let planned_sites = SitesBySpan::new(planned_sites.remove(&id).unwrap_or_default());
            let mut full_expressions = Vec::new();
            collect_full_expressions(&function.body, &mut full_expressions);
            let mut assigned_sites = HashSet::new();
            for expression in full_expressions {
                let mut sites_here: Vec<(Span, CTempType)> = planned_sites
                    .within(expression.span())
                    .map(|(site, ty)| (site, ty.clone()))
                    .collect();
                sites_here.sort_by_key(|(site, _)| (site.start, std::cmp::Reverse(site.end)));
                temps.assign_expression(sites_here, &mut assigned_sites);
            }

            assert_eq!(
                assigned_sites.len(),
                planned_sites.sites.len(),
                "every planned temporary site must belong to exactly one complete expression"
            );
            let declared = temps.declared;
            temps_of_function.push((id, declared));
        }

        // helper名群は既存の割当てがすべて完了した後に、使用計画分だけ追加する。
        // 値引数・結果bits・二項右引数はヘルパごとに別スコープなので、既存の
        // `cast_value` と同じく1つずつをレジストリから受け取り、全ヘルパで共有する。
        let bitwise_plans = ordered_unique_bitwise_plans(
            validated
                .emission_body_models()
                .flat_map(SemanticModel::bitwise_operation_sites),
        );
        let bitwise_helpers = if bitwise_plans.is_empty() {
            Vec::new()
        } else {
            let bitwise_value = registry.allocate("cytlus_bitwise_value", NamePosition::BlockScope);
            let bitwise_right = registry.allocate("cytlus_bitwise_rhs", NamePosition::BlockScope);
            let bitwise_bits = registry.allocate("cytlus_bitwise_bits", NamePosition::BlockScope);

            bitwise_plans
                .into_iter()
                .map(|plan| {
                    let base = format!(
                        "cytlus_bitwise_{}_{}",
                        bitwise_op_name(&plan.op),
                        integer_name(&ResolvedType::Int {
                            width: plan.width,
                            signed: plan.signed,
                        })
                    );
                    let function = registry.allocate(&base, NamePosition::FileScope);
                    let names = BitwiseHelperNames {
                        function,
                        value: bitwise_value.clone(),
                        right: if plan.op == BitwiseOp::Not {
                            None
                        } else {
                            Some(bitwise_right.clone())
                        },
                        bits: bitwise_bits.clone(),
                    };
                    (plan, names)
                })
                .collect()
        };

        // wrapper名と共有member名は、既存の名前の割当てをすべて終えてから追加する。
        // wrapperは完全型の定義順に割り当て、同じ入力から常に同じ名前を得る。
        let mut array_types = Vec::new();
        for definition in validated.type_definitions() {
            let TypeDefinition::Array(ty) = definition else {
                continue;
            };
            let base = array_type_candidate(ty, validated);
            let name = registry.allocate(&base, NamePosition::FileScope);
            array_types.push((ty.clone(), name));
        }
        let array_items = registry.allocate("cytlus_items", NamePosition::Member);
        let mut tuple_types = Vec::new();
        let mut arity = 0;
        for definition in validated.type_definitions() {
            if let TypeDefinition::Tuple(ty) = definition {
                let ResolvedType::Tuple(elements) = ty else {
                    unreachable!()
                };
                arity = arity.max(elements.len());
                let name = registry.allocate(
                    &format!("cytlus_tuple_{}", tuple_types.len()),
                    NamePosition::FileScope,
                );
                tuple_types.push((ty.clone(), name));
            }
        }
        let tuple_members = (0..arity)
            .map(|index| {
                registry.allocate(&format!("cytlus_element_{index}"), NamePosition::Member)
            })
            .collect();

        // 評価用slotは全Legacy名の確定後に割り当てる。先に割り当てると、順序化が不要な
        // プログラムの一時名まで動いてしまう。宣言一覧も `temps_of` とは分けて持つ。
        let evaluation = allocate_evaluation_temps(
            validated.defined_functions(),
            validated
                .function_uses(|body| {
                    body.evaluation_temp_requests()
                        .iter()
                        .map(|request| (request.key.owner, request))
                })
                .map(|((id, _), request)| (id, request)),
            &mut registry,
            &mut next_temp,
        );
        temp_sites.extend(evaluation.sites);

        // 折り返しhelperは既存の全名前の後に割り当てる。折り返し呼び出しを含まない
        // プログラムではレジストリを一度も呼ばず、既存の出力を動かさない。
        let wrapping_plans = ordered_unique_wrapping_plans(
            validated
                .emission_body_models()
                .flat_map(SemanticModel::wrapping_operation_sites),
        );
        let wrapping_helpers = if wrapping_plans.is_empty() {
            Vec::new()
        } else {
            let wrapping_value =
                registry.allocate("cytlus_wrapping_value", NamePosition::BlockScope);
            let wrapping_right = registry.allocate("cytlus_wrapping_rhs", NamePosition::BlockScope);
            let wrapping_bits = registry.allocate("cytlus_wrapping_bits", NamePosition::BlockScope);

            wrapping_plans
                .into_iter()
                .map(|plan| {
                    let base = format!(
                        "cytlus_wrapping_{}_{}",
                        wrapping_op_name(&plan.op),
                        integer_name(&ResolvedType::Int {
                            width: plan.width,
                            signed: plan.signed,
                        })
                    );
                    let function = registry.allocate(&base, NamePosition::FileScope);
                    let names = WrappingHelperNames {
                        function,
                        value: wrapping_value.clone(),
                        right: if plan.op == WrappingOp::Neg {
                            None
                        } else {
                            Some(wrapping_right.clone())
                        },
                        bits: wrapping_bits.clone(),
                    };
                    (plan, names)
                })
                .collect()
        };

        // 文字列の名前は既存の全名前の後に、文字列を使うプログラムでだけ割り当てる。
        let strings = validated.uses_strings().then(|| {
            let mut helper = |used: bool, base: &str| {
                used.then(|| registry.allocate(base, NamePosition::FileScope))
            };
            let eq = helper(
                validated.emission_body_models().any(|body| {
                    body.strings().has_comparisons(StringComparison::Equality)
                        || body.match_sites().iter().any(|(_, site)| {
                            site.arms.iter().any(|arm| arm.pattern.has_string_literal())
                        })
                        || body
                            .let_else_arms()
                            .any(|arm| arm.pattern.has_string_literal())
                }),
                "cytlus_str_eq",
            );
            let compare = helper(
                validated
                    .emission_body_models()
                    .any(|body| body.strings().has_comparisons(StringComparison::Ordering)),
                "cytlus_str_compare",
            );
            let next_char = helper(
                validated.emission_body_models().any(|body| {
                    body.foreach_sources()
                        .iter()
                        .any(|(_, ty)| body.is_text_foreach_source(ty))
                }),
                "cytlus_str_next_char",
            );
            let at_signed = helper(
                validated
                    .emission_body_models()
                    .flat_map(|body| body.strings().index_plans())
                    .any(|plan| plan.signed),
                "cytlus_str_at_i64",
            );
            let at_unsigned = helper(
                validated
                    .emission_body_models()
                    .flat_map(|body| body.strings().index_plans())
                    .any(|plan| !plan.signed),
                "cytlus_str_at_u64",
            );
            let bytes_view = helper(
                validated
                    .emission_body_models()
                    .any(|body| body.string_byte_borrow_sites().next().is_some()),
                "cytlus_str_bytes",
            );
            let c_string = helper(
                validated
                    .emission_body_models()
                    .flat_map(SemanticModel::extern_argument_checks)
                    .any(|(_, check)| matches!(check, ExternArgumentCheck::CString)),
                "cytlus_str_c_string",
            );
            let scalar = next_char
                .as_ref()
                .map(|_| registry.allocate("cytlus_str_scalar", NamePosition::BlockScope));
            let remaining = next_char
                .as_ref()
                .map(|_| registry.allocate("cytlus_str_remaining", NamePosition::BlockScope));
            StringNames {
                checked_next_char: None,
                owned_view: None,
                substring: keep_set.needs_substring.then(|| SubstringNames {
                    helper: registry.allocate("cytlus_str_sub", NamePosition::FileScope),
                    input: registry.allocate("cytlus_sub_input", NamePosition::BlockScope),
                    start: registry.allocate("cytlus_sub_start", NamePosition::BlockScope),
                    end: registry.allocate("cytlus_sub_end", NamePosition::BlockScope),
                    view: registry.allocate("cytlus_sub_view", NamePosition::BlockScope),
                    status: registry.allocate("cytlus_sub_status", NamePosition::BlockScope),
                }),
                ty: registry.allocate("cytlus_str", NamePosition::FileScope),
                bytes: registry.allocate("cytlus_bytes", NamePosition::Member),
                len: registry.allocate("cytlus_len", NamePosition::Member),
                eq,
                compare,
                next_char,
                scalar,
                remaining,
                at_signed,
                at_unsigned,
                bytes_view,
                c_string,
                left: registry.allocate("cytlus_str_left", NamePosition::BlockScope),
                right: registry.allocate("cytlus_str_right", NamePosition::BlockScope),
                value: registry.allocate("cytlus_str_value", NamePosition::BlockScope),
                index: registry.allocate("cytlus_str_index", NamePosition::BlockScope),
            }
        });

        // 既存の名前を動かさず、出力されない関数も含む全siteから割り当てる。
        let mut index_helper = |signed: bool, base: &str| {
            validated.emission_body_models().flat_map(SemanticModel::bounds_sites)
                .any(|(_, site)| matches!(site, BoundsSite::Runtime { signed: sign, .. } if *sign == signed))
                .then(|| registry.allocate(base, NamePosition::FileScope))
        };
        let index_signed = index_helper(true, "cytlus_index_i64");
        let index_unsigned = index_helper(false, "cytlus_index_u64");
        // 確保済みの名前は解放されないため、同じbaseの衝突探索は続きから再開できる
        let mut return_attempt = None;
        let return_names = validated
            .defined_functions()
            .map(|(id, _)| {
                (
                    id,
                    registry.allocate_with_attempt(
                        "cytlus_return",
                        NamePosition::BlockScope,
                        &mut return_attempt,
                    ),
                )
            })
            .collect();

        // 空structのstorageも名前レジストリで確保する。既存名の割当て後に、必要な場合だけ
        // 追加し、空structを使わないプログラムの生成Cを動かさない。
        let empty_struct_member = validated
            .type_definitions()
            .iter()
            .any(|definition| {
                matches!(definition, TypeDefinition::Struct(id)
                if validated.struct_fields(*id).is_empty() && validated.alloc_type(*id).is_none())
            })
            .then(|| registry.allocate("cytlus_empty", NamePosition::Member));

        // enumの名前群も既存の全割当ての後に、enumが存在するプログラムでだけ確保する。
        let enums = (!validated.enums().is_empty()).then(|| {
            let types = validated
                .enums()
                .iter()
                .enumerate()
                .map(|(index, schema)| {
                    let source = &program.enums[validated.enum_source_index(EnumId(index))];
                    let base = if source.type_parameters.is_empty() {
                        format!("cytlus_enum_{}", schema.name)
                    } else {
                        format!("cytlus_generic_enum_{index}")
                    };
                    registry.allocate(&base, NamePosition::FileScope)
                })
                .collect();
            let tag = registry.allocate("cytlus_tag", NamePosition::Member);
            let payload = registry.allocate("cytlus_payload", NamePosition::Member);
            let empty = empty_struct_member
                .clone()
                .unwrap_or_else(|| registry.allocate("cytlus_empty", NamePosition::Member));
            let max_variants = validated
                .enums()
                .iter()
                .map(|schema| schema.variants.len())
                .max()
                .unwrap_or(0);
            let variants = (0..max_variants)
                .map(|index| {
                    registry.allocate(&format!("cytlus_variant_{index}"), NamePosition::Member)
                })
                .collect();
            let max_fields = validated
                .enums()
                .iter()
                .flat_map(|schema| &schema.variants)
                .map(|variant| variant.payload.len())
                .max()
                .unwrap_or(0);
            let fields = (0..max_fields)
                .map(|index| {
                    registry.allocate(&format!("cytlus_field_{index}"), NamePosition::Member)
                })
                .collect();
            EnumNames {
                types,
                tag,
                payload,
                empty,
                variants,
                fields,
            }
        });

        for definition in validated.type_definitions() {
            let TypeDefinition::Struct(id) = definition else {
                continue;
            };
            let source = &program.structs[validated.struct_source_index(*id)];
            if source.type_parameters.is_empty() {
                continue;
            }
            let name = registry.allocate(
                &format!("cytlus_generic_struct_{}", id.0),
                NamePosition::FileScope,
            );
            structs.push((*id, name));
            for field in &source.fields {
                allocate_source_name(
                    &mut registry,
                    &mut renamed,
                    &field.name.value,
                    NamePosition::Member,
                );
            }
        }

        functions.extend(
            validated
                .defined_functions()
                .filter(|(id, _)| validated.is_instance(*id))
                .enumerate()
                .map(|(index, (id, _))| {
                    (
                        id,
                        registry.allocate(
                            &format!("cytlus_generic_fn_{}", index + 1),
                            NamePosition::FileScope,
                        ),
                    )
                }),
        );

        functions.extend(
            validated
                .defined_functions()
                .filter(|(id, _)| validated.is_impl(*id))
                .enumerate()
                .map(|(index, (id, _))| {
                    (
                        id,
                        registry.allocate(
                            &format!("cytlus_impl_fn_{}", index + 1),
                            NamePosition::FileScope,
                        ),
                    )
                }),
        );

        let mut parameter_names = Vec::new();
        for (_, function) in validated.defined_functions() {
            for param in &function.params {
                if param.binding_name().is_none()
                    && !parameter_names
                        .iter()
                        .any(|(s, _)| *s == param.pattern.span())
                {
                    let name = registry.allocate("cytlus_param", NamePosition::BlockScope);
                    parameter_names.push((param.pattern.span(), name));
                }
            }
        }

        let mut slice_types = Vec::new();
        for definition in validated.type_definitions() {
            if let TypeDefinition::Slice(ty) = definition
                && keep_set.keeps_type(ty)
            {
                let name = registry.allocate(
                    &format!("cytlus_slice_{}", slice_types.len()),
                    NamePosition::FileScope,
                );
                slice_types.push((ty.clone(), name));
            }
        }
        let slice_members = (!slice_types.is_empty()).then(|| {
            (
                registry.allocate("cytlus_data", NamePosition::Member),
                registry.allocate("cytlus_len", NamePosition::Member),
            )
        });

        let closures = closures::ClosureNames::build(validated, keep_set, &mut registry);

        // 既存の名前割当てを保つため、飽和演算の名前は全ての既存名の後で割り当てる
        let saturating_helpers = allocate_saturating_helpers(validated, &mut registry);

        let mut names = Self {
            io: io::IoNames::allocate(keep_set.io_needs(), &mut registry),
            alloc: Default::default(),
            owned_array: Default::default(),
            closures,
            renamed,
            functions,
            callback_entries: Vec::new(),
            export_entries: HashMap::new(),
            extern_thunks: HashMap::new(),
            extern_length_checks: Vec::new(),
            structs,
            cast_helpers,
            cast_value,
            nullable_opaque_helpers: Vec::new(),
            arithmetic_helpers,
            float_helpers,
            expression_spills: Default::default(),
            bitwise_helpers,
            wrapping_helpers,
            saturating_helpers,
            trap,
            temp_sites,
            temps_of_function,
            evaluation_temps_of_function: evaluation.of_function,
            return_names,
            #[cfg(test)]
            function_name_spans: validated
                .defined_functions()
                .map(|(id, function)| (function.name.token.span, id))
                .collect(),
            array_types,
            tuple_types,
            slice_types,
            slice_members,
            tuple_members,
            array_items,
            strings,
            index_signed,
            index_unsigned,
            empty_struct_member,
            enums,
            parameter_names,
            entry_result: None,
            checked_shl_bits: None,
            size_fits_uintmax: None,
            repeat: None,
        };
        // 割当を最後に置き、非衝突の識別子とtemp番号を動かさない
        names.remap_conditional_header_names(validated, &declarations, &mut registry);
        names.allocate_entry_names(entry, &mut registry);
        if validated.defined_functions().any(|(id, _)| {
            validated.checked_shift(id).is_some_and(|shift| {
                shift.operation == crate::checked_operations::CheckedOperation::Shl
                    && matches!(shift.ty, ResolvedType::Int { signed: true, .. })
            })
        }) {
            names.checked_shl_bits =
                Some(registry.allocate("cytlus_shift_bits", NamePosition::BlockScope));
        }
        names.expression_spills = ExpressionSpill::ALL
            .map(|kind| registry.allocate(kind.base_name(), NamePosition::BlockScope));
        if validated.uses_c_int(keep_set) {
            names.size_fits_uintmax =
                Some(registry.allocate("cytlus_size_fits_uintmax", NamePosition::FileScope));
        }
        names.nullable_opaque_helpers = keep_set
            .nullable_opaque_returns(validated)
            .iter()
            .map(|result| {
                (
                    result.option,
                    registry.allocate(
                        &format!("cytlus_nullable_opaque_{}", result.option.0),
                        NamePosition::FileScope,
                    ),
                )
            })
            .collect();
        names.extern_thunks = validated
            .extern_functions()
            .filter(|(id, _)| {
                validated.canonical_function(*id) == *id && validated.lowers_extern_call(*id)
            })
            .map(|(id, definition)| {
                let function = registry.allocate(
                    &format!("cytlus_extern_{}", definition.name.value),
                    NamePosition::FileScope,
                );
                let shadowing_parameter = definition
                    .params
                    .iter()
                    .any(|parameter| {
                        parameter.binding_name().is_some_and(|name| {
                            names.c_name(&name.value, NamePosition::BlockScope)
                                == names.function_c_name(id)
                        })
                    })
                    .then(|| registry.allocate("cytlus_extern_argument", NamePosition::BlockScope));
                (
                    id,
                    ExternThunkNames {
                        function,
                        shadowing_parameter,
                    },
                )
            })
            .collect();
        let mut sites: Vec<_> = validated
            .body_uses(SemanticModel::extern_argument_checks)
            .filter_map(|((body, site), check)| match check {
                ExternArgumentCheck::Length { slice, length } if keep_set.keeps_body(body) => {
                    Some((site, slice, length))
                }
                _ => None,
            })
            .collect();
        sites.sort_by_key(|(site, _, _)| (site.start, site.end));
        let mut seen = HashSet::new();
        names.extern_length_checks = sites
            .into_iter()
            .filter(|&(_, slice, length)| seen.insert((slice, length)))
            .map(|(_, slice, length)| {
                let descriptor = names
                    .slice_type(slice)
                    .strip_prefix("cytlus_")
                    .expect("the slice descriptor has the generated prefix");
                LengthCheckName {
                    slice: slice.clone(),
                    length: length.clone(),
                    function: registry.allocate(
                        &format!("cytlus_length_{descriptor}_{}", integer_name(length)),
                        NamePosition::FileScope,
                    ),
                }
            })
            .collect();
        let mut callbacks: Vec<_> = validated
            .callback_arguments()
            .into_iter()
            .filter(|(body, _, _)| keep_set.keeps_body(*body))
            .map(|(_, _, target)| target)
            .collect();
        callbacks.sort_by_key(|id| id.0);
        callbacks.dedup();
        names.callback_entries = callbacks
            .into_iter()
            .map(|id| {
                let function = registry.allocate(
                    &format!("cytlus_callback_{}", id.0),
                    NamePosition::FileScope,
                );
                let parameters = validated
                    .function_signature(id)
                    .params
                    .iter()
                    .map(|_| {
                        registry.allocate("cytlus_callback_argument", NamePosition::BlockScope)
                    })
                    .collect();
                (
                    id,
                    CallbackEntryNames {
                        function,
                        parameters,
                    },
                )
            })
            .collect();
        names.repeat = array_repeat::RepeatNames::allocate(validated, &mut registry);
        let arrays = keep_set.array_needs();
        names.alloc = allocator::AllocNames::allocate(
            keep_set.alloc_needs(),
            arrays.elements.iter().any(|needs| needs.array),
            &mut registry,
        );
        names.owned_array = owned_array::ArrayNames::allocate(arrays, &mut registry);
        let owned = keep_set.owned_string_needs();
        if owned.needs_view_helper {
            names
                .strings
                .as_mut()
                .expect("a string view has text names")
                .owned_view = Some(OwnedStringViewNames {
                helper: registry.allocate("cytlus_string_view", NamePosition::FileScope),
                value: registry.allocate("cytlus_string_value", NamePosition::BlockScope),
            });
        }
        if owned.uses_owned_string && owned.needs_checked_next_char {
            let strings = names
                .strings
                .as_mut()
                .expect("text iteration has string names");
            strings.checked_next_char = Some(OwnedStringNames {
                minimum: registry.allocate("cytlus_string_minimum", NamePosition::BlockScope),
                byte: registry.allocate("cytlus_string_byte", NamePosition::BlockScope),
            });
        }
        names.allocate_export_entries(validated, &mut registry);
        names
    }

    // ほかの名前が変わらないように、すべての割り当てが済んでから呼ぶ。
    fn allocate_export_entries(
        &mut self,
        validated: &ValidatedProgram<'_>,
        registry: &mut NameRegistry,
    ) {
        for (index, (id, _)) in validated.export_entries().enumerate() {
            let body = registry.allocate(
                &format!("cytlus_export_body_{index}"),
                NamePosition::FileScope,
            );
            let (_, function) = self
                .functions
                .iter_mut()
                .find(|(function, _)| *function == id)
                .expect("exports have a C name");
            let function = std::mem::replace(function, body);
            let parameters = validated
                .function_signature(id)
                .params
                .iter()
                .map(|parameter| match parameter.ty {
                    ResolvedType::Slice { .. } => EntryParameterNames::Slice {
                        length: registry.allocate("cytlus_length", NamePosition::BlockScope),
                        empty: registry.allocate("cytlus_empty", NamePosition::BlockScope),
                    },
                    ResolvedType::OpaqueHandle(_) => EntryParameterNames::Handle(
                        registry.allocate("cytlus_handle", NamePosition::BlockScope),
                    ),
                    _ => EntryParameterNames::Direct,
                })
                .collect();
            let names = ExportEntryNames {
                function,
                parameters,
            };
            self.export_entries.insert(id, names);
        }
    }

    pub(crate) fn export_entry(&self, id: FunctionId) -> Option<&ExportEntryNames> {
        self.export_entries.get(&id)
    }

    pub(crate) fn callback_entries(&self) -> &[(FunctionId, CallbackEntryNames)] {
        &self.callback_entries
    }

    pub(crate) fn callback_entry(&self, id: FunctionId) -> &CallbackEntryNames {
        &self
            .callback_entries
            .iter()
            .find(|(function, _)| *function == id)
            .expect("a selected callback has an ABI entry")
            .1
    }

    fn remap_conditional_header_names(
        &mut self,
        validated: &ValidatedProgram<'_>,
        declarations: &[SourceDeclaration<'_>],
        registry: &mut NameRegistry,
    ) {
        let writer = self.io.write_bytes.is_some() || self.io.read_byte.is_some();
        for (id, name) in &mut self.functions {
            if matches!(validated.function(*id), FunctionDeclaration::Defined(function) if function.export.is_none())
            {
                rename_conditional_header_name(name, NamePosition::FileScope, registry, writer);
            }
        }
        for (id, name) in &mut self.structs {
            let source = &validated.program().structs[validated.struct_source_index(*id)];
            if source.repr_c.is_none() {
                rename_conditional_header_name(name, NamePosition::FileScope, registry, writer);
            }
        }
        for declaration in declarations {
            if declaration.position == NamePosition::FileScope
                || !is_conditional_header_remapped(
                    declaration.spelling,
                    declaration.position,
                    writer,
                )
                || self.renamed.iter().any(|(source, position, _)| {
                    source == declaration.spelling && *position == declaration.position
                })
            {
                continue;
            }
            let mut name = declaration.spelling.to_string();
            rename_conditional_header_name(&mut name, declaration.position, registry, writer);
            self.renamed
                .push((declaration.spelling.to_string(), declaration.position, name));
        }
    }

    fn allocate_entry_names(&mut self, entry: &EntryPointPlan, registry: &mut NameRegistry) {
        let function = match entry {
            EntryPointPlan::None
            | EntryPointPlan::FreestandingLimits { .. }
            | EntryPointPlan::HostedLibrary { .. } => return,
            EntryPointPlan::HostedUnit { function, .. }
            | EntryPointPlan::HostedI32 { function, .. } => function,
        };
        let (_, name) = self
            .functions
            .iter_mut()
            .find(|(id, _)| id == function)
            .expect("entry function must have an allocated C name");
        *name = registry.allocate("cytlus_entry_body", NamePosition::FileScope);
        if matches!(entry, EntryPointPlan::HostedI32 { .. }) {
            self.entry_result =
                Some(registry.allocate("cytlus_entry_result", NamePosition::BlockScope));
        }
    }

    pub(crate) fn entry_result_name(&self) -> Option<&str> {
        self.entry_result.as_deref()
    }

    pub(crate) fn checked_shl_bits_name(&self) -> Option<&str> {
        self.checked_shl_bits.as_deref()
    }

    pub(crate) fn repeat_names(&self) -> &array_repeat::RepeatNames {
        self.repeat
            .as_ref()
            .expect("a filled array has helper names")
    }

    pub(crate) fn size_fits_uintmax_name(&self) -> Option<&str> {
        self.size_fits_uintmax.as_deref()
    }

    pub fn parameter_c_name(&self, span: Span) -> &str {
        self.parameter_names
            .iter()
            .find(|(candidate, _)| *candidate == span)
            .map(|(_, name)| name.as_str())
            .expect("allocated parameter name")
    }

    pub fn function_c_name(&self, id: FunctionId) -> &str {
        self.functions
            .iter()
            .find(|(candidate, _)| *candidate == id)
            .map(|(_, name)| name.as_str())
            .unwrap_or_else(|| panic!("no C name was allocated for function {id:?}"))
    }

    pub(crate) fn extern_thunk(&self, id: FunctionId) -> Option<&ExternThunkNames> {
        self.extern_thunks.get(&id)
    }

    pub(crate) fn extern_length_checks(&self) -> &[LengthCheckName] {
        &self.extern_length_checks
    }

    pub(crate) fn extern_length_check(&self, slice: &ResolvedType, length: &ResolvedType) -> &str {
        self.extern_length_checks
            .iter()
            .find(|check| &check.slice == slice && &check.length == length)
            .map(|check| check.function.as_str())
            .expect("a retained length check has a name")
    }

    pub fn struct_c_name(&self, id: StructId) -> &str {
        self.structs
            .iter()
            .find(|(candidate, _)| *candidate == id)
            .map(|(_, name)| name.as_str())
            .unwrap_or_else(|| panic!("no C name was allocated for struct {id:?}"))
    }

    pub(crate) fn nullable_opaque_helper(&self, option: EnumId) -> &str {
        &self
            .nullable_opaque_helpers
            .iter()
            .find(|(id, _)| *id == option)
            .expect("retained nullable call has a helper")
            .1
    }

    pub fn enum_c_name(&self, id: EnumId) -> &str {
        self.enum_names()
            .types
            .get(id.0)
            .map(String::as_str)
            .unwrap_or_else(|| panic!("no C name was allocated for enum {id:?}"))
    }

    pub(crate) fn enum_tag_member(&self) -> &str {
        &self.enum_names().tag
    }

    pub(crate) fn enum_payload_member(&self) -> &str {
        &self.enum_names().payload
    }

    pub(crate) fn enum_empty_member(&self) -> &str {
        &self.enum_names().empty
    }

    pub(crate) fn enum_variant_member(&self, id: VariantId) -> &str {
        self.enum_names()
            .variants
            .get(id.0)
            .map(String::as_str)
            .unwrap_or_else(|| panic!("no member name was allocated for variant {id:?}"))
    }

    pub(crate) fn enum_field_member(&self, index: usize) -> &str {
        self.enum_names()
            .fields
            .get(index)
            .map(String::as_str)
            .unwrap_or_else(|| panic!("no member name was allocated for payload field {index}"))
    }

    fn enum_names(&self) -> &EnumNames {
        self.enums
            .as_ref()
            .expect("an enum type or operation implies allocated enum names")
    }

    pub fn c_name<'a>(&'a self, spelling: &'a str, position: NamePosition) -> &'a str {
        debug_assert_ne!(
            position,
            NamePosition::FileScope,
            "file-scope C names must be looked up by FunctionId or StructId"
        );
        if let Some((_, _, generated)) = self
            .renamed
            .iter()
            .find(|(source, source_position, _)| source == spelling && *source_position == position)
        {
            generated
        } else {
            debug_assert!(
                !is_remapped(spelling, position) && !is_stddef_remapped(spelling, position),
                "remapped C name was not allocated: {spelling:?} at {position:?}"
            );
            spelling
        }
    }

    pub fn cast_helper(&self, plan: &CastPlan) -> &str {
        self.cast_helpers
            .iter()
            .find(|(candidate, _)| candidate == plan)
            .map(|(_, name)| name.as_str())
            .unwrap_or_else(|| panic!("no helper name was chosen for {plan:?}"))
    }

    /// 変換ヘルパを割り当て順に返します。
    pub fn cast_helpers(&self) -> impl Iterator<Item = (&CastPlan, &str)> {
        self.cast_helpers
            .iter()
            .map(|(plan, name)| (plan, name.as_str()))
    }

    /// 変換ヘルパが受け取るオペランドの名前です。ヘルパ 1 つごとに別のスコープなので
    /// 名前は 1 つで足ります。
    pub fn cast_value(&self) -> &str {
        &self.cast_value
    }

    pub fn arithmetic_helper(&self, plan: &ArithmeticPlan) -> &str {
        self.arithmetic_helpers
            .iter()
            .find(|(candidate, _)| candidate == plan)
            .map(|(_, name)| name.as_str())
            .unwrap_or_else(|| panic!("no helper name was chosen for {plan:?}"))
    }

    pub(crate) fn expression_spill_name(&self, kind: ExpressionSpill) -> &str {
        &self.expression_spills[kind as usize]
    }

    pub fn float_helper(&self, plan: &FloatPlan) -> &str {
        self.float_helpers
            .iter()
            .find(|(candidate, _)| candidate == plan)
            .map(|(_, name)| name.as_str())
            .unwrap_or_else(|| panic!("no helper name was chosen for {plan:?}"))
    }

    pub fn float_helpers(&self) -> impl Iterator<Item = (&FloatPlan, &str)> {
        self.float_helpers
            .iter()
            .map(|(plan, name)| (plan, name.as_str()))
    }

    /// bitwise計画1件に割り当てたヘルパ名・オペランド名を返します。
    pub(crate) fn bitwise_helper_names(&self, plan: &BitwisePlan) -> &BitwiseHelperNames {
        self.bitwise_helpers
            .iter()
            .find(|(candidate, _)| candidate == plan)
            .map(|(_, names)| names)
            .unwrap_or_else(|| panic!("no helper names were chosen for {plan:?}"))
    }

    /// 使用されたbitwiseヘルパを割り当て順に返します。
    pub(crate) fn bitwise_helpers(
        &self,
    ) -> impl Iterator<Item = (&BitwisePlan, &BitwiseHelperNames)> {
        self.bitwise_helpers
            .iter()
            .map(|(plan, names)| (plan, names))
    }

    /// 折り返し計画1件に割り当てたヘルパ名・オペランド名を返します。
    pub(crate) fn wrapping_helper_names(&self, plan: &WrappingPlan) -> &WrappingHelperNames {
        self.wrapping_helpers
            .iter()
            .find(|(candidate, _)| candidate == plan)
            .map(|(_, names)| names)
            .unwrap_or_else(|| panic!("no helper names were chosen for {plan:?}"))
    }

    /// 使用された折り返しヘルパを割り当て順に返します。
    pub(crate) fn wrapping_helpers(
        &self,
    ) -> impl Iterator<Item = (&WrappingPlan, &WrappingHelperNames)> {
        self.wrapping_helpers
            .iter()
            .map(|(plan, names)| (plan, names))
    }

    pub(crate) fn saturating_helper_names(&self, plan: &SaturatingPlan) -> &SaturatingHelperNames {
        self.saturating_helpers
            .iter()
            .find(|(candidate, _)| candidate == plan)
            .map(|(_, names)| names)
            .expect("a saturating plan has allocated names")
    }

    pub(crate) fn saturating_helpers(
        &self,
    ) -> impl Iterator<Item = (&SaturatingPlan, &SaturatingHelperNames)> {
        self.saturating_helpers
            .iter()
            .map(|(plan, names)| (plan, names))
    }

    pub fn trap(&self) -> &str {
        &self.trap
    }

    /// 演算・aggregate backing・配列代入の一時名を返します。
    #[cfg(test)]
    pub fn temp_at(&self, operation: Span) -> &str {
        self.temp_for(legacy_temp_key(operation))
    }

    /// 完成した評価計画の用途付きkeyに対応する一時名を返します。
    /// Legacy / ordinal 0 は `temp_at` と同じslotです。
    #[cfg(test)]
    pub fn temp_for(&self, key: TempKey) -> &str {
        self.try_temp_for(key)
            .unwrap_or_else(|| panic!("no temp name was chosen for {key:?}"))
    }

    /// 用途付きkeyに対応する一時名が見つかれば返します。
    #[cfg(test)]
    pub fn try_temp_for(&self, key: TempKey) -> Option<&str> {
        self.temp_sites
            .iter()
            .find(|((_, candidate), _)| *candidate == key)
            .map(|(_, name)| name.as_str())
    }

    pub(crate) fn try_temp_in(&self, function: FunctionId, key: TempKey) -> Option<&str> {
        self.temp_sites_in(function)
            .find_map(|(candidate, name)| (*candidate == key).then_some(name))
    }

    pub(crate) fn temp_sites_in(
        &self,
        function: FunctionId,
    ) -> impl Iterator<Item = (&TempKey, &str)> {
        self.temp_sites
            .iter()
            .filter_map(move |((owner, key), name)| {
                (*owner == function).then_some((key, name.as_str()))
            })
    }

    #[cfg(test)]
    fn source_function(&self, site: Span) -> FunctionId {
        self.function_name_spans
            .iter()
            .find(|(name, _)| *name == site)
            .map(|(_, id)| *id)
            .expect("expected function name span")
    }

    /// Legacy slotのうち、関数本体の先頭に宣言する一時変数を宣言順に返します。
    ///
    /// `function` は関数名トークンの位置（`FunctionDef.name.token.span`）で渡す。
    /// `fn` キーワードの位置ではない。宣言済みの型が関数名位置を鍵にしているのに
    /// 合わせてあり、ここだけ別の位置を使うと必ず見つからずパニックする。
    #[cfg(test)]
    pub fn temps_of(&self, function: Span) -> &[(String, CTempType)] {
        self.temps_in(self.source_function(function))
    }

    pub(crate) fn temps_in(&self, function: FunctionId) -> &[(String, CTempType)] {
        self.temps_of_function
            .iter()
            .find(|(candidate, _)| *candidate == function)
            .map(|(_, temps)| temps.as_slice())
            .unwrap_or_else(|| panic!("no temp list was collected for function at {function:?}"))
    }

    pub(crate) fn return_name(&self, function: FunctionId) -> &str {
        self.return_names
            .iter()
            .find(|(candidate, _)| *candidate == function)
            .map(|(_, name)| name.as_str())
            .unwrap_or_else(|| panic!("no return name was chosen for function at {function:?}"))
    }

    /// 評価計画のために追加で宣言するslotです。`temps_of` との重複はありません。
    ///
    /// 順序化rendererは `temps_of` とこの一覧を関数本体の先頭で宣言します。
    /// keyごとの初期化は元の完全式内で行い、別の関数activationとは共有しません。
    /// `function` は `temps_of` と同じ関数名トークンの位置です。
    #[cfg(test)]
    pub fn evaluation_temps_of(&self, function: Span) -> &[(String, CTempType)] {
        self.evaluation_temps_in(self.source_function(function))
    }

    pub(crate) fn evaluation_temps_in(&self, function: FunctionId) -> &[(String, CTempType)] {
        self.evaluation_temps_of_function
            .iter()
            .find(|(candidate, _)| *candidate == function)
            .map(|(_, temps)| temps.as_slice())
            .unwrap_or_else(|| {
                panic!("no evaluation temp list was collected for function at {function:?}")
            })
    }

    pub fn tuple_type(&self, ty: &ResolvedType) -> &str {
        &self
            .tuple_types
            .iter()
            .find(|(existing, _)| existing == ty)
            .expect("tuple type must have a C name")
            .1
    }

    pub fn tuple_member(&self, index: usize) -> &str {
        &self.tuple_members[index]
    }

    /// 配列型に割り当てたwrapper型名を返します。
    pub fn array_type(&self, ty: &ResolvedType) -> &str {
        self.array_types
            .iter()
            .find(|(candidate, _)| candidate == ty)
            .map(|(_, name)| name.as_str())
            .unwrap_or_else(|| panic!("no wrapper name was chosen for {ty:?}"))
    }

    pub(crate) fn slice_type(&self, ty: &ResolvedType) -> &str {
        &self
            .slice_types
            .iter()
            .find(|(candidate, _)| candidate == ty)
            .expect("a kept slice must have a descriptor name")
            .1
    }

    pub(crate) fn slice_members(&self) -> (&str, &str) {
        let (data, len) = self
            .slice_members
            .as_ref()
            .expect("a kept slice must have descriptor members");
        (data, len)
    }

    /// すべての配列wrapperが共有する要素member名を返します。
    pub fn array_items(&self) -> &str {
        &self.array_items
    }

    /// 空structを標準Cで表すための非公開storage member名です。
    pub(crate) fn empty_struct_member(&self) -> &str {
        self.empty_struct_member
            .as_deref()
            .expect("an empty struct must have a storage member name")
    }

    /// 文字列を使わないプログラムでは `None` です。
    pub(crate) fn strings(&self) -> Option<&StringNames> {
        self.strings.as_ref()
    }

    pub(crate) fn index_signed(&self) -> Option<&str> {
        self.index_signed.as_deref()
    }

    pub(crate) fn index_unsigned(&self) -> Option<&str> {
        self.index_unsigned.as_deref()
    }

    /// 文字列の型・演算を描画する位置からだけ呼びます。
    pub(crate) fn string_names(&self) -> &StringNames {
        self.strings
            .as_ref()
            .expect("a string type or operation implies allocated string names")
    }
}

fn is_conditional_header_remapped(name: &str, position: NamePosition, writer: bool) -> bool {
    limits_macro_kind(name).is_some()
        || is_stddef_remapped(name, position)
        || (writer && io_header_conflict(name, position))
}

fn rename_conditional_header_name(
    name: &mut String,
    position: NamePosition,
    registry: &mut NameRegistry,
    writer: bool,
) {
    if is_conditional_header_remapped(name, position, writer) {
        *name = registry.allocate(&format!("cytlus_{name}"), position);
    }
}

/// Legacy slotとは独立した追加poolです。型・pointer/valueごとのslot数は、
/// その関数の1完全式が要求する最大数になります。同一完全式のlivenessは解析せず、
/// nested結果も含めて全要求へ別slotを割り当てます。
struct EvaluationTempNames {
    sites: Vec<((FunctionId, TempKey), String)>,
    of_function: Vec<(FunctionId, Vec<(String, CTempType)>)>,
}

fn allocate_evaluation_temps<'a>(
    functions: impl IntoIterator<Item = (FunctionId, &'a FunctionDef)>,
    requests: impl IntoIterator<Item = (FunctionId, &'a EvaluationTempRequest)>,
    registry: &mut NameRegistry,
    next_temp: &mut usize,
) -> EvaluationTempNames {
    let mut seen = BTreeSet::new();
    let mut requests_by_function = HashMap::<_, Vec<_>>::new();
    for (id, request) in requests {
        assert_ne!(
            request.key.role,
            TempRole::Legacy,
            "Legacy temporaries must use the existing allocation path"
        );
        assert!(
            seen.insert((id, ordered_temp_key(request.key))),
            "duplicate evaluation temporary key: {:?}",
            request.key
        );
        requests_by_function
            .entry(id)
            .or_default()
            .push((request.key.owner, request));
    }

    let mut result = EvaluationTempNames {
        sites: Vec::new(),
        of_function: Vec::new(),
    };
    for (id, function) in functions {
        let requests = SitesBySpan::new(requests_by_function.remove(&id).unwrap_or_default());
        let mut assigned = BTreeSet::new();
        let mut full_expressions = Vec::new();
        collect_full_expressions(&function.body, &mut full_expressions);
        let mut slots: Vec<(CTempType, usize, String)> = Vec::new();
        let mut declarations = Vec::new();
        for expression in full_expressions {
            let expression_span = expression.span();
            let mut requests_here: Vec<_> = requests
                .within(expression_span)
                .map(|(_, request)| *request)
                .filter(|request| !is_dedicated_temp(request.key.role))
                .collect();
            requests_here.sort_by_key(|request| {
                (
                    request.key.owner.start,
                    std::cmp::Reverse(request.key.owner.end),
                    request.key.role,
                    request.key.ordinal,
                )
            });

            let mut counts_by_type: Vec<(CTempType, usize)> = Vec::new();
            for request in requests_here {
                assert!(
                    assigned.insert(ordered_temp_key(request.key)),
                    "evaluation temporary belongs to more than one complete expression: {:?}",
                    request.key
                );
                let ty = temp_type_for(request);
                let occurrence = if let Some((_, count)) = counts_by_type
                    .iter_mut()
                    .find(|(candidate, _)| candidate == &ty)
                {
                    let occurrence = *count;
                    *count = count
                        .checked_add(1)
                        .expect("temporary slot count exhausted");
                    occurrence
                } else {
                    counts_by_type.push((ty.clone(), 1));
                    0
                };
                let name = if let Some((_, _, name)) = slots
                    .iter()
                    .find(|(candidate, index, _)| candidate == &ty && *index == occurrence)
                {
                    name.clone()
                } else {
                    let base = format!("cytlus_temp{next_temp}");
                    *next_temp = next_temp
                        .checked_add(1)
                        .expect("temporary name space exhausted");
                    let name = registry.allocate(&base, NamePosition::BlockScope);
                    slots.push((ty.clone(), occurrence, name.clone()));
                    declarations.push((name.clone(), ty));
                    name
                };
                result.sites.push(((id, request.key), name));
            }
        }
        // matchとfor-eachの保存値・束縛は文・defer・ネスト境界を跨いで生き得るため完全式slotを共有しない
        let mut dedicated_requests: Vec<_> = requests
            .sites
            .iter()
            .map(|(_, request)| *request)
            .filter(|request| is_dedicated_temp(request.key.role))
            .collect();
        dedicated_requests.sort_by_key(|request| {
            (
                request.key.owner.start,
                std::cmp::Reverse(request.key.owner.end),
                request.key.role,
                request.key.ordinal,
            )
        });
        for request in dedicated_requests {
            assert!(
                assigned.insert(ordered_temp_key(request.key)),
                "duplicate dedicated evaluation temporary: {:?}",
                request.key
            );
            let ty = temp_type_for(request);
            let base = format!("cytlus_temp{next_temp}");
            *next_temp = next_temp
                .checked_add(1)
                .expect("temporary name space exhausted");
            let name = registry.allocate(&base, NamePosition::BlockScope);
            declarations.push((name.clone(), ty));
            result.sites.push(((id, request.key), name));
        }
        assert_eq!(
            assigned.len(),
            requests.sites.len(),
            "every evaluation temporary must belong to exactly one complete expression"
        );
        result.of_function.push((id, declarations));
    }
    assert!(
        requests_by_function.is_empty(),
        "every evaluation temporary must belong to a defined function"
    );
    result
}

fn temp_type_for(request: &EvaluationTempRequest) -> CTempType {
    match request.kind {
        EvaluationTempKind::Value => CTempType::Value(request.ty.clone()),
        EvaluationTempKind::PlacePointer => CTempType::PlacePointer(request.ty.clone()),
        EvaluationTempKind::ReadOnlyPlacePointer => {
            CTempType::ReadOnlyPlacePointer(request.ty.clone())
        }
    }
}

fn is_dedicated_temp(role: TempRole) -> bool {
    matches!(
        role,
        TempRole::TupleBinding
            | TempRole::PatternLetSubject
            | TempRole::MatchSubject
            | TempRole::MatchBinding
            | TempRole::ForEachCurrent
            | TempRole::ForEachEnd
            | TempRole::ForEachStride
            | TempRole::ForEachArray
            | TempRole::ForEachIndex
            | TempRole::ForEachBinding
            | TempRole::IteratorPlace
            | TempRole::IteratorOwned
            | TempRole::IteratorResult
            | TempRole::IteratorProjectionBase
            | TempRole::IteratorProjection
            | TempRole::IteratorIndex
    )
}

fn ordered_temp_key(key: TempKey) -> (usize, usize, TempRole, usize) {
    (key.owner.start, key.owner.end, key.role, key.ordinal)
}

pub(crate) fn legacy_temp_key(owner: Span) -> TempKey {
    TempKey {
        owner,
        role: TempRole::Legacy,
        ordinal: 0,
    }
}

fn array_type_candidate(ty: &ResolvedType, validated: &ValidatedProgram<'_>) -> String {
    let mut dimensions = Vec::new();
    let mut base = ty;
    while let ResolvedType::Array { element, length } = base {
        dimensions.push(length.to_string());
        base = element;
    }
    assert!(
        !dimensions.is_empty(),
        "wrapper names can only be allocated for array types"
    );

    let base_name = match base {
        ResolvedType::OpaqueHandle(_) => {
            unreachable!("opaque handles are rejected before C naming")
        }
        ResolvedType::Bool => "bool".to_string(),
        ResolvedType::Int { .. } => integer_name(base),
        ResolvedType::CInt(kind) => kind.cytlus_name().to_string(),
        ResolvedType::Float(FloatWidth::F32) => "f32".to_string(),
        ResolvedType::Float(FloatWidth::F64) => "f64".to_string(),
        ResolvedType::Str => "str".to_string(),
        ResolvedType::StrView => "strview".to_string(),
        ResolvedType::Char => "char".to_string(),
        ResolvedType::Tuple(_) => "tuple".to_string(),
        ResolvedType::Struct(id) => validated.struct_name(*id).to_string(),
        ResolvedType::Enum(id) => validated.enum_schema(*id).name.clone(),
        ResolvedType::Unit => "unit".to_string(),
        ResolvedType::Unknown
        | ResolvedType::OpaqueParameter { .. }
        | ResolvedType::Array { .. }
        | ResolvedType::Slice { .. }
        | ResolvedType::CCallback { .. }
        | ResolvedType::Function { .. } => {
            unreachable!(
                "validated array wrappers always have a value type at their innermost layer"
            )
        }
    };
    format!("cytlus_array_{base_name}_{}", dimensions.join("x"))
}

/// 関数のソース上の全体範囲です。演算の出現位置がどの関数に属するかを判定するために使います。
#[cfg(test)]
fn function_extent(function: &FunctionDef) -> Span {
    Span::new(function.token.span.start, function.body.close.end)
}

fn span_within(outer: Span, inner: Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

struct SitesBySpan<T> {
    sites: Vec<(Span, T)>,
    by_start: Vec<usize>,
}

impl<T> SitesBySpan<T> {
    fn new(sites: impl IntoIterator<Item = (Span, T)>) -> Self {
        let sites: Vec<_> = sites.into_iter().collect();
        let mut by_start: Vec<_> = (0..sites.len()).collect();
        by_start.sort_unstable_by_key(|&index| sites[index].0.start);
        Self { sites, by_start }
    }

    fn within(&self, extent: Span) -> impl Iterator<Item = (Span, &T)> {
        let start = self
            .by_start
            .partition_point(|&index| self.sites[index].0.start < extent.start);
        let end = self
            .by_start
            .partition_point(|&index| self.sites[index].0.start <= extent.end);
        let mut indices: Vec<_> = self.by_start[start..end]
            .iter()
            .copied()
            .filter(|&index| span_within(extent, self.sites[index].0))
            .collect();
        // 同位置のsiteの割当順を保つため、検索後は表の記録順へ戻す
        indices.sort_unstable();
        indices.into_iter().map(|index| {
            let (site, value) = &self.sites[index];
            (*site, value)
        })
    }
}

fn group_function_uses<T>(
    uses: impl IntoIterator<Item = ((FunctionId, Span), T)>,
) -> HashMap<FunctionId, Vec<(Span, T)>> {
    let mut grouped = HashMap::<_, Vec<_>>::new();
    for ((function, site), value) in uses {
        grouped.entry(function).or_default().push((site, value));
    }
    grouped
}

fn planned_temp_sites(
    validated: &ValidatedProgram<'_>,
) -> HashMap<FunctionId, Vec<(Span, CTempType)>> {
    let mut seen = HashSet::new();
    group_function_uses(validated.function_uses(planned_body_temp_sites).map(
        |((id, _), (site, ty))| {
            assert!(
                seen.insert((id, site)),
                "a planned temporary site must have exactly one kind: {site:?}"
            );
            ((id, site), ty)
        },
    ))
}

fn binary_temp_sites(body: &SemanticModel) -> impl Iterator<Item = (Span, ResolvedType)> + '_ {
    body.checked_operation_sites()
        .iter()
        .filter(|(_, plan)| plan.op != CheckedOp::Neg)
        .map(|(site, plan)| (*site, plan.ty.clone()))
        .chain(
            body.float_operation_sites()
                .iter()
                .filter(|(_, plan)| plan.op == FloatOp::Div)
                .map(|(site, plan)| (*site, ResolvedType::Float(plan.width))),
        )
        .chain(
            body.bitwise_operation_sites()
                .iter()
                .filter(|(_, plan)| plan.op != BitwiseOp::Not)
                .map(|(site, plan)| {
                    (
                        *site,
                        ResolvedType::Int {
                            width: plan.width,
                            signed: plan.signed,
                        },
                    )
                }),
        )
}

fn planned_body_temp_sites(body: &SemanticModel) -> Vec<(Span, (Span, CTempType))> {
    let mut sites = Vec::new();

    for (assignment, plan) in body.array_assignment_sites() {
        sites.extend(plan.anchors.iter().map(|anchor| {
            (
                *assignment,
                (anchor.access, CTempType::PlacePointer(anchor.ty.clone())),
            )
        }));
        if let Some(literal) = plan.literal {
            sites.push((*assignment, (literal, CTempType::Value(plan.ty.clone()))));
        }
    }
    sites.extend(
        body.array_literal_value_sites()
            .iter()
            .map(|(site, plan)| (*site, (*site, CTempType::Value(plan.ty.clone())))),
    );
    sites.extend(
        body.call_result_sites()
            .iter()
            .map(|(site, plan)| (*site, (*site, CTempType::Value(plan.ty.clone())))),
    );

    sites
}

fn collect_full_expressions<'a>(block: &'a BlockStatement, expressions: &mut Vec<&'a Expression>) {
    for statement in &block.statements {
        collect_statement_expressions(statement, expressions);
    }
}

fn collect_statement_expressions<'a>(
    statement: &'a Statement,
    expressions: &mut Vec<&'a Expression>,
) {
    match statement {
        Statement::Defer { body, .. } => match body {
            DeferBody::Statement(value) => collect_statement_expressions(value, expressions),
            DeferBody::Block(value) => collect_full_expressions(value, expressions),
        },
        Statement::Let { value, .. }
        | Statement::PatternLet { value, .. }
        | Statement::TupleLet { value, .. }
        | Statement::TupleAssign { value, .. } => expressions.push(value),
        Statement::LetElse {
            value, alternative, ..
        } => {
            expressions.push(value);
            collect_full_expressions(alternative, expressions);
        }
        Statement::Return { return_value, .. } => {
            if let Some(value) = return_value {
                expressions.push(value);
            }
        }
        Statement::While {
            condition, body, ..
        } => {
            expressions.push(condition);
            collect_full_expressions(body, expressions);
        }
        Statement::ForEach { source, body, .. } => {
            expressions.extend(source.expressions());
            collect_full_expressions(body, expressions);
        }
        Statement::For {
            initializer,
            condition,
            update,
            body,
            ..
        } => {
            if let Some(value) = initializer {
                collect_statement_expressions(value, expressions);
            }
            if let Some(value) = condition {
                expressions.push(value);
            }
            if let Some(value) = update {
                expressions.push(value);
            }
            collect_full_expressions(body, expressions);
        }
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
            expressions.push(condition);
            collect_full_expressions(consequence, expressions);
            if let Some(alternative) = alternative {
                collect_full_expressions(alternative, expressions);
            }
        }
        Statement::Expression { expression, .. } => expressions.push(expression),
        Statement::BorrowText {
            source,
            success,
            failure,
            ..
        } => {
            expressions.extend(source.expressions());
            collect_full_expressions(success, expressions);
            collect_full_expressions(failure, expressions);
        }
        Statement::Match {
            scrutinee, arms, ..
        } => {
            expressions.push(scrutinee);
            for arm in arms {
                expressions.extend(arm.guard.as_deref());
                collect_full_expressions(&arm.body, expressions);
            }
        }
        Statement::Break { .. } | Statement::Continue { .. } => {}
    }
}

fn bitwise_op_name(op: &BitwiseOp) -> &'static str {
    match op {
        BitwiseOp::And => "and",
        BitwiseOp::Or => "or",
        BitwiseOp::Xor => "xor",
        BitwiseOp::Not => "not",
    }
}

/// 出現位置つきのbitwise計画から、使用計画を重複除去して並べます。
///
/// 順序鍵は演算種別→符号→幅（`BitwiseOp`・`IntWidth`の宣言順に一致する導出`Ord`、
/// 符号は符号付きを先にするため反転）です。表そのものではなくsite列を受け取る
/// 純粋関数です。上流のwriterを経由しなくても、合成したsite列で検査できます。
fn ordered_unique_bitwise_plans<'a>(
    sites: impl IntoIterator<Item = &'a (Span, BitwisePlan)>,
) -> Vec<BitwisePlan> {
    let mut plans: Vec<BitwisePlan> = Vec::new();
    for (_, plan) in sites {
        if !plans.contains(plan) {
            plans.push(*plan);
        }
    }
    plans.sort_by_key(|plan| (plan.op, !plan.signed, plan.width));
    plans
}

fn allocate_saturating_helpers(
    validated: &ValidatedProgram,
    registry: &mut NameRegistry,
) -> Vec<(SaturatingPlan, SaturatingHelperNames)> {
    let mut plans = Vec::new();
    for (_, plan) in validated
        .emission_body_models()
        .flat_map(SemanticModel::saturating_operation_sites)
    {
        if !plans.contains(plan) {
            plans.push(*plan);
        }
    }
    plans.sort_by_key(|plan| (plan.op, !plan.signed, plan.width));
    if plans.is_empty() {
        return Vec::new();
    }
    let left = registry.allocate("cytlus_saturating_lhs", NamePosition::BlockScope);
    let right = registry.allocate("cytlus_saturating_rhs", NamePosition::BlockScope);
    plans
        .into_iter()
        .map(|plan| {
            let op = match plan.op {
                SaturatingOp::Add => "add",
                SaturatingOp::Sub => "sub",
            };
            let ty = integer_name(&ResolvedType::Int {
                width: plan.width,
                signed: plan.signed,
            });
            let function = registry.allocate(
                &format!("cytlus_saturating_{op}_{ty}"),
                NamePosition::FileScope,
            );
            (
                plan,
                SaturatingHelperNames {
                    function,
                    left: left.clone(),
                    right: right.clone(),
                },
            )
        })
        .collect()
}

fn wrapping_op_name(op: &WrappingOp) -> &'static str {
    match op {
        WrappingOp::Add => "add",
        WrappingOp::Sub => "sub",
        WrappingOp::Mul => "mul",
        WrappingOp::Neg => "neg",
        WrappingOp::Div => "div",
        WrappingOp::Rem => "rem",
    }
}

/// 出現位置つきの折り返し計画から、使用計画を重複除去して並べます。
///
/// 順序鍵は演算種別→符号→幅（`WrappingOp`・`IntWidth`の宣言順に一致する導出`Ord`、
/// 符号は符号付きを先にするため反転）です。
fn ordered_unique_wrapping_plans<'a>(
    sites: impl IntoIterator<Item = &'a (Span, WrappingPlan)>,
) -> Vec<WrappingPlan> {
    let mut plans: Vec<WrappingPlan> = Vec::new();
    for (_, plan) in sites {
        if !plans.contains(plan) {
            plans.push(*plan);
        }
    }
    plans.sort_by_key(|plan| (plan.op, !plan.signed, plan.width));
    plans
}

fn checked_op_name(op: &CheckedOp) -> &'static str {
    match op {
        CheckedOp::Add => "add",
        CheckedOp::Sub => "sub",
        CheckedOp::Mul => "mul",
        CheckedOp::Div => "div",
        CheckedOp::Rem => "rem",
        CheckedOp::Shl => "shl",
        CheckedOp::Shr => "shr",
        CheckedOp::Neg => "neg",
    }
}

fn allocate_source_name(
    registry: &mut NameRegistry,
    renamed: &mut Vec<(String, NamePosition, String)>,
    spelling: &str,
    position: NamePosition,
) {
    if !is_remapped(spelling, position)
        || renamed
            .iter()
            .any(|(source, source_position, _)| source == spelling && *source_position == position)
    {
        return;
    }

    let generated = registry.allocate(&format!("cytlus_{spelling}"), position);
    renamed.push((spelling.to_string(), position, generated));
}

fn allocate_file_scope_name(
    registry: &mut NameRegistry,
    spelling: &str,
    previously_allocated: &mut Vec<(String, String)>,
) -> String {
    if !is_remapped(spelling, NamePosition::FileScope) {
        return spelling.to_string();
    }
    if let Some((_, generated)) = previously_allocated.iter().find(|(s, _)| s == spelling) {
        return generated.clone();
    }
    let generated = registry.allocate(&format!("cytlus_{spelling}"), NamePosition::FileScope);
    previously_allocated.push((spelling.to_string(), generated.clone()));
    generated
}

fn allocate_struct_names(
    validated: &ValidatedProgram<'_>,
    registry: &mut NameRegistry,
    renamed: &mut Vec<(String, NamePosition, String)>,
) -> Vec<(StructId, String)> {
    let mut structs = Vec::new();
    let mut previously_allocated = Vec::new();
    for (idx, definition) in validated.program().structs.iter().enumerate() {
        let Some(id) = validated.singleton_struct_id(idx) else {
            continue;
        };
        let name =
            allocate_file_scope_name(registry, &definition.name.value, &mut previously_allocated);
        structs.push((id, name));
        for field in &definition.fields {
            allocate_source_name(
                registry,
                renamed,
                field.name.value.as_str(),
                NamePosition::Member,
            );
        }
    }
    structs
}

fn allocate_function_names(
    validated: &ValidatedProgram<'_>,
    registry: &mut NameRegistry,
    renamed: &mut Vec<(String, NamePosition, String)>,
) -> Vec<(FunctionId, String)> {
    let mut functions = Vec::new();
    let mut previously_allocated = Vec::new();
    for (id, function) in validated.defined_functions() {
        if !validated.is_instance(id) && !validated.is_impl(id) {
            let name =
                allocate_file_scope_name(registry, &function.name.value, &mut previously_allocated);
            functions.push((id, name));
        }
        for parameter in &function.params {
            if let Some(name) = parameter.binding_name() {
                allocate_source_name(
                    registry,
                    renamed,
                    name.value.as_str(),
                    NamePosition::BlockScope,
                );
            } else {
                let mut idents = Vec::new();
                parameter.pattern.collect_binding_identifiers(&mut idents);
                for ident in idents {
                    allocate_source_name(
                        registry,
                        renamed,
                        ident.value.as_str(),
                        NamePosition::BlockScope,
                    );
                }
            }
        }
        let mut block_declarations = Vec::new();
        collect_block_declarations(&function.body, &mut block_declarations);
        for declaration in block_declarations {
            allocate_source_name(
                registry,
                renamed,
                declaration.spelling,
                declaration.position,
            );
        }
    }

    for (id, function) in validated.extern_functions() {
        let name =
            allocate_file_scope_name(registry, &function.name.value, &mut previously_allocated);
        functions.push((id, name));
        for parameter in &function.params {
            if let Some(name) = parameter.binding_name() {
                allocate_source_name(
                    registry,
                    renamed,
                    name.value.as_str(),
                    NamePosition::BlockScope,
                );
            } else {
                let mut idents = Vec::new();
                parameter.pattern.collect_binding_identifiers(&mut idents);
                for ident in idents {
                    allocate_source_name(
                        registry,
                        renamed,
                        ident.value.as_str(),
                        NamePosition::BlockScope,
                    );
                }
            }
        }
    }
    functions
}

enum OrdinaryDecl<'a> {
    Function {
        id: FunctionId,
        module: ModuleId,
        spelling: &'a str,
        span: Span,
    },
    Struct {
        id: StructId,
        module: ModuleId,
        spelling: &'a str,
        span: Span,
    },
}

impl<'a> OrdinaryDecl<'a> {
    fn module(&self) -> ModuleId {
        match *self {
            OrdinaryDecl::Function { module, .. } | OrdinaryDecl::Struct { module, .. } => module,
        }
    }

    fn spelling(&self) -> &'a str {
        match *self {
            OrdinaryDecl::Function { spelling, .. } | OrdinaryDecl::Struct { spelling, .. } => {
                spelling
            }
        }
    }

    fn span(&self) -> Span {
        match *self {
            OrdinaryDecl::Function { span, .. } | OrdinaryDecl::Struct { span, .. } => span,
        }
    }
}

fn collect_module_nested_spellings(
    validated: &ValidatedProgram<'_>,
) -> HashMap<ModuleId, HashSet<String>> {
    let mut spellings = HashMap::new();
    for (_, function) in validated.defined_functions() {
        let set = spellings
            .entry(function.module)
            .or_insert_with(HashSet::new);
        for param in &function.params {
            if let Some(name) = param.binding_name() {
                set.insert(name.value.clone());
            } else {
                let mut idents = Vec::new();
                param.pattern.collect_binding_identifiers(&mut idents);
                for ident in idents {
                    set.insert(ident.value.clone());
                }
            }
        }
        let mut block_decls = Vec::new();
        collect_block_declarations(&function.body, &mut block_decls);
        for decl in block_decls {
            set.insert(decl.spelling.to_string());
        }
    }
    for (_, ext) in validated.extern_functions() {
        let set = spellings.entry(ext.module).or_insert_with(HashSet::new);
        for param in &ext.params {
            if let Some(name) = param.binding_name() {
                set.insert(name.value.clone());
            }
        }
    }
    for def in &validated.program().structs {
        let set = spellings.entry(def.module).or_insert_with(HashSet::new);
        for field in &def.fields {
            set.insert(field.name.value.clone());
        }
    }
    spellings
}

fn needs_ordinary_rename(
    spelling: &str,
    module: ModuleId,
    fixed_names: &HashSet<String>,
    earlier_declarations: &HashSet<String>,
    nested_spellings: &HashMap<ModuleId, HashSet<String>>,
    allocated_c_names: &[String],
) -> bool {
    if is_remapped(spelling, NamePosition::FileScope) {
        return true;
    }
    if fixed_names.contains(spelling) {
        return true;
    }
    if earlier_declarations.contains(spelling) {
        return true;
    }
    for (&other_mod, set) in nested_spellings {
        if other_mod != module && set.contains(spelling) {
            return true;
        }
    }
    for existing in allocated_c_names {
        if existing != spelling
            && spelling
                .chars()
                .take(PORTABLE_EXTERNAL_IDENTIFIER_CHARS)
                .eq(existing.chars().take(PORTABLE_EXTERNAL_IDENTIFIER_CHARS))
        {
            return true;
        }
    }
    false
}

fn allocate_nested_name(
    registry: &mut NameRegistry,
    renamed: &mut Vec<(String, NamePosition, String)>,
    spelling: &str,
    module: ModuleId,
    position: NamePosition,
    fixed_declarations: &[(ModuleId, String)],
) {
    if position == NamePosition::BlockScope {
        let matches_fixed_in_other = fixed_declarations
            .iter()
            .any(|(fixed_mod, fixed_name)| *fixed_mod != module && fixed_name == spelling);

        if matches_fixed_in_other {
            if !renamed
                .iter()
                .any(|(s, p, _)| s == spelling && *p == position)
            {
                let generated = registry.allocate(&format!("cytlus_{spelling}"), position);
                renamed.push((spelling.to_string(), position, generated));
            }
            return;
        }
    }

    allocate_source_name(registry, renamed, spelling, position);
}

struct AllocatedNames {
    structs: Vec<(StructId, String)>,
    functions: Vec<(FunctionId, String)>,
}

struct FixedAllocations {
    names: HashSet<String>,
    declarations: Vec<(ModuleId, String)>,
    file_scope_c_names: Vec<String>,
    structs: Vec<(StructId, String)>,
    functions: Vec<(FunctionId, String)>,
}

fn collect_and_allocate_fixed_names(validated: &ValidatedProgram<'_>) -> FixedAllocations {
    let program = validated.program();
    let mut names = HashSet::new();
    let mut declarations = Vec::new();
    let mut file_scope_c_names = Vec::new();
    let mut structs = Vec::new();
    let mut functions = Vec::new();

    for declaration in &program.extern_types {
        let spelling = declaration.name.value.clone();
        names.insert(spelling.clone());
        declarations.push((declaration.module, spelling.clone()));
        if !file_scope_c_names.contains(&spelling) {
            file_scope_c_names.push(spelling);
        }
    }

    for (id, ext) in validated.extern_functions() {
        let spelling = ext.name.value.clone();
        functions.push((id, spelling.clone()));
        names.insert(spelling.clone());
        declarations.push((ext.module, spelling.clone()));
        if !file_scope_c_names.contains(&spelling) {
            file_scope_c_names.push(spelling);
        }
    }

    for (id, func) in validated.defined_functions() {
        if func.export.is_some() {
            let spelling = func.name.value.clone();
            functions.push((id, spelling.clone()));
            names.insert(spelling.clone());
            declarations.push((func.module, spelling.clone()));
            if !file_scope_c_names.contains(&spelling) {
                file_scope_c_names.push(spelling);
            }
        }
    }

    for (s_idx, def) in program.structs.iter().enumerate() {
        if def.repr_c.is_some() {
            let id = validated
                .singleton_struct_id(s_idx)
                .expect("repr(C) struct must have a singleton");
            let spelling = def.name.value.clone();
            structs.push((id, spelling.clone()));
            names.insert(spelling.clone());
            declarations.push((def.module, spelling.clone()));
            if !file_scope_c_names.contains(&spelling) {
                file_scope_c_names.push(spelling);
            }
        }
    }

    FixedAllocations {
        names,
        declarations,
        file_scope_c_names,
        structs,
        functions,
    }
}

fn allocate_ordinary_names(
    validated: &ValidatedProgram<'_>,
    registry: &mut NameRegistry,
    fixed: &mut FixedAllocations,
    nested_spellings: &HashMap<ModuleId, HashSet<String>>,
) {
    let program = validated.program();
    let mut ordinary_decls = Vec::new();
    for (s_idx, def) in program.structs.iter().enumerate() {
        if def.repr_c.is_none() {
            let Some(id) = validated.singleton_struct_id(s_idx) else {
                continue;
            };
            ordinary_decls.push(OrdinaryDecl::Struct {
                id,
                module: def.module,
                spelling: &def.name.value,
                span: def.name.token.span,
            });
        }
    }
    for (id, func) in validated.defined_functions() {
        if func.export.is_none() && !validated.is_instance(id) && !validated.is_impl(id) {
            ordinary_decls.push(OrdinaryDecl::Function {
                id,
                module: func.module,
                spelling: &func.name.value,
                span: func.name.token.span,
            });
        }
    }
    ordinary_decls.sort_by_key(|d| (d.module().0, d.span().start));

    let mut earlier_declarations = HashSet::new();
    for decl in ordinary_decls {
        let spelling = decl.spelling();
        let module = decl.module();
        // root の main は C のエントリポイントなので、他 module の局所名では改名しない。
        let is_entry_main = matches!(
            decl,
            OrdinaryDecl::Function {
                module: ModuleId(0),
                spelling: "main",
                ..
            }
        );
        let c_name = if !is_entry_main
            && needs_ordinary_rename(
                spelling,
                module,
                &fixed.names,
                &earlier_declarations,
                nested_spellings,
                &fixed.file_scope_c_names,
            ) {
            registry.allocate(&format!("cytlus_{spelling}"), NamePosition::FileScope)
        } else {
            spelling.to_string()
        };
        fixed.file_scope_c_names.push(c_name.clone());
        earlier_declarations.insert(spelling.to_string());
        match decl {
            OrdinaryDecl::Function { id, .. } => fixed.functions.push((id, c_name)),
            OrdinaryDecl::Struct { id, .. } => fixed.structs.push((id, c_name)),
        }
    }
}

fn allocate_all_nested_names(
    validated: &ValidatedProgram<'_>,
    registry: &mut NameRegistry,
    renamed: &mut Vec<(String, NamePosition, String)>,
    fixed_declarations: &[(ModuleId, String)],
) {
    for (_, func) in validated.defined_functions() {
        for param in &func.params {
            if let Some(name) = param.binding_name() {
                allocate_nested_name(
                    registry,
                    renamed,
                    &name.value,
                    func.module,
                    NamePosition::BlockScope,
                    fixed_declarations,
                );
            } else {
                let mut idents = Vec::new();
                param.pattern.collect_binding_identifiers(&mut idents);
                for ident in idents {
                    allocate_nested_name(
                        registry,
                        renamed,
                        &ident.value,
                        func.module,
                        NamePosition::BlockScope,
                        fixed_declarations,
                    );
                }
            }
        }
        let mut block_declarations = Vec::new();
        collect_block_declarations(&func.body, &mut block_declarations);
        for decl in block_declarations {
            allocate_nested_name(
                registry,
                renamed,
                decl.spelling,
                func.module,
                decl.position,
                fixed_declarations,
            );
        }
    }

    for (_, ext) in validated.extern_functions() {
        for param in &ext.params {
            if let Some(name) = param.binding_name() {
                allocate_nested_name(
                    registry,
                    renamed,
                    &name.value,
                    ext.module,
                    NamePosition::BlockScope,
                    fixed_declarations,
                );
            }
        }
    }

    for def in &validated.program().structs {
        for field in &def.fields {
            allocate_source_name(
                registry,
                renamed,
                field.name.value.as_str(),
                NamePosition::Member,
            );
        }
    }
}

fn allocate_module_names(
    validated: &ValidatedProgram<'_>,
    registry: &mut NameRegistry,
    renamed: &mut Vec<(String, NamePosition, String)>,
) -> AllocatedNames {
    let mut fixed = collect_and_allocate_fixed_names(validated);
    let module_nested_spellings = collect_module_nested_spellings(validated);
    allocate_ordinary_names(validated, registry, &mut fixed, &module_nested_spellings);
    allocate_all_nested_names(validated, registry, renamed, &fixed.declarations);

    AllocatedNames {
        structs: fixed.structs,
        functions: fixed.functions,
    }
}

fn source_declarations<'a>(validated: &ValidatedProgram<'a>) -> Vec<SourceDeclaration<'a>> {
    let program = validated.program();
    let mut declarations = Vec::new();

    for declaration in &program.extern_types {
        declarations.push(SourceDeclaration {
            spelling: &declaration.name.value,
            position: NamePosition::FileScope,
        });
    }
    for definition in &program.structs {
        declarations.push(SourceDeclaration {
            spelling: &definition.name.value,
            position: NamePosition::FileScope,
        });
        declarations.extend(definition.fields.iter().map(|field| SourceDeclaration {
            spelling: field.name.value.as_str(),
            position: NamePosition::Member,
        }));
    }
    for (id, function) in validated.defined_functions() {
        if !validated.is_instance(id) && !validated.is_impl(id) {
            declarations.push(SourceDeclaration {
                spelling: &function.name.value,
                position: NamePosition::FileScope,
            });
        }
        for parameter in &function.params {
            if let Some(name) = parameter.binding_name() {
                declarations.push(SourceDeclaration {
                    spelling: name.value.as_str(),
                    position: NamePosition::BlockScope,
                });
            } else {
                let mut idents = Vec::new();
                parameter.pattern.collect_binding_identifiers(&mut idents);
                for ident in idents {
                    declarations.push(SourceDeclaration {
                        spelling: ident.value.as_str(),
                        position: NamePosition::BlockScope,
                    });
                }
            }
        }
        collect_block_declarations(&function.body, &mut declarations);
    }
    for (_, function) in validated.extern_functions() {
        declarations.push(SourceDeclaration {
            spelling: &function.name.value,
            position: NamePosition::FileScope,
        });
        for parameter in &function.params {
            if let Some(name) = parameter.binding_name() {
                declarations.push(SourceDeclaration {
                    spelling: name.value.as_str(),
                    position: NamePosition::BlockScope,
                });
            } else {
                let mut idents = Vec::new();
                parameter.pattern.collect_binding_identifiers(&mut idents);
                for ident in idents {
                    declarations.push(SourceDeclaration {
                        spelling: ident.value.as_str(),
                        position: NamePosition::BlockScope,
                    });
                }
            }
        }
    }
    for definition in &program.enums {
        declarations.push(SourceDeclaration {
            spelling: &definition.name.value,
            position: NamePosition::FileScope,
        });
        declarations.extend(definition.variants.iter().map(|variant| SourceDeclaration {
            spelling: variant.name.value.as_str(),
            position: NamePosition::Member,
        }));
    }

    declarations
}

fn collect_block_declarations<'a>(
    block: &'a BlockStatement,
    declarations: &mut Vec<SourceDeclaration<'a>>,
) {
    for statement in &block.statements {
        collect_statement_declarations(statement, declarations);
    }
}

fn collect_statement_declarations<'a>(
    statement: &'a Statement,
    declarations: &mut Vec<SourceDeclaration<'a>>,
) {
    match statement {
        Statement::Defer { body, .. } => match body {
            DeferBody::Statement(value) => collect_statement_declarations(value, declarations),
            DeferBody::Block(value) => collect_block_declarations(value, declarations),
        },
        Statement::TupleAssign { value, .. } => {
            collect_expression_declarations(value, declarations)
        }
        Statement::TupleLet { names, value, .. } => {
            for name in names {
                declarations.push(SourceDeclaration {
                    spelling: &name.value,
                    position: NamePosition::BlockScope,
                });
            }
            collect_expression_declarations(value, declarations);
        }
        Statement::PatternLet { pattern, value, .. } => {
            let mut idents = Vec::new();
            pattern.collect_binding_identifiers(&mut idents);
            for ident in idents {
                declarations.push(SourceDeclaration {
                    spelling: &ident.value,
                    position: NamePosition::BlockScope,
                });
            }
            collect_expression_declarations(value, declarations);
        }
        Statement::LetElse {
            pattern,
            value,
            alternative,
            ..
        } => {
            let mut idents = Vec::new();
            pattern.collect_binding_identifiers(&mut idents);
            for ident in idents {
                declarations.push(SourceDeclaration {
                    spelling: &ident.value,
                    position: NamePosition::BlockScope,
                });
            }
            collect_expression_declarations(value, declarations);
            collect_block_declarations(alternative, declarations);
        }
        Statement::Let { name, value, .. } => {
            declarations.push(SourceDeclaration {
                spelling: &name.value,
                position: NamePosition::BlockScope,
            });
            collect_expression_declarations(value, declarations);
        }
        Statement::Return { return_value, .. } => {
            if let Some(value) = return_value {
                collect_expression_declarations(value, declarations);
            }
        }
        Statement::While {
            condition, body, ..
        } => {
            collect_expression_declarations(condition, declarations);
            collect_block_declarations(body, declarations);
        }
        Statement::ForEach {
            binding,
            source,
            body,
            ..
        } => {
            let mut idents = Vec::new();
            binding.collect_binding_identifiers(&mut idents);
            declarations.extend(idents.into_iter().map(|ident| SourceDeclaration {
                spelling: &ident.value,
                position: NamePosition::BlockScope,
            }));
            for expression in source.expressions() {
                collect_expression_declarations(expression, declarations);
            }
            collect_block_declarations(body, declarations);
        }
        Statement::For {
            initializer,
            condition,
            update,
            body,
            ..
        } => {
            if let Some(value) = initializer {
                collect_statement_declarations(value, declarations);
            }
            if let Some(value) = condition {
                collect_expression_declarations(value, declarations);
            }
            if let Some(value) = update {
                collect_expression_declarations(value, declarations);
            }
            collect_block_declarations(body, declarations);
        }
        Statement::Expression { expression, .. } => {
            collect_expression_declarations(expression, declarations);
        }
        Statement::BorrowText {
            name,
            failure_name,
            source,
            success,
            failure,
            ..
        } => {
            for name in std::iter::once(name).chain(failure_name) {
                declarations.push(SourceDeclaration {
                    spelling: &name.value,
                    position: NamePosition::BlockScope,
                });
            }
            for value in source.expressions() {
                collect_expression_declarations(value, declarations);
            }
            collect_block_declarations(success, declarations);
            collect_block_declarations(failure, declarations);
        }
        Statement::Match {
            scrutinee, arms, ..
        } => {
            collect_expression_declarations(scrutinee, declarations);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_expression_declarations(guard, declarations);
                }
                collect_block_declarations(&arm.body, declarations);
            }
        }
        Statement::Break { .. } | Statement::Continue { .. } => {}
    }
}

fn collect_expression_declarations<'a>(
    expression: &'a Expression,
    declarations: &mut Vec<SourceDeclaration<'a>>,
) {
    match expression {
        Expression::ValueIf {
            condition,
            consequence,
            alternative,
            ..
        } => {
            collect_expression_declarations(condition, declarations);
            collect_expression_declarations(consequence, declarations);
            collect_expression_declarations(alternative, declarations);
        }
        Expression::LetIn {
            name, value, body, ..
        } => {
            declarations.push(SourceDeclaration {
                spelling: &name.value,
                position: NamePosition::BlockScope,
            });
            collect_expression_declarations(value, declarations);
            collect_expression_declarations(body, declarations);
        }
        Expression::FunctionLiteral { params, body, .. } => {
            declarations.extend(params.iter().filter_map(|p| p.binding_name()).map(|name| {
                SourceDeclaration {
                    spelling: &name.value,
                    position: NamePosition::BlockScope,
                }
            }));
            collect_block_declarations(body, declarations);
        }
        Expression::Constructor { arguments, .. } => {
            for argument in arguments {
                collect_expression_declarations(argument, declarations);
            }
        }
        Expression::QualifiedName { .. }
        | Expression::TraitFunction { .. }
        | Expression::AssociatedFunction { .. }
        | Expression::Identifier(_)
        | Expression::IntegerLiteral { .. }
        | Expression::FloatLiteral { .. }
        | Expression::UnitLiteral { .. }
        | Expression::Boolean { .. }
        | Expression::StringLiteral { .. }
        | Expression::CharLiteral { .. } => {}
        Expression::ReferenceArgument { place, .. } => {
            collect_expression_declarations(place, declarations)
        }
        Expression::Prefix { right, .. } => {
            collect_expression_declarations(right.innermost_prefix_operand(), declarations)
        }
        Expression::Infix { left, right, .. } => {
            let mut pending = vec![right.as_ref(), left.as_ref()];
            while let Some(expression) = pending.pop() {
                if let Expression::Infix { left, right, .. } = expression {
                    pending.push(right);
                    pending.push(left);
                } else {
                    collect_expression_declarations(expression, declarations);
                }
            }
        }
        Expression::Assign {
            left, value: right, ..
        }
        | Expression::CompoundAssign { left, right, .. } => {
            collect_expression_declarations(left, declarations);
            collect_expression_declarations(right, declarations);
        }
        Expression::If {
            condition,
            consequence,
            alternative,
            ..
        } => {
            collect_expression_declarations(condition, declarations);
            collect_block_declarations(consequence, declarations);
            if let Some(alternative) = alternative {
                collect_block_declarations(alternative, declarations);
            }
        }
        Expression::Call {
            function,
            arguments,
            ..
        }
        | Expression::MethodCall {
            receiver: function,
            arguments,
            ..
        } => {
            collect_expression_declarations(function, declarations);
            for argument in arguments {
                collect_expression_declarations(argument, declarations);
            }
        }
        Expression::MemberAccess { object, .. } => {
            collect_expression_declarations(object, declarations)
        }
        Expression::ArrayLiteral { elements, .. } | Expression::TupleLiteral { elements, .. } => {
            for element in elements {
                collect_expression_declarations(element, declarations);
            }
        }
        Expression::IndexAccess { array, index, .. } => {
            collect_expression_declarations(array, declarations);
            collect_expression_declarations(index, declarations);
        }
        Expression::SliceAccess {
            array, start, end, ..
        } => {
            collect_expression_declarations(array, declarations);
            collect_expression_declarations(start, declarations);
            collect_expression_declarations(end, declarations);
        }
        Expression::StructLiteral { fields, .. } => {
            for (_, value) in fields {
                collect_expression_declarations(value, declarations);
            }
        }
        Expression::Cast { operand, .. } | Expression::Propagate { operand, .. } => {
            collect_expression_declarations(operand, declarations)
        }
        Expression::Match {
            scrutinee, arms, ..
        } => {
            collect_expression_declarations(scrutinee, declarations);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_expression_declarations(guard, declarations);
                }
                collect_expression_declarations(&arm.body, declarations);
            }
        }
    }
}

pub(crate) fn integer_name(ty: &ResolvedType) -> String {
    match ty {
        ResolvedType::Int { width, signed } => {
            let bits = width.bits();
            format!("{}{bits}", if *signed { 'i' } else { 'u' })
        }
        ResolvedType::CInt(kind) => kind.cytlus_name().to_string(),
        ResolvedType::Char => "char".to_string(),
        _ => unreachable!("a cast plan holds only integer, C integer or char types"),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CNames, CTempType, NameRegistry, PORTABLE_INTERNAL_IDENTIFIER_CHARS, checked_op_name,
        ordered_unique_bitwise_plans, ordered_unique_wrapping_plans, source_declarations,
        wrapping_op_name,
    };
    use crate::creserved::{NamePosition, TYPEDEFS, classify_rejected, is_remapped};
    use crate::diagnostic::Span;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::types::{
        BitwiseOp, BitwisePlan, CheckedOp, EvaluationTempKind, EvaluationTempRequest, FloatWidth,
        FunctionId, IntWidth, ResolvedType, StructId, TempKey, TempRole, WrappingOp, WrappingPlan,
    };
    use crate::validated::validate_program;

    #[test]
    fn io_names_follow_kept_leaves_and_stay_out_of_export_headers() {
        let mut sources = crate::modules::InMemoryModuleSource::new();
        sources.add_file(
            "main.cyt",
            r#"import io;
            fn cytlus_io_flush() {}
            fn close() {}
            #[export] fn show() { cytlus_io_flush(); close(); io.print(42); io.flush(); }
        "#,
        );
        let loaded = crate::modules::load_program_with_test_io(
            "main.cyt",
            &sources,
            crate::TargetProfile::Hosted,
            include_str!("stdlib/io.cyt"),
        )
        .unwrap();
        let checked =
            crate::ast::Import::resolve(&loaded.program.imports, crate::ast::ModuleId(0), "std")
                .map(
                    |standard_module| crate::checked_operations::CheckedOperations {
                        standard_module,
                        helper_module: None,
                    },
                );
        let validated = crate::analyze_program_with_sources(
            &loaded.program,
            checked,
            None,
            Some(&loaded.sources),
            None,
        )
        .unwrap();
        let names = CNames::build(&validated);
        assert_eq!(
            names.io,
            super::io::IoNames {
                flush: Some("cytlus_io_flush_0".into()),
                write_bytes: Some("cytlus_io_write_bytes".into()),
                write_signed: Some("cytlus_io_write_signed".into()),
                ..Default::default()
            }
        );
        for (id, function) in validated.defined_functions() {
            if function.name.value == "close" || function.name.value == "cytlus_io_flush" {
                assert_ne!(names.function_c_name(id), "close");
                assert_ne!(
                    names.function_c_name(id),
                    names.io.flush.as_deref().unwrap()
                );
            }
        }
        assert_eq!(
            names.io.headers(),
            [
                "#ifdef _WIN32",
                "#include <limits.h>",
                "#include <io.h>",
                "#include <fcntl.h>",
                "#endif"
            ]
        );
        let generator = crate::CodeGenerator::new(&validated);
        let mut plain = crate::modules::InMemoryModuleSource::new();
        plain.add_file("main.cyt", "#[export] fn show() {}");
        let baseline =
            crate::compile_program_with_header("main.cyt", &plain, crate::TargetProfile::Hosted)
                .unwrap();
        assert!(baseline.header.contains("void show(void);"));
        assert_eq!(generator.generate_export_header(), baseline.header);
    }

    #[test]
    fn io_flush_alone_does_not_allocate_writer_dependencies() {
        let mut registry = NameRegistry::seed([], 63);
        let mut needs = crate::reachability::IoRuntimeNeeds::default();
        assert_eq!(
            super::io::IoNames::allocate(needs, &mut registry),
            Default::default()
        );
        needs.flush = true;
        let names = super::io::IoNames::allocate(needs, &mut registry);
        assert_eq!(
            names,
            super::io::IoNames {
                flush: Some("cytlus_io_flush".into()),
                ..Default::default()
            }
        );
        assert!(names.headers().is_empty());
    }

    #[test]
    fn indexed_sites_preserve_record_order_and_exact_containment() {
        let sites = super::SitesBySpan::new([
            (Span::new(40, 50), "late"),
            (Span::new(12, 18), "inner"),
            (Span::new(10, 20), "outer"),
            (Span::new(12, 18), "duplicate"),
            (Span::new(19, 21), "crossing"),
            (Span::new(20, 20), "empty"),
        ]);
        let values = |extent| {
            sites
                .within(extent)
                .map(|(_, value)| *value)
                .collect::<Vec<_>>()
        };
        assert_eq!(values(Span::new(40, 50)), ["late"]);
        assert_eq!(
            values(Span::new(10, 20)),
            ["inner", "outer", "duplicate", "empty"]
        );
        assert_eq!(values(Span::new(12, 18)), ["inner", "duplicate"]);
        assert_eq!(values(Span::new(20, 20)), ["empty"]);
        assert!(values(Span::new(21, 39)).is_empty());
        assert!(values(Span::new(51, 60)).is_empty());
        assert!(
            super::SitesBySpan::<()>::new([])
                .within(Span::new(0, 0))
                .next()
                .is_none()
        );
    }

    #[test]
    fn resumed_name_allocation_keeps_the_first_available_suffix() {
        let mut registry = NameRegistry::seed(
            ["cytlus_return_0", "cytlus_return_2", "cytlus_return_7"],
            PORTABLE_INTERNAL_IDENTIFIER_CHARS,
        );
        let mut attempt = None;
        for expected in [
            "cytlus_return",
            "cytlus_return_1",
            "cytlus_return_3",
            "cytlus_return_4",
            "cytlus_return_5",
            "cytlus_return_6",
            "cytlus_return_8",
        ] {
            assert_eq!(
                registry.allocate_with_attempt(
                    "cytlus_return",
                    NamePosition::BlockScope,
                    &mut attempt,
                ),
                expected
            );
        }
        assert_eq!(
            registry.allocate("cytlus_return", NamePosition::BlockScope),
            "cytlus_return_9"
        );
    }

    fn registry_for(source: &str) -> NameRegistry {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).unwrap();
        let declarations = source_declarations(&validated);
        NameRegistry::seed(
            declarations.iter().map(|declaration| declaration.spelling),
            if program.extern_functions.is_empty() {
                PORTABLE_INTERNAL_IDENTIFIER_CHARS
            } else {
                crate::creserved::PORTABLE_EXTERNAL_IDENTIFIER_CHARS
            },
        )
    }

    fn with_names(source: &str, check: impl FnOnce(&CNames)) {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).expect("test source must validate");
        let names = CNames::build(&validated);
        check(&names);
    }

    #[test]
    fn impl_functions_use_distinct_c_names_in_both_module_modes() {
        let source = "
            trait A_B { fn score(); }
            trait A { fn score(); fn other_score(); }
            struct C {}
            struct B_C {}
            impl A_B for C { fn score() {} }
            impl A for B_C { fn score() {} fn other_score() {} }
            fn cytlus_impl_fn_1() {}
        ";
        for imports in ["", "import support;"] {
            let mut modules = crate::modules::InMemoryModuleSource::new();
            modules.add_file("root.cyt", format!("{imports}{source}"));
            modules.add_file("support.cyt", "");
            let loaded = crate::modules::load_program("root.cyt", &modules).unwrap();
            let validated = validate_program(&loaded.program).unwrap();
            let names = CNames::build(&validated);
            let impl_names = [0, 1, 2].map(|id| names.function_c_name(FunctionId(id)));
            for name in impl_names {
                assert!(name.starts_with("cytlus_impl_fn_"), "{name}");
            }
            let all_names: std::collections::HashSet<_> = impl_names
                .into_iter()
                .chain([names.function_c_name(FunctionId(3))])
                .collect();
            assert_eq!(all_names.len(), 4, "{all_names:?}");
        }
    }

    #[test]
    fn bounds_helpers_are_absent_without_runtime_array_sites() {
        for source in [
            "fn f() {}",
            "fn f(a: [i32; 3]) -> i32 { return a[0] + a[2u64]; }",
            "fn f(s: str, i: i64, j: u64) { s[i]; s[j]; }",
        ] {
            with_names(source, |names| {
                assert_eq!(names.index_signed(), None);
                assert_eq!(names.index_unsigned(), None);
            });
        }
    }

    #[test]
    fn bounds_helpers_are_allocated_only_for_each_runtime_sign() {
        for ty in ["i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64"] {
            let source = format!("fn f(a: [i32; 3], i: {ty}) -> i32 {{ return a[i]; }}");
            with_names(&source, |names| {
                assert_eq!(
                    names.index_signed(),
                    ty.starts_with('i').then_some("cytlus_index_i64")
                );
                assert_eq!(
                    names.index_unsigned(),
                    ty.starts_with('u').then_some("cytlus_index_u64")
                );
            });
        }
        with_names(
            "fn f(a: [i32; 3], i: i64, j: u64) { a[i]; a[j]; a[i]; }",
            |names| {
                assert_eq!(names.index_signed(), Some("cytlus_index_i64"));
                assert_eq!(names.index_unsigned(), Some("cytlus_index_u64"));
            },
        );
    }

    #[test]
    fn bounds_helper_names_respect_occupied_names() {
        with_names(
            "fn f(a: [i32; 3], cytlus_index_i64: i64, cytlus_index_u64: u64) {
                a[cytlus_index_i64]; a[cytlus_index_u64];
            }",
            |names| {
                assert_eq!(names.index_signed(), Some("cytlus_index_i64_0"));
                assert_eq!(names.index_unsigned(), Some("cytlus_index_u64_0"));
            },
        );
    }

    #[test]
    fn bounds_helper_names_do_not_depend_on_module_reachability() {
        for ty in ["i64", "u64"] {
            for kept in [false, true] {
                let mut sources = crate::modules::InMemoryModuleSource::new();
                sources.add_file(
                    "root.cyt",
                    if kept {
                        "import library; fn main() -> i32 { return library.hidden([1, 2, 3], 0); }"
                    } else {
                        "import library; fn main() -> i32 { return 0; }"
                    },
                );
                sources.add_file(
                    "library.cyt",
                    format!("pub fn hidden(a: [i32; 3], i: {ty}) -> i32 {{ return a[i]; }}"),
                );
                let loaded = crate::modules::load_program("root.cyt", &sources).unwrap();
                let validated = validate_program(&loaded.program).unwrap();
                let keep = crate::reachability::KeepSet::compute(&validated);
                assert_eq!(validated.bounds_sites().len(), 1);
                assert_eq!(keep.keeps_site(validated.bounds_sites()[0].0), kept);
                let names = CNames::build(&validated);
                assert_eq!(
                    names.index_signed(),
                    (ty == "i64").then_some("cytlus_index_i64")
                );
                assert_eq!(
                    names.index_unsigned(),
                    (ty == "u64").then_some("cytlus_index_u64")
                );
            }
        }
    }

    #[test]
    fn root_main_keeps_its_c_name_despite_module_nested_names() {
        let mut sources = crate::modules::InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import a; fn main() -> i32 { return a.echo(0); }",
        );
        sources.add_file(
            "a.cyt",
            concat!(
                "pub fn echo(main: i32) -> i32 { return main; }\n",
                "pub fn local() -> i32 { let main = 1; return main; }\n",
                "pub struct Item { main: i32 }\n",
            ),
        );
        let loaded = crate::modules::load_program("root.cyt", &sources).expect("load");
        let validated = validate_program(&loaded.program).expect("test source must validate");
        let names = CNames::build(&validated);

        assert_eq!(names.function_c_name(FunctionId(0)), "main");
        assert_eq!(names.c_name("main", NamePosition::BlockScope), "main");
        assert_eq!(names.c_name("main", NamePosition::Member), "main");
    }

    #[test]
    fn module_struct_named_main_is_renamed_after_root_main() {
        let mut sources = crate::modules::InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import a; fn main() -> i32 { return 0; }");
        sources.add_file("a.cyt", "pub struct main { value: i32 }");
        let loaded = crate::modules::load_program("root.cyt", &sources).expect("load");
        let validated = validate_program(&loaded.program).expect("test source must validate");
        let names = CNames::build(&validated);

        assert_eq!(names.function_c_name(FunctionId(0)), "main");
        assert_eq!(names.struct_c_name(StructId(0)), "cytlus_main");
    }

    /// `needle` の最初の出現位置を、意味解析が記録した位置と同じ規約（バイトオフセット）で返します。
    fn at(source: &str, needle: &str) -> Span {
        let start = source
            .find(needle)
            .expect("needle must appear in the source");
        Span::new(start, start + needle.len())
    }

    fn at_nth(source: &str, needle: &str, occurrence: usize) -> Span {
        let start = source
            .match_indices(needle)
            .nth(occurrence)
            .map(|(start, _)| start)
            .expect("requested needle occurrence must appear in the source");
        Span::new(start, start + needle.len())
    }

    #[test]
    fn evaluation_requests_receive_distinct_role_aware_names() {
        let source = concat!(
            "struct P { row: [i32; 2] } ",
            "fn make() -> P { return P { row: [1, 2] }; } ",
            "fn take(x: [i32; 2], y: [i32; 2]) {} ",
            "fn f() { take(make().row, make().row); }",
        );
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        let validated = validate_program(&program).expect("test source must validate");
        let names = CNames::build(&validated);
        let requests = validated.evaluation_temp_requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.key.owner, at(source, "make().row"));
        assert_eq!(request.key.role, TempRole::OperandValue);
        assert_eq!(request.ty, pair_type());
        let captured = names.temp_for(request.key);
        let backing = names.temp_at(request.key.owner);
        assert_ne!(
            captured, backing,
            "array capture must not overwrite its struct backing"
        );
        assert_eq!(
            names.evaluation_temps_of(program.functions.last().unwrap().name.token.span),
            &[(captured.to_string(), CTempType::Value(pair_type()))]
        );
        assert!(
            names
                .temps_of(program.functions.last().unwrap().name.token.span)
                .iter()
                .any(|(name, ty)| {
                    name == backing && *ty == CTempType::Value(ResolvedType::Struct(StructId(0)))
                })
        );
        assert_eq!(
            backing,
            names.temp_for(TempKey {
                owner: request.key.owner,
                role: TempRole::Legacy,
                ordinal: 0,
            })
        );
    }

    fn evaluation_names(source: &str) -> (CNames, Vec<EvaluationTempRequest>) {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated = validate_program(&program).expect("test source must validate");
        evaluation_names_from(&program, &validated)
    }

    fn evaluation_names_for_match(source: &str) -> (CNames, Vec<EvaluationTempRequest>) {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let validated =
            crate::validated::validate_program(&program).expect("test source must validate");
        evaluation_names_from(&program, &validated)
    }

    fn evaluation_names_from(
        program: &crate::ast::Program,
        validated: &crate::validated::ValidatedProgram<'_>,
    ) -> (CNames, Vec<EvaluationTempRequest>) {
        let names = CNames::build(validated);
        let requests = validated.evaluation_temp_requests().to_vec();

        // 全要求は所有関数の型付き宣言をちょうど1つ指し、全宣言に利用元がある。
        let mut declared_names = std::collections::HashSet::new();
        for function in &program.functions {
            let function_span = function.name.token.span;
            let owned: Vec<_> = requests
                .iter()
                .filter(|request| {
                    super::span_within(super::function_extent(function), request.key.owner)
                })
                .collect();
            for request in &owned {
                let ty = match request.kind {
                    EvaluationTempKind::Value => CTempType::Value(request.ty.clone()),
                    EvaluationTempKind::PlacePointer => CTempType::PlacePointer(request.ty.clone()),
                    EvaluationTempKind::ReadOnlyPlacePointer => {
                        CTempType::ReadOnlyPlacePointer(request.ty.clone())
                    }
                };
                let matching: Vec<_> = names
                    .evaluation_temps_of(function_span)
                    .iter()
                    .filter(|(name, _)| name == names.temp_for(request.key))
                    .collect();
                assert_eq!(matching.len(), 1, "{request:?}");
                assert_eq!(matching[0].1, ty);
            }
            for (name, _) in names.evaluation_temps_of(function_span) {
                assert!(
                    owned
                        .iter()
                        .any(|request| names.temp_for(request.key) == name)
                );
                assert!(declared_names.insert(name.clone()));
            }
            for (name, _) in names.temps_of(function_span) {
                assert!(declared_names.insert(name.clone()));
            }
        }
        (names, requests)
    }

    fn key_at(source: &str, needle: &str, role: TempRole) -> TempKey {
        TempKey {
            owner: at(source, needle),
            role,
            ordinal: 0,
        }
    }

    fn u64_type() -> ResolvedType {
        ResolvedType::Int {
            width: IntWidth::W64,
            signed: false,
        }
    }

    fn i32_type() -> ResolvedType {
        ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        }
    }

    #[test]
    fn evaluation_aggregate_and_operand_roles_share_a_span_but_not_a_live_slot() {
        let source = concat!(
            "struct P { a: i32, b: i32 } ",
            "fn a() -> i32 { return 1; } ",
            "fn make() -> P { return P { a: 1, b: 2 }; } ",
            "fn take(x: P, y: P) {} ",
            "fn host() { take(P { a: a(), b: a() }, make()); }",
        );
        let (names, requests) = evaluation_names(source);
        let aggregate = key_at(source, "P { a: a(), b: a() }", TempRole::AggregateValue);
        let operand = TempKey {
            role: TempRole::OperandValue,
            ..aggregate
        };
        assert_eq!(requests.len(), 2);
        assert_ne!(names.temp_for(aggregate), names.temp_for(operand));
        assert_eq!(names.evaluation_temps_of(at(source, "host")).len(), 2);
        assert!(
            names
                .evaluation_temps_of(at(source, "host"))
                .iter()
                .all(|(_, ty)| { *ty == CTempType::Value(ResolvedType::Struct(StructId(0))) })
        );
    }

    #[test]
    fn evaluation_index_and_operand_roles_do_not_alias_at_the_same_span() {
        let source = concat!(
            "fn i() -> i32 { return 0; } ",
            "fn take(a: i32, b: i32) {} ",
            "fn host(m: [[i32; 2]; 2]) { take(m[i()][i()], i()); }",
        );
        let (names, requests) = evaluation_names(source);
        let access = key_at(source, "m[i()][i()]", TempRole::AccessIndex);
        let operand = TempKey {
            role: TempRole::OperandValue,
            ..access
        };
        assert_eq!(requests.len(), 2);
        assert_ne!(names.temp_for(access), names.temp_for(operand));
        assert_eq!(names.evaluation_temps_of(at(source, "host")).len(), 2);
    }

    #[test]
    fn evaluation_equal_types_can_share_slots_across_roles_in_different_complete_expressions() {
        let source = concat!(
            // 境界検査を通した添字の退避は u64 なので、同じ型の比較と枠を共有させるため u64 で書く
            "struct P { a: u64, b: u64 } fn a() -> u64 { return 0; } ",
            "fn make() -> P { return P { a: 1, b: 2 }; } fn take(x: P, y: P) {} ",
            "fn host(m: [[i32; 2]; 2]) -> i32 { let compared = a() < a(); ",
            "let aggregate: P = P { a: a(), b: a() }; take(make(), make()); return m[a()][a()]; }",
        );
        let (names, requests) = evaluation_names(source);
        assert_eq!(requests.len(), 4);
        let request_with_role = |role| {
            requests
                .iter()
                .find(|request| request.key.role == role)
                .unwrap()
        };
        let index = request_with_role(TempRole::AccessIndex);
        let aggregate = request_with_role(TempRole::AggregateValue);
        for request in requests
            .iter()
            .filter(|request| request.key.role == TempRole::OperandValue)
        {
            let matching = if request.ty == u64_type() {
                index
            } else {
                aggregate
            };
            assert_eq!(names.temp_for(request.key), names.temp_for(matching.key));
        }
        assert_eq!(names.evaluation_temps_of(at(source, "host")).len(), 2);
    }

    #[test]
    fn evaluation_nested_captures_keep_outer_values_live_and_reuse_only_after_the_expression() {
        let source = concat!(
            "fn a() -> i32 { return 0; } ",
            "fn join(x: i32, y: i32) -> i32 { return x; } ",
            "fn host() -> i32 { ",
            "let x = join(a(), join(a(), a())); ",
            "return join(a(), join(a(), a())); }",
        );
        let (names, requests) = evaluation_names(source);
        assert_eq!(requests.len(), 4);
        let slots: Vec<_> = requests
            .iter()
            .map(|request| names.temp_for(request.key))
            .collect();
        assert_ne!(
            slots[0], slots[1],
            "outer capture remains live during inner call"
        );
        assert_eq!(slots[0], slots[2]);
        assert_eq!(slots[1], slots[3]);
        assert_eq!(names.evaluation_temps_of(at(source, "host")).len(), 2);
    }

    #[test]
    fn evaluation_conditions_branches_returns_and_loop_bodies_are_separate_complete_expressions() {
        let source = concat!(
            "fn a() -> i32 { return 0; } ",
            "fn pair(x: i32, y: i32) -> bool { return x < y; } ",
            "fn host() -> bool { ",
            "let first = pair(a(), a()); pair(a(), a()); ",
            "if pair(a(), a()) { let yes = pair(a(), a()); } ",
            "else if pair(a(), a()) { let no = pair(a(), a()); } ",
            "while pair(a(), a()) { pair(a(), a()); return pair(a(), a()); } ",
            "return pair(a(), a()); }",
        );
        let (names, requests) = evaluation_names(source);
        assert_eq!(requests.len(), 10);
        let slots = names.evaluation_temps_of(at(source, "host"));
        assert_eq!(slots.len(), 1);
        assert!(
            requests
                .iter()
                .all(|request| names.temp_for(request.key) == slots[0].0)
        );
    }

    #[test]
    fn evaluation_short_circuit_siblings_keep_distinct_slots_in_one_complete_expression() {
        let source = concat!(
            "fn a() -> i32 { return 0; } ",
            "fn host() -> bool { return a() < a() && a() < a() || a() < a(); }",
        );
        let (names, requests) = evaluation_names(source);
        assert_eq!(requests.len(), 3);
        assert_eq!(names.evaluation_temps_of(at(source, "host")).len(), 3);
        let distinct: std::collections::HashSet<_> = requests
            .iter()
            .map(|request| names.temp_for(request.key))
            .collect();
        assert_eq!(distinct.len(), 3);
    }

    #[test]
    fn evaluation_slots_are_function_local_even_for_recursive_calls() {
        let source = concat!(
            "fn a() -> i32 { return 0; } ",
            "fn recur(n: i32) -> i32 { if n == 0 { return 0; } return choose(a(), recur(n - 1)); } ",
            "fn other() -> i32 { return choose(a(), a()); } ",
            "fn choose(x: i32, y: i32) -> i32 { return x; }",
        );
        let (names, requests) = evaluation_names(source);
        assert_eq!(requests.len(), 2);
        let recursive = names.evaluation_temps_of(at(source, "recur"));
        let other = names.evaluation_temps_of(at(source, "other"));
        assert_eq!(recursive.len(), 1);
        assert_eq!(other.len(), 1);
        assert_ne!(recursive[0].0, other[0].0);
        assert!(
            names
                .evaluation_temps_of(at_nth(source, "choose", 2))
                .is_empty()
        );
        assert!(names.evaluation_temps_of(at(source, "a")).is_empty());
        assert!(std::panic::catch_unwind(|| names.evaluation_temps_of(Span::new(0, 2))).is_err());
    }

    #[test]
    fn evaluation_value_and_place_pointer_types_remain_separate_across_expressions() {
        let source = concat!(
            "fn i() -> i32 { return 0; } ",
            "fn host() -> i32 { let mut m: [[i32; 2]; 2] = [[1, 2], [3, 4]]; ",
            "m[i()][i()] = i(); m[i()][i()] = i(); ",
            "return m[i()][i()]; }",
        );
        let (names, requests) = evaluation_names(source);
        let slots = names.evaluation_temps_of(at(source, "host"));
        assert_eq!(requests.len(), 5);
        assert_eq!(slots.len(), 3);
        assert!(
            slots
                .iter()
                .any(|(_, ty)| *ty == CTempType::PlacePointer(pair_type()))
        );
        assert!(
            slots
                .iter()
                .any(|(_, ty)| *ty == CTempType::PlacePointer(i32_type()))
        );
        assert!(
            slots
                .iter()
                .any(|(_, ty)| *ty == CTempType::Value(u64_type()))
        );
        for role in [TempRole::PlaceAnchor, TempRole::AccessIndex] {
            let keys: Vec<_> = requests
                .iter()
                .filter(|request| request.key.role == role)
                .collect();
            if role == TempRole::PlaceAnchor {
                assert_eq!(keys.len(), 4);
                for ty in [pair_type(), i32_type()] {
                    let same_type: Vec<_> =
                        keys.iter().filter(|request| request.ty == ty).collect();
                    assert_eq!(
                        names.temp_for(same_type[0].key),
                        names.temp_for(same_type[1].key)
                    );
                }
            } else {
                assert_eq!(keys.len(), 1);
            }
        }
    }

    #[test]
    fn evaluation_scalar_aggregate_width_and_sign_types_have_distinct_declarations() {
        let source = concat!(
            "struct P { n: i32 } struct Q { n: i32 } ",
            "fn b() -> bool { return true; } fn s() -> i32 { return 0; } ",
            "fn u() -> u32 { return 0; } fn small() -> i8 { return 0; } ",
            "fn single() -> f32 { return 0.0; } fn doublev() -> f64 { return 0.0; } ",
            "fn p() -> P { return P { n: 0 }; } fn q() -> Q { return Q { n: 0 }; } ",
            "fn row() -> [i32; 2] { return [0, 1]; } ",
            "fn takep(x: P, y: P) {} fn takeq(x: Q, y: Q) {} ",
            "fn taker(x: [i32; 2], y: [i32; 2]) {} ",
            "fn host() { b() == b(); s() < s(); u() < u(); small() < small(); ",
            "single() < single(); doublev() < doublev(); takep(p(), p()); takeq(q(), q()); taker(row(), row()); }",
        );
        let (names, requests) = evaluation_names(source);
        let slots = names.evaluation_temps_of(at(source, "host"));
        assert_eq!(requests.len(), 9);
        assert_eq!(slots.len(), 9);
        for ty in [
            ResolvedType::Bool,
            i32_type(),
            ResolvedType::Int {
                width: IntWidth::W32,
                signed: false,
            },
            ResolvedType::Int {
                width: IntWidth::W8,
                signed: true,
            },
            ResolvedType::Float(FloatWidth::F32),
            ResolvedType::Float(FloatWidth::F64),
            ResolvedType::Struct(StructId(0)),
            ResolvedType::Struct(StructId(1)),
            pair_type(),
        ] {
            assert_eq!(
                slots
                    .iter()
                    .filter(|(_, actual)| *actual == CTempType::Value(ty.clone()))
                    .count(),
                1
            );
        }
    }

    #[test]
    fn evaluation_legacy_backings_literals_anchors_and_arithmetic_keep_their_names() {
        let source = concat!(
            "struct P { row: [i32; 2] } ",
            "fn i() -> i32 { return 0; } fn make() -> P { return P { row: [1, 2] }; } ",
            "fn host(a: i32, b: i32, x: f64, y: f64) -> [i32; 2] { ",
            "let plus = a + b; let bits = a & b; let quotient = x / y; ",
            "let backing = make().row; let mut grid: [[i32; 2]; 2] = [[1, 2], [3, 4]]; ",
            "grid[i()] = [i(), i()]; return [i(), i()]; }",
        );
        let (names, requests) = evaluation_names(source);
        assert!(
            requests.is_empty(),
            "ordered literals reuse Legacy construction storage"
        );
        let function = at(source, "host");
        for needle in [
            "a + b",
            "a & b",
            "x / y",
            "make().row",
            "grid[i()]",
            "[i(), i()]",
        ] {
            let key = key_at(source, needle, TempRole::Legacy);
            assert_eq!(names.temp_for(key), names.temp_at(key.owner));
            assert_eq!(
                names
                    .temps_of(function)
                    .iter()
                    .filter(|(name, _)| name == names.temp_for(key))
                    .count(),
                1
            );
        }
        for (needle, name) in [
            ("a + b", "cytlus_temp0"),
            ("a & b", "cytlus_temp1"),
            ("x / y", "cytlus_temp2"),
        ] {
            assert_eq!(names.temp_at(at(source, needle)), name);
        }
        assert!(
            std::panic::catch_unwind(|| names.temp_for(TempKey {
                owner: at(source, "a + b"),
                role: TempRole::Legacy,
                ordinal: 1,
            }))
            .is_err(),
            "unknown Legacy ordinals must not fall back to the span"
        );
    }

    #[test]
    fn evaluation_new_slots_are_allocated_after_all_legacy_slots_and_avoid_source_collisions() {
        let source = concat!(
            "fn a() -> i32 { return 0; } ",
            "fn first(cytlus_temp1: i32, cytlus_temp1_0: i32) -> bool { return a() < a(); } ",
            "fn later(x: i32, y: i32) -> i32 { return x + y; }",
        );
        let (names, requests) = evaluation_names(source);
        let (again, _) = evaluation_names(source);
        assert_eq!(requests.len(), 1);
        assert_eq!(names.temp_at(at(source, "x + y")), "cytlus_temp0");
        assert_eq!(names.temp_for(requests[0].key), "cytlus_temp1_1");
        assert_eq!(names.temp_sites, again.temp_sites);
        assert_eq!(
            names.evaluation_temps_of_function,
            again.evaluation_temps_of_function
        );
        for (_, name) in &names.temp_sites {
            assert!(name.chars().count() <= PORTABLE_INTERNAL_IDENTIFIER_CHARS);
        }
    }

    #[test]
    fn evaluation_many_statements_bound_additional_storage_by_peak_full_expression_need() {
        let mut source = String::from("fn a() -> i32 { return 0; } fn host() { ");
        for index in 0..70 {
            source.push_str(&format!("let value{index} = a() < a(); "));
        }
        source.push('}');
        let (names, requests) = evaluation_names(&source);
        assert_eq!(requests.len(), 70);
        let slots = names.evaluation_temps_of(at(&source, "host"));
        assert_eq!(slots.len(), 1);
        assert!(slots[0].0.chars().count() <= PORTABLE_INTERNAL_IDENTIFIER_CHARS);
    }

    #[test]
    fn evaluation_many_live_captures_keep_separate_portable_names() {
        let parameters = (0..71)
            .map(|index| format!("x{index}: i32"))
            .collect::<Vec<_>>()
            .join(", ");
        let arguments = vec!["a()"; 71].join(", ");
        let source = format!(
            "fn a() -> i32 {{ return 0; }} fn take({parameters}) {{}} fn host() {{ take({arguments}); }}"
        );
        let (names, requests) = evaluation_names(&source);
        let slots = names.evaluation_temps_of(at(&source, "host"));
        assert_eq!(requests.len(), 70);
        assert_eq!(slots.len(), 70);
        assert_eq!(slots[0].0, "cytlus_temp0");
        assert_eq!(slots[69].0, "cytlus_temp69");
        assert!(
            slots
                .iter()
                .all(|(name, _)| name.chars().count() <= PORTABLE_INTERNAL_IDENTIFIER_CHARS)
        );
    }

    // 合成した要求を直接渡し、上流plannerに依存せず命名層の不変条件を検査する。
    fn allocate_requests(
        source: &str,
        requests: &[EvaluationTempRequest],
    ) -> super::EvaluationTempNames {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let validated = validate_program(&program).unwrap();
        super::allocate_evaluation_temps(
            validated.defined_functions(),
            requests.iter().map(|request| (FunctionId(0), request)),
            &mut registry_for(source),
            &mut 0,
        )
    }

    fn request(key: TempKey, ty: ResolvedType, kind: EvaluationTempKind) -> EvaluationTempRequest {
        EvaluationTempRequest { key, ty, kind }
    }

    #[test]
    fn evaluation_same_span_roles_and_ordinals_are_allocated_deterministically() {
        let source = "fn host() -> i32 { return 123; }";
        let owner = at(source, "123");
        let requests: Vec<_> = [
            (
                TempRole::OperandValue,
                0,
                i32_type(),
                EvaluationTempKind::Value,
            ),
            (
                TempRole::AggregateValue,
                0,
                pair_type(),
                EvaluationTempKind::Value,
            ),
            (
                TempRole::AccessIndex,
                0,
                i32_type(),
                EvaluationTempKind::Value,
            ),
            (
                TempRole::AccessIndex,
                1,
                i32_type(),
                EvaluationTempKind::Value,
            ),
            (
                TempRole::PlaceAnchor,
                0,
                i32_type(),
                EvaluationTempKind::PlacePointer,
            ),
        ]
        .into_iter()
        .map(|(role, ordinal, ty, kind)| {
            request(
                TempKey {
                    owner,
                    role,
                    ordinal,
                },
                ty,
                kind,
            )
        })
        .collect();
        let allocated = allocate_requests(source, &requests);
        let mut reversed = requests.clone();
        reversed.reverse();
        let shuffled = allocate_requests(source, &reversed);
        assert_eq!(allocated.sites, shuffled.sites);
        assert_eq!(allocated.of_function, shuffled.of_function);
        assert_eq!(allocated.of_function[0].1.len(), 5);
        let names: std::collections::HashSet<_> =
            allocated.sites.iter().map(|(_, name)| name).collect();
        assert_eq!(names.len(), 5);
    }

    #[test]
    fn evaluation_temps_are_distinct_for_functions_with_the_same_body_span() {
        let source = "fn host() -> i32 { return 123; }";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        let body = &program.functions[0];
        let key = TempKey {
            owner: at(source, "123"),
            role: TempRole::OperandValue,
            ordinal: 0,
        };
        let request = request(key, i32_type(), EvaluationTempKind::Value);
        let first = FunctionId(0);
        let second = FunctionId(1);
        let allocated = super::allocate_evaluation_temps(
            [(first, body), (second, body)],
            [(first, &request), (second, &request)],
            &mut registry_for(source),
            &mut 0,
        );

        assert_eq!(allocated.sites[0].0, (first, key));
        assert_eq!(allocated.sites[1].0, (second, key));
        assert_ne!(allocated.sites[0].1, allocated.sites[1].1);
        for (index, (id, declarations)) in allocated.of_function.iter().enumerate() {
            assert_eq!(*id, allocated.sites[index].0.0);
            assert_eq!(declarations.len(), 1);
            assert_eq!(declarations[0].0, allocated.sites[index].1);
        }
    }

    #[test]
    fn evaluation_duplicate_keys_are_rejected_even_when_the_type_changes() {
        let source = "fn host() -> i32 { return 123; }";
        let key = key_at(source, "123", TempRole::OperandValue);
        for second_type in [i32_type(), ResolvedType::Bool] {
            let requests = [
                request(key, i32_type(), EvaluationTempKind::Value),
                request(key, second_type, EvaluationTempKind::Value),
            ];
            assert!(std::panic::catch_unwind(|| allocate_requests(source, &requests)).is_err());
        }
    }

    #[test]
    fn evaluation_legacy_requests_and_requests_without_a_complete_expression_are_rejected() {
        let source = "fn host() -> i32 { return 123; }";
        for key in [
            key_at(source, "123", TempRole::Legacy),
            key_at(source, "host", TempRole::OperandValue),
            TempKey {
                owner: Span::new(source.len() + 1, source.len() + 2),
                role: TempRole::OperandValue,
                ordinal: 0,
            },
        ] {
            assert!(
                std::panic::catch_unwind(|| allocate_requests(
                    source,
                    &[request(key, i32_type(), EvaluationTempKind::Value)]
                ))
                .is_err()
            );
        }
    }

    #[test]
    fn seed_occupies_every_prelude_source_and_alias() {
        let registry = registry_for("fn main() -> i32 { return 0; }\n");

        for typedef in TYPEDEFS {
            assert!(registry.taken.contains(typedef.source));
            assert!(registry.taken.contains(typedef.alias));
        }
    }

    #[test]
    fn allocation_skips_source_identifiers_and_its_own_results() {
        let mut registry = registry_for(concat!(
            "struct cytlus_generated { cytlus_member: i32 }\n",
            "fn cytlus_helper(cytlus_parameter: i32) -> i32 {\n",
            "    let cytlus_local: i32 = cytlus_parameter;\n",
            "    return cytlus_local;\n",
            "}\n",
        ));

        assert_eq!(
            registry.allocate("cytlus_helper", NamePosition::FileScope),
            "cytlus_helper_0"
        );
        assert_eq!(
            registry.allocate("cytlus_helper", NamePosition::FileScope),
            "cytlus_helper_1"
        );
    }

    #[test]
    fn allocated_name_is_safe_at_the_requested_position() {
        let mut registry = registry_for("fn main() -> i32 { return 0; }\n");

        let name = registry.allocate("cytlus_generated", NamePosition::FileScope);

        assert_eq!(classify_rejected(&name, NamePosition::FileScope), None);
        assert!(!is_remapped(&name, NamePosition::FileScope));
    }

    #[test]
    fn a_long_generated_base_is_shortened_to_the_portable_internal_limit() {
        let mut registry = registry_for("fn main() -> i32 { return 0; }\n");
        let base = format!("cytlus_{}", "x".repeat(80));

        let name = registry.allocate(&base, NamePosition::FileScope);

        assert_eq!(name.chars().count(), PORTABLE_INTERNAL_IDENTIFIER_CHARS);
        assert!(name.starts_with("cytlus_"));
        assert!(name.ends_with("_0"));
    }

    #[test]
    fn a_generated_name_avoids_the_significant_prefix_of_a_long_source_name() {
        let significant_prefix = format!("cytlus_{}", "x".repeat(56));
        let source_name = format!("{significant_prefix}suffix");
        let source = format!(
            "fn {source_name}() -> i32 {{ return 0; }}\nfn main() -> i32 {{ return 0; }}\n"
        );
        let mut registry = registry_for(&source);

        let generated = registry.allocate(&significant_prefix, NamePosition::FileScope);

        assert_ne!(generated, significant_prefix);
        assert!(generated.chars().count() <= PORTABLE_INTERNAL_IDENTIFIER_CHARS);
    }

    #[test]
    fn equal_inputs_and_allocation_order_are_deterministic() {
        let source = "fn cytlus_helper() -> i32 { return 0; }\n";
        let allocate = || {
            let mut registry = registry_for(source);
            [
                registry.allocate("cytlus_helper", NamePosition::FileScope),
                registry.allocate("cytlus_other", NamePosition::BlockScope),
            ]
        };

        assert_eq!(allocate(), allocate());
    }

    #[test]
    #[should_panic(expected = "generated C names must start with `cytlus_`")]
    fn allocation_rejects_a_base_without_the_generated_prefix() {
        registry_for("fn main() -> i32 { return 0; }\n")
            .allocate("helper", NamePosition::FileScope);
    }

    #[test]
    fn file_scope_abs_is_remapped_but_block_scope_abs_is_not() {
        with_names(
            "fn abs() -> i32 { let abs: i32 = 1; return abs; }\n",
            |names| {
                assert_eq!(names.function_c_name(FunctionId(0)), "cytlus_abs");
                assert_eq!(names.c_name("abs", NamePosition::BlockScope), "abs");
            },
        );
    }

    #[test]
    fn main_keeps_its_source_spelling() {
        with_names("fn main() -> i32 { return 0; }\n", |names| {
            assert_eq!(names.function_c_name(FunctionId(0)), "main");
        });
    }

    #[test]
    fn distinct_remapped_bindings_do_not_merge_at_any_position() {
        with_names(
            concat!(
                "struct __record { __field_a: i32, __field_b: i32 }\n",
                "fn abs(__param_a: i32, __param_b: i32) -> i32 { return __param_a; }\n",
                "fn remove() -> i32 { return 0; }\n",
                "fn main() -> i32 { return 0; }\n",
            ),
            |names| {
                assert_ne!(
                    names.function_c_name(FunctionId(0)),
                    names.function_c_name(FunctionId(1))
                );
                assert_ne!(
                    names.c_name("__param_a", NamePosition::BlockScope),
                    names.c_name("__param_b", NamePosition::BlockScope)
                );
                assert_ne!(
                    names.c_name("__field_a", NamePosition::Member),
                    names.c_name("__field_b", NamePosition::Member)
                );
            },
        );
    }

    /// 改名先の字面をソースが先に使っている組を、3 つの位置それぞれで見ます。
    ///
    /// 宣言位置のどれかを seed から落とすと、その位置の組だけが同じ C 名へ潰れるため、
    /// 3 位置すべての宣言が占有集合へ入ることを固定します。
    #[test]
    fn a_source_name_that_takes_a_remap_target_does_not_merge_with_it() {
        with_names(
            concat!(
                "struct __record { __field: i32, cytlus___field: i32 }\n",
                "fn abs(n: i32) -> i32 { return n; }\n",
                "fn cytlus_abs(n: i32) -> i32 { return n; }\n",
                "fn main() -> i32 {\n",
                "    let __local: i32 = 1;\n",
                "    let cytlus___local: i32 = 2;\n",
                "    return __local + cytlus___local;\n",
                "}\n",
            ),
            |names| {
                assert_eq!(names.function_c_name(FunctionId(1)), "cytlus_abs");
                assert_eq!(names.function_c_name(FunctionId(0)), "cytlus_abs_0");
                for (remapped, taken, position) in [
                    ("__local", "cytlus___local", NamePosition::BlockScope),
                    ("__field", "cytlus___field", NamePosition::Member),
                ] {
                    assert_eq!(names.c_name(taken, position), taken);
                    assert_eq!(names.c_name(remapped, position), format!("{taken}_0"));
                }
            },
        );
    }

    /// 別の候補を先取りされても、番号付き代替名へ進んで抜けることを見ます。
    #[test]
    fn escalation_continues_until_the_generated_name_is_free() {
        with_names(
            concat!(
                "fn abs(n: i32) -> i32 { return n; }\n",
                "fn cytlus_abs(n: i32) -> i32 { return n; }\n",
                "fn cytlus_abs_(n: i32) -> i32 { return n; }\n",
                "fn cytlus_abs_0(n: i32) -> i32 { return n; }\n",
                "fn main() -> i32 { return 0; }\n",
            ),
            |names| {
                assert_eq!(names.function_c_name(FunctionId(0)), "cytlus_abs_1");
            },
        );
    }

    /// 構造体と関数が同じ改名先を狙ったとき、どちらが `_` を足すかを固定します。
    ///
    /// `Program` は構造体と関数を別のリストで持ち、AST は元の交互順を保っていません。
    /// ソース位置で混ぜず、構造体の群を先に割り当てます。要件が求めるのは決定性であって、
    /// 先に書いた宣言が短い方の名前を取ることではありません。
    #[test]
    fn structs_take_a_contested_generated_name_before_functions_do() {
        with_names(
            concat!(
                "fn __a() -> i32 { return 1; }\n",
                "fn cytlus___a() -> i32 { return 2; }\n",
                "struct __a_ { v: i32 }\n",
                "fn main() -> i32 { return 0; }\n",
            ),
            |names| {
                assert_eq!(names.struct_c_name(StructId(0)), "cytlus___a_");
                assert_eq!(names.function_c_name(FunctionId(0)), "cytlus___a_0");
            },
        );
    }

    /// 不変条件は `debug_assert!` なので、抑制される構成では成立を主張できません。
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "remapped C name was not allocated")]
    fn a_missing_remap_is_an_invariant_failure() {
        let names = CNames {
            io: Default::default(),
            alloc: Default::default(),
            owned_array: Default::default(),
            closures: Default::default(),
            renamed: Vec::new(),
            functions: Vec::new(),
            callback_entries: Vec::new(),
            export_entries: Default::default(),
            extern_thunks: Default::default(),
            extern_length_checks: Vec::new(),
            structs: Vec::new(),
            cast_helpers: Vec::new(),
            cast_value: "cytlus_value".to_string(),
            nullable_opaque_helpers: Vec::new(),
            arithmetic_helpers: Vec::new(),
            float_helpers: Vec::new(),
            expression_spills: Default::default(),
            bitwise_helpers: Vec::new(),
            wrapping_helpers: Vec::new(),
            saturating_helpers: Vec::new(),
            trap: "cytlus_trap".to_string(),
            temp_sites: Vec::new(),
            temps_of_function: Vec::new(),
            evaluation_temps_of_function: Vec::new(),
            return_names: Vec::new(),
            function_name_spans: Vec::new(),
            array_types: Vec::new(),
            slice_types: Vec::new(),
            slice_members: None,
            tuple_types: Vec::new(),
            tuple_members: Vec::new(),
            array_items: "cytlus_items".to_string(),
            strings: None,
            index_signed: None,
            index_unsigned: None,
            empty_struct_member: None,
            enums: None,
            entry_result: None,
            checked_shl_bits: None,
            repeat: None,
            size_fits_uintmax: None,
            parameter_names: Vec::new(),
        };

        names.c_name("__local", NamePosition::BlockScope);
    }

    const TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC: &str = concat!(
        "fn first(a: i32, b: i32) -> i32 {\n",
        "    return a + b;\n",
        "}\n",
        "fn second(a: i32, b: i32) -> i32 {\n",
        "    let x: i32 = a - b;\n",
        "    return x + a;\n",
        "}\n",
        "fn main() -> i32 {\n",
        "    return 0;\n",
        "}\n",
    );

    /// `temps_of` が返す集合と、各位置を `temp_at` で引いた集合が一致することを見ます。
    /// これが本タスクの観測可能な完了条件です。
    #[test]
    fn temps_of_matches_the_names_reachable_by_site() {
        with_names(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, |names| {
            let first_site = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "a + b");
            let second_sites = [
                at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "a - b"),
                at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "x + a"),
            ];

            let first_fn = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "first");
            let second_fn = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "second");

            let first_temps = names.temps_of(first_fn);
            assert_eq!(first_temps.len(), 1);
            assert_eq!(first_temps[0].0, names.temp_at(first_site));

            let second_temps = names.temps_of(second_fn);
            assert_eq!(second_temps.len(), 2);
            for (temp, site) in second_temps.iter().zip(second_sites.iter()) {
                assert_eq!(temp.0, names.temp_at(*site));
            }

            let mut by_site = vec![
                names.temp_at(first_site).to_string(),
                names.temp_at(second_sites[0]).to_string(),
                names.temp_at(second_sites[1]).to_string(),
            ];
            let mut by_listing: Vec<String> = first_temps
                .iter()
                .chain(second_temps.iter())
                .map(|(name, _)| name.clone())
                .collect();
            by_site.sort();
            by_listing.sort();
            assert_eq!(by_site, by_listing);
        });
    }

    /// `type_infix` は外側の演算をオペランドの後に記録するので、記録順のまま割り当てると
    /// 内側 `b * c` が外側 `a + b * c` より先に一時変数を取ってしまう。design.md はソース上の
    /// 位置順を求めるため、外側が先であることを固定する。
    #[test]
    fn temp_allocation_follows_source_position_not_record_order() {
        let source = concat!(
            "fn nested(a: i32, b: i32, c: i32) -> i32 {\n",
            "    return a + b * c;\n",
            "}\n",
        );
        with_names(source, |names| {
            let outer = at(source, "a + b * c");
            let inner = at(source, "b * c");
            let function = at(source, "nested");

            let temps = names.temps_of(function);
            assert_eq!(temps.len(), 2);
            assert_eq!(temps[0].0, names.temp_at(outer));
            assert_eq!(temps[1].0, names.temp_at(inner));
        });
    }

    #[test]
    fn temp_allocation_puts_the_outer_operation_first_in_a_left_associative_chain() {
        let source = concat!(
            "fn chain(a: i32, b: i32, c: i32) -> i32 {\n",
            "    return a + b + c;\n",
            "}\n",
        );
        with_names(source, |names| {
            let outer = at(source, "a + b + c");
            let inner = at(source, "a + b");
            let function = at(source, "chain");

            let temps = names.temps_of(function);
            assert_eq!(temps.len(), 2);
            assert_eq!(temps[0].0, names.temp_at(outer));
            assert_eq!(temps[1].0, names.temp_at(inner));
        });
    }

    #[test]
    fn array_names_follow_shape_and_use_one_shared_member() {
        let source = concat!(
            "fn main() -> i32 {\n",
            "    let grid: [[i32; 3]; 2] = [[1, 2, 3], [4, 5, 6]];\n",
            "    return grid[0][0];\n",
            "}\n",
        );
        with_names(source, |names| {
            let scalar = ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            };
            let row = ResolvedType::Array {
                element: Box::new(scalar),
                length: 3,
            };
            let grid = ResolvedType::Array {
                element: Box::new(row.clone()),
                length: 2,
            };

            assert_eq!(names.array_type(&row), "cytlus_array_i32_3");
            assert_eq!(names.array_type(&grid), "cytlus_array_i32_2x3");
            assert_eq!(names.array_items(), "cytlus_items");
        });
    }

    #[test]
    fn unit_storage_array_names_preserve_shape_and_avoid_collisions() {
        let source = "fn cytlus_array_unit_2x3() {}";
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let validated = validate_program(&program).unwrap();
        let grid = |element| ResolvedType::Array {
            element: Box::new(ResolvedType::Array {
                element: Box::new(element),
                length: 3,
            }),
            length: 2,
        };
        let units = grid(ResolvedType::Unit);
        let bytes = grid(ResolvedType::Int {
            width: IntWidth::W8,
            signed: false,
        });
        assert_ne!(units, bytes);
        let candidate = super::array_type_candidate(&units, &validated);
        assert_eq!(candidate, "cytlus_array_unit_2x3");
        assert_eq!(
            super::array_type_candidate(&bytes, &validated),
            "cytlus_array_u8_2x3"
        );
        assert_eq!(
            registry_for(source).allocate(&candidate, NamePosition::FileScope),
            "cytlus_array_unit_2x3_0"
        );
    }

    #[test]
    fn array_names_avoid_source_collisions_at_type_and_member_positions() {
        let source = concat!(
            "struct Holder { cytlus_items: i32 }\n",
            "fn cytlus_array_i32_2() -> i32 { return 0; }\n",
            "fn main() -> i32 {\n",
            "    let values: [i32; 2] = [1, 2];\n",
            "    return values[0];\n",
            "}\n",
        );
        with_names(source, |names| {
            let array = ResolvedType::Array {
                element: Box::new(ResolvedType::Int {
                    width: IntWidth::W32,
                    signed: true,
                }),
                length: 2,
            };

            assert_eq!(names.array_type(&array), "cytlus_array_i32_2_0");
            assert_eq!(names.array_items(), "cytlus_items_0");
        });
    }

    #[test]
    fn array_type_names_stay_within_the_portable_identifier_limit() {
        let long_struct = format!("Struct{}", "x".repeat(70));
        let source = format!(
            "struct {long_struct} {{ value: i32 }}\n\
             struct Holder {{ values: [{long_struct}; 2] }}\n\
             fn main() -> i32 {{ return 0; }}\n"
        );
        with_names(&source, |names| {
            let array = ResolvedType::Array {
                element: Box::new(ResolvedType::Struct(StructId(0))),
                length: 2,
            };
            let name = names.array_type(&array);

            assert!(name.starts_with("cytlus_array_"), "{name}");
            assert!(
                name.chars().count() <= PORTABLE_INTERNAL_IDENTIFIER_CHARS,
                "{name}"
            );
        });
    }

    #[test]
    fn call_result_slots_are_shared_across_complete_expressions_but_not_within_one() {
        let source = concat!(
            "struct Box { value: i32 }\n",
            "fn make(value: i32) -> Box { return Box { value: value }; }\n",
            "fn probe() -> i32 {\n",
            "    let first: i32 = make(1).value;\n",
            "    let second: i32 = make(2).value;\n",
            "    return make(3).value + make(4).value;\n",
            "}\n",
        );
        with_names(source, |names| {
            let function = at(source, "probe");
            let first = at(source, "make(1).value");
            let second = at(source, "make(2).value");
            let left_in_return = at(source, "make(3).value");
            let right_in_return = at(source, "make(4).value");
            let operation = at(source, "make(3).value + make(4).value");

            assert_eq!(names.temp_at(first), names.temp_at(second));
            assert_eq!(names.temp_at(first), names.temp_at(left_in_return));
            assert_ne!(
                names.temp_at(left_in_return),
                names.temp_at(right_in_return)
            );

            let temps = names.temps_of(function);
            assert_eq!(temps.len(), 3, "one arithmetic temp plus two struct slots");
            assert_eq!(temps[0].0, names.temp_at(operation));
            assert_eq!(temps[1].0, names.temp_at(left_in_return));
            assert_eq!(temps[2].0, names.temp_at(right_in_return));
            assert_eq!(
                temps[1].1,
                CTempType::Value(ResolvedType::Struct(StructId(0)))
            );
            assert_eq!(
                temps[2].1,
                CTempType::Value(ResolvedType::Struct(StructId(0)))
            );
        });
    }

    #[test]
    fn nested_call_results_use_distinct_slots_in_the_same_complete_expression() {
        let source = concat!(
            "struct Box { value: i32 }\n",
            "fn make(value: i32) -> Box { return Box { value: value }; }\n",
            "fn nested() -> i32 { return make(make(1).value).value; }\n",
        );
        with_names(source, |names| {
            let function = at(source, "nested");
            let outer = at(source, "make(make(1).value).value");
            let inner = at(source, "make(1).value");

            assert_ne!(names.temp_at(outer), names.temp_at(inner));
            assert_eq!(names.temps_of(function).len(), 2);
        });
    }

    #[test]
    fn shared_slots_use_deterministic_program_wide_numbers_before_later_function_temps() {
        let source = concat!(
            "struct Box { value: i32 }\n",
            "fn make(value: i32) -> Box { return Box { value: value }; }\n",
            "fn first() -> i32 { return make(1).value; }\n",
            "fn second(left: i32, right: i32) -> i32 { return left + right; }\n",
        );
        let build = || {
            let mut parser = Parser::new(Lexer::new(source.to_string()));
            let program = parser.parse_program();
            let validated = validate_program(&program).expect("test source must validate");
            CNames::build(&validated)
        };
        let names_a = build();
        let names_b = build();
        let call_result = at(source, "make(1).value");
        let operation = at(source, "left + right");

        assert_eq!(names_a.temp_at(call_result), "cytlus_temp0");
        assert_eq!(names_a.temp_at(operation), "cytlus_temp1");
        assert_eq!(names_a.temp_at(call_result), names_b.temp_at(call_result));
        assert_eq!(names_a.temp_at(operation), names_b.temp_at(operation));
    }

    #[test]
    fn conditions_and_nested_statement_bodies_are_separate_complete_expressions() {
        let source = concat!(
            "struct Box { value: i32 }\n",
            "fn make(value: i32) -> Box { return Box { value: value }; }\n",
            "fn control() -> i32 {\n",
            "    if make(1).value > 0 {\n",
            "        let first: i32 = make(2).value;\n",
            "    } else if make(3).value > 0 {\n",
            "        let second: i32 = make(4).value;\n",
            "    }\n",
            "    let mut count: i32 = 0;\n",
            "    while make(5).value > count {\n",
            "        let body: i32 = make(6).value;\n",
            "        return body;\n",
            "    }\n",
            "    return 0;\n",
            "}\n",
        );
        with_names(source, |names| {
            let function = at(source, "control");
            let expected = names.temp_at(at(source, "make(1).value"));
            for value in 2..=6 {
                let needle = format!("make({value}).value");
                assert_eq!(names.temp_at(at(source, &needle)), expected);
            }
            assert_eq!(names.temps_of(function).len(), 1);
        });
    }

    #[test]
    fn anchor_and_literal_slots_keep_pointer_and_value_types_separate_and_reuse_them() {
        let source = concat!(
            "fn pick() -> i32 { return 0; }\n",
            "fn arrays() -> i32 {\n",
            "    let mut grid: [[i32; 2]; 2] = [[1, 2], [3, 4]];\n",
            "    grid[pick()] = [5, 6];\n",
            "    grid[pick()] = [7, 8];\n",
            "    return grid[0][0];\n",
            "}\n",
        );
        with_names(source, |names| {
            let function = at(source, "arrays");
            let first_anchor = at_nth(source, "grid[pick()]", 0);
            let second_anchor = at_nth(source, "grid[pick()]", 1);
            let first_literal = at(source, "[5, 6]");
            let second_literal = at(source, "[7, 8]");
            let row = ResolvedType::Array {
                element: Box::new(ResolvedType::Int {
                    width: IntWidth::W32,
                    signed: true,
                }),
                length: 2,
            };

            assert_eq!(names.temp_at(first_anchor), names.temp_at(second_anchor));
            assert_eq!(names.temp_at(first_literal), names.temp_at(second_literal));
            assert_ne!(names.temp_at(first_anchor), names.temp_at(first_literal));
            assert_eq!(
                names.temps_of(function),
                &[
                    (
                        "cytlus_temp0".to_string(),
                        CTempType::PlacePointer(row.clone())
                    ),
                    ("cytlus_temp1".to_string(), CTempType::Value(row)),
                ]
            );
        });
    }

    fn pair_type() -> ResolvedType {
        ResolvedType::Array {
            element: Box::new(ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            }),
            length: 2,
        }
    }

    #[test]
    fn value_position_literals_and_array_call_results_are_array_value_temps() {
        let source = concat!(
            "fn take(xs: [i32; 2]) -> i32 { return xs[0]; }\n",
            "fn make() -> [i32; 2] { return [1, 2]; }\n",
            "fn host() -> i32 {\n",
            "    let a: i32 = take([3, 4]);\n",
            "    let b: i32 = make()[1];\n",
            "    return a + b;\n",
            "}\n",
        );
        with_names(source, |names| {
            let host = at(source, "host");
            let arg_literal = at(source, "[3, 4]");
            let call_result = at(source, "make()[1]");

            assert_eq!(names.temp_at(arg_literal), names.temp_at(call_result));
            let array_temps: Vec<_> = names
                .temps_of(host)
                .iter()
                .filter(|(_, ty)| *ty == CTempType::Value(pair_type()))
                .collect();
            assert_eq!(array_temps.len(), 1, "{:?}", names.temps_of(host));
        });
    }

    #[test]
    fn literal_arguments_in_one_expression_get_separate_slots_and_statements_share_them() {
        let source = concat!(
            "fn take2(a: [i32; 2], b: [i32; 2]) -> i32 { return a[0] + b[0]; }\n",
            "fn host() -> i32 {\n",
            "    let x: i32 = take2([1, 2], [3, 4]);\n",
            "    let y: i32 = take2([5, 6], [7, 8]);\n",
            "    return x + y;\n",
            "}\n",
        );
        with_names(source, |names| {
            let host = at(source, "host");
            let first = names.temp_at(at(source, "[1, 2]"));
            let second = names.temp_at(at(source, "[3, 4]"));

            assert_ne!(first, second);
            assert_eq!(first, names.temp_at(at(source, "[5, 6]")));
            assert_eq!(second, names.temp_at(at(source, "[7, 8]")));
            let array_temps = names
                .temps_of(host)
                .iter()
                .filter(|(_, ty)| *ty == CTempType::Value(pair_type()))
                .count();
            assert_eq!(array_temps, 2);
        });
    }

    #[test]
    fn existing_operation_temps_remain_value_temps_with_the_same_numbers() {
        with_names(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, |names| {
            let first_fn = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "first");
            let second_fn = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "second");
            let i32_type = ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            };

            assert_eq!(
                names.temps_of(first_fn),
                &[(
                    "cytlus_temp0".to_string(),
                    CTempType::Value(i32_type.clone())
                )]
            );
            assert_eq!(
                names.temps_of(second_fn),
                &[
                    (
                        "cytlus_temp1".to_string(),
                        CTempType::Value(i32_type.clone())
                    ),
                    ("cytlus_temp2".to_string(), CTempType::Value(i32_type)),
                ]
            );
        });
    }

    #[test]
    fn allocation_order_is_deterministic_across_runs() {
        let names_a = {
            let mut parser = Parser::new(Lexer::new(
                TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC.to_string(),
            ));
            let program = parser.parse_program();
            let validated = validate_program(&program).expect("test source must validate");
            CNames::build(&validated)
        };
        let names_b = {
            let mut parser = Parser::new(Lexer::new(
                TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC.to_string(),
            ));
            let program = parser.parse_program();
            let validated = validate_program(&program).expect("test source must validate");
            CNames::build(&validated)
        };

        let first_site = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "a + b");
        let second_site = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "x + a");

        assert_eq!(names_a.trap(), names_b.trap());
        assert_eq!(names_a.temp_at(first_site), names_b.temp_at(first_site));
        assert_eq!(names_a.temp_at(second_site), names_b.temp_at(second_site));
    }

    #[test]
    fn many_temps_keep_portable_bounded_names() {
        let mut source = String::from("fn many(a: i32, b: i32) -> i32 {\n");
        for index in 0..70 {
            source.push_str(&format!("    let value{index}: i32 = a + b;\n"));
        }
        source.push_str("    return value69;\n}\n");

        with_names(&source, |names| {
            let function = at(&source, "many");
            let temps = names.temps_of(function);

            assert_eq!(temps.len(), 70);
            assert_eq!(temps[0].0, "cytlus_temp0");
            assert_eq!(temps[69].0, "cytlus_temp69");
            assert!(
                temps.iter().all(|(name, _)| name.chars().count() <= 63),
                "all internal identifiers must fit within C's portable significant-character bound: {temps:?}"
            );
        });
    }

    /// 導入識別子の値域は互いに素であるという design.md の不変条件を、
    /// 改名結果・キャストヘルパ名との比較で固定します。
    #[test]
    fn introduced_names_do_not_collide_with_renames_or_cast_helpers() {
        let source = concat!(
            "fn abs(a: i32, b: i32) -> i32 {\n",
            "    return a + b;\n",
            "}\n",
            "fn main() -> i32 {\n",
            "    let x: u64 = 1;\n",
            "    let y: i32 = 2;\n",
            "    return (x as i32) + y;\n",
            "}\n",
        );
        with_names(source, |names| {
            let renamed_abs = names.function_c_name(FunctionId(0));
            assert_eq!(renamed_abs, "cytlus_abs");

            let checked_site = at(source, "a + b");
            let temp_name = names.temp_at(checked_site);
            assert_ne!(temp_name, renamed_abs);
            assert_ne!(names.trap(), renamed_abs);
            assert_ne!(names.trap(), temp_name);

            for (_, cast_helper_name) in names.cast_helpers() {
                assert_ne!(cast_helper_name, renamed_abs);
                assert_ne!(cast_helper_name, temp_name);
                assert_ne!(cast_helper_name, names.trap());
            }
        });
    }

    /// 算術ヘルパ名が確保され、trap・一時変数・改名結果のどれとも重ならないことを見ます。
    #[test]
    fn arithmetic_helper_names_are_allocated_and_distinct_from_other_ranges() {
        let mut parser = Parser::new(Lexer::new(
            TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC.to_string(),
        ));
        let program = parser.parse_program();
        let validated = validate_program(&program).expect("test source must validate");
        let names = CNames::build(&validated);

        let plans = validated.checked_operations();
        assert_eq!(plans.len(), 2, "the fixture uses Add(i32) and Sub(i32)");

        let add_helper = names.arithmetic_helper(&plans[0]);
        let sub_helper = names.arithmetic_helper(&plans[1]);
        assert_ne!(add_helper, sub_helper);

        let first_site = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "a + b");
        assert_ne!(add_helper, names.temp_at(first_site));
        assert_ne!(sub_helper, names.temp_at(first_site));
        assert_ne!(add_helper, names.trap());
        assert_ne!(sub_helper, names.trap());
    }

    #[test]
    fn shift_helper_names_use_the_approved_operation_slugs() {
        assert_eq!(checked_op_name(&CheckedOp::Shl), "shl");
        assert_eq!(checked_op_name(&CheckedOp::Shr), "shr");
    }

    // --- BitwiseNamesの重複除去・整列（site列だけを入力に検査する） ---

    fn bp(op: BitwiseOp, width: IntWidth, signed: bool) -> BitwisePlan {
        BitwisePlan { op, width, signed }
    }

    #[test]
    fn ordered_unique_bitwise_plans_is_empty_for_no_sites() {
        assert!(ordered_unique_bitwise_plans(&[]).is_empty());
    }

    #[test]
    fn ordered_unique_bitwise_plans_drops_duplicate_plans() {
        let plan = bp(BitwiseOp::Xor, IntWidth::W16, true);
        let sites = vec![
            (Span::new(0, 1), plan),
            (Span::new(2, 3), plan),
            (Span::new(4, 5), plan),
        ];

        assert_eq!(ordered_unique_bitwise_plans(&sites), vec![plan]);
    }

    #[test]
    fn ordered_unique_bitwise_plans_sorts_by_op_then_sign_then_width() {
        // 入力順はdesign.mdの順序とわざと逆にし、記録順ではなく並べ替えの結果を見る。
        let unordered = [
            bp(BitwiseOp::Not, IntWidth::W8, false),
            bp(BitwiseOp::Or, IntWidth::W8, true),
            bp(BitwiseOp::And, IntWidth::W64, true),
            bp(BitwiseOp::And, IntWidth::W8, false),
            bp(BitwiseOp::And, IntWidth::W8, true),
        ];
        let sites: Vec<(Span, BitwisePlan)> = unordered
            .iter()
            .enumerate()
            .map(|(index, plan)| (Span::new(index, index + 1), *plan))
            .collect();

        assert_eq!(
            ordered_unique_bitwise_plans(&sites),
            vec![
                bp(BitwiseOp::And, IntWidth::W8, true),
                bp(BitwiseOp::And, IntWidth::W64, true),
                bp(BitwiseOp::And, IntWidth::W8, false),
                bp(BitwiseOp::Or, IntWidth::W8, true),
                bp(BitwiseOp::Not, IntWidth::W8, false),
            ]
        );
    }

    /// bitwise計画が空の入力では、bitwiseヘルパの追加も既存の名前・
    /// 一時変数割当て順の変化もない。
    #[test]
    fn no_bitwise_operators_adds_no_helper_and_does_not_disturb_existing_allocation() {
        with_names(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, |names| {
            assert!(names.bitwise_helpers().next().is_none());

            let first_site = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "a + b");
            assert_eq!(names.temp_at(first_site), "cytlus_temp0");
        });
    }

    // --- WrappingNamesの重複除去・整列（site列だけを入力に検査する） ---

    fn wp(op: WrappingOp, width: IntWidth, signed: bool) -> WrappingPlan {
        WrappingPlan { op, width, signed }
    }

    #[test]
    fn ordered_unique_wrapping_plans_is_empty_for_no_sites() {
        assert!(ordered_unique_wrapping_plans(&[]).is_empty());
    }

    #[test]
    fn ordered_unique_wrapping_plans_drops_duplicate_plans() {
        let plan = wp(WrappingOp::Mul, IntWidth::W16, true);
        let sites = vec![
            (Span::new(0, 1), plan),
            (Span::new(2, 3), plan),
            (Span::new(4, 5), plan),
        ];

        assert_eq!(ordered_unique_wrapping_plans(&sites), vec![plan]);
    }

    #[test]
    fn ordered_unique_wrapping_plans_sorts_by_op_then_sign_then_width() {
        // 入力順はdesign.mdの順序とわざと逆にし、記録順ではなく並べ替えの結果を見る。
        let unordered = [
            wp(WrappingOp::Rem, IntWidth::W8, false),
            wp(WrappingOp::Div, IntWidth::W64, true),
            wp(WrappingOp::Neg, IntWidth::W32, true),
            wp(WrappingOp::Add, IntWidth::W8, false),
            wp(WrappingOp::Add, IntWidth::W64, true),
            wp(WrappingOp::Add, IntWidth::W8, true),
            wp(WrappingOp::Sub, IntWidth::W16, true),
            wp(WrappingOp::Mul, IntWidth::W32, false),
            wp(WrappingOp::Add, IntWidth::W8, true),
        ];
        let sites: Vec<(Span, WrappingPlan)> = unordered
            .iter()
            .enumerate()
            .map(|(index, plan)| (Span::new(index, index + 1), *plan))
            .collect();

        assert_eq!(
            ordered_unique_wrapping_plans(&sites),
            vec![
                wp(WrappingOp::Add, IntWidth::W8, true),
                wp(WrappingOp::Add, IntWidth::W64, true),
                wp(WrappingOp::Add, IntWidth::W8, false),
                wp(WrappingOp::Sub, IntWidth::W16, true),
                wp(WrappingOp::Mul, IntWidth::W32, false),
                wp(WrappingOp::Neg, IntWidth::W32, true),
                wp(WrappingOp::Div, IntWidth::W64, true),
                wp(WrappingOp::Rem, IntWidth::W8, false),
            ]
        );
    }

    #[test]
    fn wrapping_op_names_follow_the_helper_base_name_convention() {
        assert_eq!(wrapping_op_name(&WrappingOp::Add), "add");
        assert_eq!(wrapping_op_name(&WrappingOp::Sub), "sub");
        assert_eq!(wrapping_op_name(&WrappingOp::Mul), "mul");
        assert_eq!(wrapping_op_name(&WrappingOp::Neg), "neg");
        assert_eq!(wrapping_op_name(&WrappingOp::Div), "div");
        assert_eq!(wrapping_op_name(&WrappingOp::Rem), "rem");
    }

    /// wrapping計画が空の入力では、wrappingヘルパの追加も既存の名前・
    /// 一時変数割当て順の変化もない。
    #[test]
    fn no_wrapping_calls_adds_no_helper_and_does_not_disturb_existing_allocation() {
        with_names(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, |names| {
            assert!(names.wrapping_helpers().next().is_none());

            let first_site = at(TWO_FUNCTIONS_WITH_CHECKED_ARITHMETIC, "a + b");
            assert_eq!(names.temp_at(first_site), "cytlus_temp0");
        });
    }

    #[test]
    fn functions_and_structs_are_looked_up_by_id() {
        with_names(
            concat!(
                "struct Point { x: i32, y: i32 }\n",
                "struct Color { r: u8, g: u8, b: u8 }\n",
                "extern \"C\" fn ext_add(a: i32, b: i32) -> i32;\n",
                "fn add(p: Point) -> i32 { return p.x + p.y; }\n",
                "fn main() -> i32 { return 0; }\n",
            ),
            |names| {
                assert_eq!(names.struct_c_name(StructId(0)), "Point");
                assert_eq!(names.struct_c_name(StructId(1)), "Color");
                assert_eq!(names.function_c_name(FunctionId(0)), "add");
                assert_eq!(names.function_c_name(FunctionId(1)), "main");
                assert_eq!(names.function_c_name(FunctionId(2)), "ext_add");
            },
        );
    }

    #[test]
    fn remapped_file_scope_symbols_are_looked_up_by_id() {
        with_names(
            concat!(
                "struct __record { v: i32 }\n",
                "fn abs(n: i32) -> i32 { return n; }\n",
                "fn main() -> i32 { return 0; }\n",
            ),
            |names| {
                assert_eq!(names.struct_c_name(StructId(0)), "cytlus___record");
                assert_eq!(names.function_c_name(FunctionId(0)), "cytlus_abs");
                assert_eq!(names.function_c_name(FunctionId(1)), "main");
            },
        );
    }

    #[test]
    fn unicode_escape_does_not_collide_with_source_identifiers() {
        with_names(
            concat!(
                "struct Fields { \u{212a}: i32, K: i32, cytlus__u212A_: i32 }\n",
                "fn \u{212a}() -> i32 { return 39; }\n",
                "fn K() -> i32 { return 1; }\n",
                "fn cytlus__u212A_() -> i32 { return 2; }\n",
                "fn main() -> i32 { return 0; }\n",
            ),
            |names| {
                assert_eq!(names.c_name("K", NamePosition::Member), "K");
                assert_eq!(
                    names.c_name("cytlus__u212A_", NamePosition::Member),
                    "cytlus__u212A_"
                );
                assert_eq!(names.function_c_name(FunctionId(1)), "K");
                assert_eq!(names.function_c_name(FunctionId(2)), "cytlus__u212A_");
                let member = names.c_name("\u{212a}", NamePosition::Member);
                let function = names.function_c_name(FunctionId(0));
                assert!(member.starts_with("cytlus__u212A__") && member.is_ascii());
                assert!(function.starts_with("cytlus__u212A__") && function.is_ascii());
            },
        );
    }

    #[test]
    #[should_panic(expected = "no C name was allocated for function")]
    fn unallocated_function_id_panics() {
        with_names("fn main() -> i32 { return 0; }\n", |names| {
            names.function_c_name(FunctionId(999));
        });
    }

    #[test]
    #[should_panic(expected = "no C name was allocated for struct")]
    fn unallocated_struct_id_panics() {
        with_names("fn main() -> i32 { return 0; }\n", |names| {
            names.struct_c_name(StructId(999));
        });
    }

    #[test]
    fn reference_pointer_slots_keep_shared_and_mutable_storage_separate() {
        let source = "fn i() -> i32 { return 0; } fn g(p: &i32, q: &mut i32, n: i32) {} fn f() { let a: [i32; 2] = [1, 2]; let mut b: [i32; 2] = [3, 4]; g(&a[i()], &mut b[i()], i()); }";
        let (names, requests) = evaluation_names(source);
        let shared: Vec<_> = requests
            .iter()
            .filter(|request| request.kind == EvaluationTempKind::ReadOnlyPlacePointer)
            .collect();
        let mutable: Vec<_> = requests
            .iter()
            .filter(|request| request.kind == EvaluationTempKind::PlacePointer)
            .collect();
        assert_eq!((shared.len(), mutable.len()), (2, 2));
        for shared in shared {
            for mutable in &mutable {
                assert_ne!(names.temp_for(shared.key), names.temp_for(mutable.key));
            }
        }
    }

    #[test]
    fn match_subjects_and_pattern_bindings_allocate_dedicated_non_shared_storage() {
        let source = concat!(
            "enum E { Pair(i32, i32), One(i32), Empty }\n",
            "fn bump(v: i32) -> i32 { return v; }\n",
            "fn combine(a: i32, b: i32) -> i32 { return a + b; }\n",
            "fn idx() -> i32 { return 0; }\n",
            "fn f(arr: [E; 2], e: E) -> i32 {\n",
            "  let x: i32 = 100;\n",
            "  let mut acc: i32 = 0;\n",
            "  match (&arr[idx()]) {\n",
            "    E::One(x) => {\n",
            "      defer { acc = acc + x; }\n",
            "      acc = acc + combine(bump(x), bump(x));\n",
            "    },\n",
            "    _ => {},\n",
            "  }\n",
            "  let first: i32 = match (e) {\n",
            "    E::Pair(x, y) => match (arr[0]) {\n",
            "      E::One(z) => x + y + z,\n",
            "      _ => x,\n",
            "    },\n",
            "    E::One(x) => x,\n",
            "    E::Empty() => 0,\n",
            "  };\n",
            "  return acc + first + x;\n",
            "}\n",
        );
        let (names, requests) = evaluation_names_for_match(source);
        let dedicated: Vec<_> = requests
            .iter()
            .filter(|req| {
                matches!(
                    req.key.role,
                    TempRole::MatchSubject | TempRole::MatchBinding
                )
            })
            .collect();
        // 3 MatchSubject (match(&arr), match(e), nested match(arr[0])) + 5 MatchBinding (x, x, y, z, x)
        assert_eq!(dedicated.len(), 8);
        let unique_dedicated: std::collections::HashSet<_> = dedicated
            .iter()
            .map(|req| names.temp_for(req.key))
            .collect();
        assert_eq!(unique_dedicated.len(), dedicated.len());

        // Non-match OperandValue / ReferenceAnchor temps inside `combine(bump(x), bump(x))` and `&arr[idx()]`
        // must never alias any MatchSubject or MatchBinding temp.
        for req in &requests {
            if !matches!(
                req.key.role,
                TempRole::MatchSubject | TempRole::MatchBinding
            ) {
                assert!(!unique_dedicated.contains(names.temp_for(req.key)));
            }
        }

        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        let validated = crate::validated::validate_program(&program).unwrap();
        let x_outer_decl = {
            let start = source.find("let x: i32").unwrap() + 4;
            Span::new(start, start + 1)
        };
        let x_arm1_decl = {
            let start = source.find("E::One(x)").unwrap() + "E::One(".len();
            Span::new(start, start + 1)
        };
        let x_arm1_use = {
            let start = source.find("acc = acc + x").unwrap() + "acc = acc + ".len();
            Span::new(start, start + 1)
        };
        let x_outer_use = {
            let start = source.rfind("+ x;").unwrap() + 2;
            Span::new(start, start + 1)
        };
        assert_eq!(
            validated.binding_declaration_at(x_arm1_use),
            Some(x_arm1_decl)
        );
        assert_eq!(
            validated.binding_declaration_at(x_outer_use),
            Some(x_outer_decl)
        );
        assert_ne!(
            names.c_name("x", NamePosition::BlockScope),
            names.temp_for(TempKey {
                owner: x_arm1_decl,
                role: TempRole::MatchBinding,
                ordinal: 0,
            })
        );
    }

    #[test]
    fn range_foreach_instances_allocate_concrete_dedicated_names() {
        let source = "fn id<T>(x: T) -> T { return x; } fn use_ref<T>(value: &T) {} fn f<T>(items: [T; 2]) { for cytlus_temp0 in items { let cytlus_temp1: T = id::<T>(cytlus_temp0); for i in id::<i32>(0)..id::<i32>(2) { defer { use_ref::<T>(&cytlus_temp1); } } } } fn main() { let a: [i8; 2] = [1, 2]; let b: [i16; 2] = [1, 2]; f::<i8>(a); f::<i16>(b); }";
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let analysis = crate::semantic::analyze_function_instances(&program, None, None).unwrap();
        let first_instance = program.functions.len();
        let functions: Vec<_> = analysis
            .bodies
            .keys()
            .map(|&id| {
                let declaration =
                    id.0.checked_sub(first_instance)
                        .map_or(id, |index| analysis.declarations[index]);
                (id, &program.functions[declaration.0])
            })
            .collect();
        let mut declarations = Vec::new();
        for (_, function) in &functions {
            super::collect_block_declarations(&function.body, &mut declarations);
        }
        let requests: Vec<_> = analysis
            .bodies
            .iter()
            .flat_map(|(&id, model)| {
                model
                    .evaluation_temp_requests()
                    .iter()
                    .map(move |request| (id, request))
            })
            .collect();
        let allocate = |requests: Vec<_>| {
            let mut registry = NameRegistry::seed(
                declarations.iter().map(|declaration| declaration.spelling),
                PORTABLE_INTERNAL_IDENTIFIER_CHARS,
            );
            super::allocate_evaluation_temps(
                functions.iter().copied(),
                requests,
                &mut registry,
                &mut 0,
            )
        };
        let allocated = allocate(requests.clone());
        let reversed = allocate(requests.iter().rev().copied().collect());
        assert_eq!(allocated.sites, reversed.sites);
        assert_eq!(allocated.of_function, reversed.of_function);
        assert_eq!(allocated.sites.len(), 14);
        let unique: std::collections::HashSet<_> =
            allocated.sites.iter().map(|(_, name)| name).collect();
        assert_eq!(unique.len(), 14);
        assert!(!unique.iter().any(|name| {
            declarations
                .iter()
                .any(|declaration| declaration.spelling == name.as_str())
        }));
        for (id, model) in &analysis.bodies {
            for request in model.evaluation_temp_requests() {
                let name = &allocated
                    .sites
                    .iter()
                    .find(|((function, key), _)| function == id && *key == request.key)
                    .unwrap()
                    .1;
                assert!(
                    allocated
                        .of_function
                        .iter()
                        .find(|(function, _)| function == id)
                        .unwrap()
                        .1
                        .contains(&(name.clone(), CTempType::Value(request.ty.clone())))
                );
            }
        }
    }
}
