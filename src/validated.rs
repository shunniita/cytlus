//! Codegenが受け取れる入力の境界です。
//!
//! 意味解析が診断0件だったことを、型の存在そのもので表します。

mod owned_string;
use std::collections::{BTreeMap, HashMap};

use crate::ast::{ExternFunctionDecl, FunctionDef, FunctionOwner, ModuleId, Program};
use crate::checked_operations::{CheckedOperation, CheckedOperations};
use crate::diagnostic::{Diagnostic, Span};
pub use crate::semantic::IoLeaf;
use crate::semantic::{
    FunctionSignature, SemanticModel, analyze_for_compilation_with_sources,
    analyze_function_instances_with_sources, has_generic_calls,
};
use crate::types::{
    AllocLeaf, AllocType, ArithmeticPlan, ArrayAssignPlan, ArrayLiteralValuePlan, ArrayType,
    BitwisePlan, BodyId, BoundsLength, BoundsSite, BufferAccess, CallOperandKey, CallResultPlan,
    CastPlan, ConstructorSite, EnumId, EnumSchema, EvaluationPlan, EvaluationPlanKind,
    EvaluationTempRequest, FloatEmission, FloatPlan, FunctionId, IntegerEmission, MatchPlan,
    MatchSite, ParameterPassing, ReferenceArgument, ReferenceParameterUse, ResolvedStructField,
    ResolvedType, StandardResult, StructId, TypeDefinition, WrappingPlan,
};

/// 検証を通過した入力です。
///
/// fieldを非公開にし、公開constructorを置きません。別々に得た解析結果と `Program` を後から
/// 結合できてしまうと、異なる入力に由来する2つを組み合わせられます。`validate_program` を
/// 唯一の構築経路にすることで、両者が同一の入力に由来することを保証します。
#[derive(Debug)]
pub struct ValidatedProgram<'a> {
    program: &'a Program,
    semantic: SemanticModel,
    formats: Option<crate::io_format::SharedFormats>,
    format_indices: BTreeMap<FunctionId, usize>,
    bodies: BTreeMap<FunctionId, SemanticModel>,
    functions: Vec<FunctionDeclaration<'a>>,
    source_body_ranges: Vec<(Span, FunctionId)>,
    checked: Option<CheckedOperations>,
}

pub(crate) struct CheckedShift<'a> {
    pub(crate) operation: CheckedOperation,
    pub(crate) ty: &'a ResolvedType,
    pub(crate) option: EnumId,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum FunctionDeclaration<'a> {
    Defined(&'a FunctionDef),
    Extern(&'a ExternFunctionDecl),
    Uninstantiated,
}

impl<'a> ValidatedProgram<'a> {
    pub(crate) fn body_ast(
        &self,
        id: crate::types::BodyId,
    ) -> (&[crate::ast::Parameter], &crate::ast::BlockStatement) {
        use crate::types::{BodyId, BodyOwner};
        match id {
            BodyId::Function(BodyOwner::Concrete(owner)) => {
                let FunctionDeclaration::Defined(function) = self.function(owner) else {
                    unreachable!("emitted body has a definition")
                };
                (&function.params, &function.body)
            }
            BodyId::Literal { site, .. } => {
                let parent = self.body_analysis(id).unwrap().parent.unwrap();
                let (_, block) = self.body_ast(parent);
                crate::semantic::body_expressions(block)
                    .into_iter()
                    .find_map(|expression| {
                        if expression.span() == site
                            && let crate::ast::Expression::FunctionLiteral { params, body, .. } =
                                expression
                        {
                            Some((params.as_slice(), body))
                        } else {
                            None
                        }
                    })
                    .expect("literal body belongs to its recorded parent")
            }
            _ => unreachable!("declaration bodies are never emitted"),
        }
    }

    pub(crate) fn emission_body_models(&self) -> impl Iterator<Item = &SemanticModel> {
        self.body_models()
            .chain(self.body_models().flat_map(|model| {
                model.literal_body_models().filter_map(|(id, model)| {
                    matches!(id.owner(), crate::types::BodyOwner::Concrete(_)).then_some(model)
                })
            }))
    }

    pub(crate) fn body_uses<'s, T: 's, I: IntoIterator<Item = (Span, T)> + 's>(
        &'s self,
        sites: impl Fn(&'s SemanticModel) -> I + 's,
    ) -> impl Iterator<Item = ((crate::types::BodyId, Span), T)> + 's {
        use crate::types::{BodyId, BodyOwner};
        let mut uses: Vec<_> = self
            .source_uses(sites(&self.semantic))
            .map(|((id, site), value)| ((BodyId::Function(BodyOwner::Concrete(id)), site), value))
            .collect();
        for (&id, model) in &self.bodies {
            uses.extend(
                sites(model).into_iter().map(|(site, value)| {
                    ((BodyId::Function(BodyOwner::Concrete(id)), site), value)
                }),
            );
        }
        for model in self.body_models() {
            for (id, model) in model
                .literal_body_models()
                .filter(|(id, _)| matches!(id.owner(), BodyOwner::Concrete(_)))
            {
                uses.extend(
                    sites(model)
                        .into_iter()
                        .map(|(site, value)| ((id, site), value)),
                );
            }
        }
        uses.into_iter()
    }
    pub fn literal_body_at(
        &self,
        parent: crate::types::BodyId,
        site: Span,
    ) -> Option<crate::types::BodyId> {
        self.body_analysis(parent)?
            .children
            .iter()
            .find_map(|&(creation, child)| (creation == site).then_some(child))
    }

    pub(crate) fn has_literal_bodies(&self) -> bool {
        self.semantic.has_literal_bodies()
    }

    pub(crate) fn has_callables(&self) -> bool {
        self.has_literal_bodies()
            || self.defined_functions().any(|(id, _)| {
                self.function_signature(id)
                    .params
                    .iter()
                    .any(|parameter| matches!(parameter.ty, ResolvedType::Function { .. }))
            })
    }

    pub fn callback_arguments(&self) -> Vec<(BodyId, Span, FunctionId)> {
        self.semantic.callback_arguments()
    }

    pub(crate) fn callback_argument_at(&self, body: BodyId, site: Span) -> Option<FunctionId> {
        self.body_analysis(body)?
            .callback_arguments
            .iter()
            .find_map(|&(span, function)| (span == site).then_some(function))
    }

    /// 同梱の `alloc` の呼び出し・計画・記録を照合し、食い違いがあれば生成前に中止します。
    pub(crate) fn check_alloc_plans(&self) {
        if !self.semantic.uses_bundled_alloc() {
            return;
        }
        self.semantic.check_fixed_sites();
        let elements = self.body_uses(|model| {
            model.bounds_sites().iter().filter_map(|(site, bounds)| {
                matches!(
                    bounds,
                    BoundsSite::Runtime {
                        length: BoundsLength::Buffer(_),
                        ..
                    }
                )
                .then_some((*site, BufferAccess::Element))
            })
        });
        let ranges = self.body_uses(|model| {
            model
                .buffer_borrow_sites()
                .map(|site| (site, BufferAccess::Range))
        });
        let quantities = self.semantic.concrete_bodies().flat_map(|(body, _)| {
            self.buffer_quantity_sites(body)
                .map(move |(site, access)| ((body, site), access))
        });
        let mut planned = HashMap::new();
        for (key, access) in elements.chain(ranges).chain(quantities) {
            assert!(
                planned.insert(key, access).is_none(),
                "internal error: duplicate buffer access plan"
            );
        }
        let recorded: HashMap<_, _> = self
            .semantic
            .concrete_bodies()
            .flat_map(|(body, facts)| {
                facts
                    .buffer_accesses
                    .iter()
                    .map(move |(&site, &access)| ((body, site), access))
            })
            .collect();
        assert_eq!(
            recorded, planned,
            "internal error: inconsistent buffer access plans"
        );
    }

    fn buffer_quantity_sites(&self, body: BodyId) -> impl Iterator<Item = (Span, BufferAccess)> {
        let facts = self.body_analysis(body).expect("body has an analysis");
        crate::semantic::body_expressions(self.body_ast(body).1)
            .into_iter()
            .filter_map(move |expression| {
                let crate::ast::Expression::MemberAccess { object, member, .. } = expression else {
                    return None;
                };
                let mut types = facts.expression_types.iter();
                let access = types.find_map(|(span, ty)| {
                    let quantity = || self.semantic.buffer_quantity(ty, &member.value);
                    (*span == object.span()).then(quantity).flatten()
                })?;
                Some((expression.span(), access))
            })
    }

    #[cfg(test)]
    pub(crate) fn body_mut(&mut self, id: Option<FunctionId>) -> &mut SemanticModel {
        id.and_then(|id| self.bodies.get_mut(&id))
            .unwrap_or(&mut self.semantic)
    }

    pub(crate) fn alloc_leaf(&self, id: FunctionId) -> Option<AllocLeaf> {
        self.semantic.alloc_leaf(id)
    }

    pub(crate) fn fixed_site(
        &self,
        body: BodyId,
        call: Span,
    ) -> Option<crate::semantic::FixedSite> {
        self.semantic.fixed_site(body, call)
    }

    pub(crate) fn in_fixed_capacity(&self, body: BodyId, site: Span) -> bool {
        self.body_analysis(body)
            .is_some_and(|facts| facts.in_fixed_capacity(site))
    }

    pub(crate) fn alloc_type(&self, id: StructId) -> Option<AllocType> {
        self.semantic.alloc_type(id)
    }

    pub(crate) fn array_type(&self, id: StructId) -> Option<(ArrayType, &ResolvedType)> {
        self.semantic.array_type(id)
    }

    pub(crate) fn array_leaf(
        &self,
        id: FunctionId,
    ) -> Option<(crate::types::ArrayLeaf, &ResolvedType)> {
        self.semantic.array_leaf(id)
    }

    pub(crate) fn buffer_access(&self, body: BodyId, site: Span) -> Option<BufferAccess> {
        self.body_analysis(body)?
            .buffer_accesses
            .get(&site)
            .copied()
    }

    pub fn body_analysis(&self, id: crate::types::BodyId) -> Option<&crate::types::BodyAnalysis> {
        self.semantic.body_analysis(id)
    }

    /// 通常関数・具体化済み関数・無名関数の本体に属する伝播情報を返します。
    /// 汎用宣言だけの本体は対象外です。
    pub fn propagation_at(
        &self,
        body: crate::types::BodyId,
        site: Span,
    ) -> Option<&crate::types::PropagationSite> {
        self.body_analysis(body)?
            .propagations
            .iter()
            .find_map(|(span, proof)| (*span == site).then_some(proof))
    }

    pub fn propagation_evaluation_at(
        &self,
        body: crate::types::BodyId,
        site: Span,
    ) -> Option<&crate::types::PropagationEvaluationPlan> {
        self.body_semantics(body)?
            .propagation_evaluation_at(site)
            .filter(|plan| plan.body == body)
    }

    pub fn body_evaluation_temp_requests(
        &self,
        body: crate::types::BodyId,
    ) -> Option<Vec<&EvaluationTempRequest>> {
        let model = self.body_semantics(body)?;
        let (_, block) = self.body_ast(body);
        Some(
            model
                .evaluation_temp_requests()
                .iter()
                .filter(|request| {
                    block.token.span.start <= request.key.owner.start
                        && request.key.owner.end <= block.close.end
                })
                .collect(),
        )
    }

    pub(crate) fn iterator_foreach_at(
        &self,
        body: BodyId,
        site: Span,
    ) -> Option<&crate::types::IteratorForEachPlan> {
        self.body_semantics(body)?
            .iterator_foreach_at(site)
            .filter(|plan| plan.body == body)
    }

    pub(crate) fn body_semantics(&self, id: crate::types::BodyId) -> Option<&SemanticModel> {
        let crate::types::BodyOwner::Concrete(owner) = id.owner() else {
            return None;
        };
        self.body_analysis(id)?;
        let model = self.body(Some(owner));
        match id {
            crate::types::BodyId::Function(_) => Some(model),
            crate::types::BodyId::Literal { .. } => model.literal_model(id),
        }
    }

    pub fn closure_creation_at(
        &self,
        parent: crate::types::BodyId,
        site: Span,
    ) -> Option<&crate::types::ClosureCreationPlan> {
        self.body_semantics(parent)?
            .closure_creation_at(site)
            .filter(|plan| plan.parent == parent)
    }

    pub(crate) fn body_standard_result(
        &self,
        body: crate::types::BodyId,
    ) -> Option<StandardResult> {
        use crate::types::{BodyId, BodyOwner};
        match body {
            BodyId::Function(BodyOwner::Concrete(id)) => self.standard_result_of_id(id),
            BodyId::Literal { .. } => self.body_analysis(body)?.standard_result,
            _ => None,
        }
    }

    pub fn standard_result_of_id(&self, id: FunctionId) -> Option<StandardResult> {
        self.body(Some(id)).standard_result_of_id(id)
    }

    pub(crate) fn function(&self, id: FunctionId) -> FunctionDeclaration<'a> {
        self.functions[id.0]
    }

    pub(crate) fn function_signature(&self, id: FunctionId) -> &FunctionSignature {
        &self.semantic.signatures[id.0]
    }

    /// Returns the checked bundled io leaf for a function in this program.
    pub fn io_leaf(&self, function_id: FunctionId) -> Option<IoLeaf> {
        self.semantic.io_leaf(function_id)
    }

    pub(crate) fn format_plan(
        &self,
        id: FunctionId,
    ) -> Option<&crate::io_format::spec::FormatPlan> {
        let index = *self.format_indices.get(&id)?;
        Some(&self.formats.as_ref()?.helpers[index].plan)
    }

    pub(crate) fn checked_shift(&self, id: FunctionId) -> Option<CheckedShift<'_>> {
        let checked = self.checked?;
        let FunctionDeclaration::Defined(function) = self.function(id) else {
            return None;
        };
        if Some(function.module) != checked.helper_module {
            return None;
        }
        let (stem, _) = function.name.value.split_once('_')?;
        let operation = match stem {
            "shl" => CheckedOperation::Shl,
            "shr" => CheckedOperation::Shr,
            _ => return None,
        };

        let signature = self.function_signature(id);
        let ([left, right], ResolvedType::Enum(option)) =
            (signature.params.as_slice(), &signature.return_type)
        else {
            unreachable!("checked shift must have two parameters and return std.Option");
        };
        let ty = &left.ty;
        assert!(
            ty.is_integer()
                && left == right
                && left.passing == ParameterPassing::Value
                && function.name.value == operation.function_name(ty),
            "checked shift parameter types must match the attached helper name"
        );

        let source = &self.program.enums[self.enum_source_index(*option)];
        let schema = self.enum_schema(*option);
        assert!(
            source.module == checked.standard_module
                && source.name.value == "Option"
                && schema
                    .variant("None")
                    .is_some_and(|none| none.payload.is_empty())
                && matches!(schema.variant("Some").map(|some| some.payload.as_slice()),
                    Some([payload]) if payload.ty == *ty),
            "checked shift must return the bundled std.Option of its operand type"
        );
        Some(CheckedShift {
            operation,
            ty,
            option: *option,
        })
    }

    pub(crate) fn defined_functions(
        &self,
    ) -> impl Iterator<Item = (FunctionId, &'a FunctionDef)> + '_ {
        self.functions
            .iter()
            .enumerate()
            .filter_map(|(index, declaration)| match declaration {
                FunctionDeclaration::Defined(body) => Some((FunctionId(index), *body)),
                FunctionDeclaration::Extern(_) | FunctionDeclaration::Uninstantiated => None,
            })
    }

    pub(crate) fn extern_functions(
        &self,
    ) -> impl Iterator<Item = (FunctionId, &'a ExternFunctionDecl)> + '_ {
        self.functions
            .iter()
            .enumerate()
            .filter_map(|(index, declaration)| match declaration {
                FunctionDeclaration::Extern(extern_decl) => Some((FunctionId(index), *extern_decl)),
                FunctionDeclaration::Defined(_) | FunctionDeclaration::Uninstantiated => None,
            })
    }

    pub(crate) fn is_extern(&self, id: FunctionId) -> bool {
        matches!(self.functions[id.0], FunctionDeclaration::Extern(_))
    }

    pub(crate) fn extern_c_layout(
        &self,
        id: FunctionId,
    ) -> Option<&crate::semantic::extern_buffers::ExternCLayout> {
        self.semantic
            .extern_layouts
            .get(&self.canonical_function(id))
    }

    /// ポインターを受け取る公開関数は、C から呼ばれる入口と本体に分けて出力します。
    pub(crate) fn needs_export_entry(&self, id: FunctionId) -> bool {
        matches!(self.function(id), FunctionDeclaration::Defined(function) if function.export.is_some())
            && self
                .function_signature(id)
                .params
                .iter()
                .any(|parameter| parameter.passing != ParameterPassing::Value)
    }

    pub(crate) fn export_entries(
        &self,
    ) -> impl Iterator<Item = (FunctionId, &'a FunctionDef)> + '_ {
        self.defined_functions()
            .filter(|(id, _)| self.needs_export_entry(*id))
    }

    pub(crate) fn received_length_casts(&self) -> impl Iterator<Item = CastPlan> + '_ {
        use crate::semantic::extern_buffers::ExternCParameter;
        self.export_entries()
            .filter_map(|(id, _)| self.extern_c_layout(id))
            .flat_map(|layout| &layout.parameters)
            .filter_map(|parameter| match parameter {
                ExternCParameter::Length { ty, .. } => Some(CastPlan::received_length(ty)),
                _ => None,
            })
    }

    pub(crate) fn lowers_extern_call(&self, id: FunctionId) -> bool {
        self.is_extern(id)
            && (self.extern_c_layout(id).is_some()
                || self
                    .function_signature(id)
                    .params
                    .iter()
                    .any(|param| param.ty == ResolvedType::Str))
    }

    pub(crate) fn function_count(&self) -> usize {
        self.functions.len()
    }

    pub(crate) fn is_instance(&self, id: FunctionId) -> bool {
        id.0 >= self.program.functions.len() + self.program.extern_functions.len()
    }

    pub(crate) fn is_impl(&self, id: FunctionId) -> bool {
        self.program
            .functions
            .get(id.0)
            .is_some_and(|function| matches!(function.owner, FunctionOwner::Impl(_)))
    }

    /// root module のトップレベルに定義した `main`。型引数付き・非 root・`#[export]` の `main` は意味解析が拒否する。
    pub(crate) fn is_public_main(&self, id: FunctionId) -> bool {
        !self.is_instance(id)
            && matches!(
                self.functions[id.0],
                FunctionDeclaration::Defined(function)
                    if function.owner == FunctionOwner::TopLevel
                        && function.module == ModuleId(0)
                        && function.name.value == "main"
            )
    }

    pub(crate) fn has_instances(&self) -> bool {
        self.functions.len() > self.program.functions.len() + self.program.extern_functions.len()
    }

    pub(crate) fn body(&self, id: Option<FunctionId>) -> &SemanticModel {
        id.and_then(|id| self.bodies.get(&id))
            .unwrap_or(&self.semantic)
    }

    fn body_at(&self, site: Span) -> &SemanticModel {
        self.body(self.source_function_at(site))
    }

    pub(crate) fn body_models(&self) -> impl Iterator<Item = &SemanticModel> {
        std::iter::once(&self.semantic).chain(self.bodies.values())
    }

    pub(crate) fn function_uses<'s, T, I>(
        &'s self,
        sites: impl Fn(&'s SemanticModel) -> I + 's,
    ) -> impl Iterator<Item = ((FunctionId, Span), T)> + 's
    where
        T: 's,
        I: IntoIterator<Item = (Span, T)> + 's,
    {
        self.source_uses(sites(&self.semantic))
            .chain(self.bodies.iter().flat_map(move |(&id, body)| {
                sites(body)
                    .into_iter()
                    .map(move |(site, value)| ((id, site), value))
            }))
    }

    // 通常関数の意味表をSpanで引けるように、元ソースの重ならない範囲を使う。
    pub(crate) fn source_function_at(&self, site: Span) -> Option<FunctionId> {
        let index = self
            .source_body_ranges
            .partition_point(|(span, _)| span.start <= site.start);
        let (span, id) = self.source_body_ranges.get(index.checked_sub(1)?)?;
        (site.end <= span.end).then_some(*id)
    }

    pub(crate) fn evaluation_plan_uses(
        &self,
    ) -> impl Iterator<Item = ((crate::types::BodyId, Span), EvaluationPlanKind)> + '_ {
        self.function_uses(SemanticModel::evaluation_plan_sites)
            .map(|((id, site), kind)| {
                (
                    (
                        crate::types::BodyId::Function(crate::types::BodyOwner::Concrete(id)),
                        site,
                    ),
                    kind,
                )
            })
            .chain(self.body_models().flat_map(|model| {
                model.literal_body_models().flat_map(|(body, model)| {
                    model
                        .evaluation_plan_sites()
                        .map(move |(site, kind)| ((body, site), kind))
                })
            }))
    }

    pub(crate) fn source_uses<T>(
        &self,
        sites: impl IntoIterator<Item = (Span, T)>,
    ) -> impl Iterator<Item = ((FunctionId, Span), T)> {
        sites.into_iter().map(|(span, value)| {
            let id = self
                .source_function_at(span)
                .expect("site belongs to a function");
            ((id, span), value)
        })
    }

    pub fn parameter_passing_at(&self, declaration: Span) -> Option<ParameterPassing> {
        self.body_at(declaration).parameter_passing_at(declaration)
    }

    pub fn reference_parameter_use_at(&self, site: Span) -> Option<ReferenceParameterUse> {
        self.body_at(site).reference_parameter_use_at(site)
    }

    pub fn reference_argument_at(&self, site: Span) -> Option<&ReferenceArgument> {
        self.body_at(site).reference_argument_at(site)
    }

    pub fn body_implicit_reference_at(
        &self,
        body: crate::types::BodyId,
        key: CallOperandKey,
    ) -> Option<(&ReferenceArgument, &EvaluationPlan)> {
        let model = self.body_semantics(body)?;
        self.body_analysis(body)?
            .calls
            .iter()
            .find(|(site, _)| *site == key.call)?;
        Some((
            model.implicit_reference_at(key)?,
            model.implicit_reference_plan_at(key)?,
        ))
    }

    pub fn bounds_site_at(&self, span: Span) -> Option<&BoundsSite> {
        self.body_at(span).bounds_site_at(span)
    }

    pub fn bounds_sites(&self) -> &[(Span, BoundsSite)] {
        self.semantic.bounds_sites()
    }

    pub(crate) fn used_types_of_id(&self, id: FunctionId) -> &[ResolvedType] {
        self.body(Some(id)).used_types_of_id(id)
    }

    pub fn used_types_of(&self, name_span: Span) -> &[ResolvedType] {
        self.body_at(name_span).used_types_of(name_span)
    }

    pub fn call_function_at(&self, call: Span) -> Option<FunctionId> {
        self.body_at(call).call_function_at(call)
    }

    pub fn struct_literal_at(&self, literal: Span) -> Option<StructId> {
        self.body_at(literal).struct_literal_at(literal)
    }

    pub fn constructor_at(&self, site: Span) -> Option<ConstructorSite> {
        self.body_at(site).constructor_at(site)
    }

    /// 同一siteの用途別完成計画です。順序化が不要なら空になります。
    pub fn evaluation_plans_at(&self, site: Span) -> &[EvaluationPlan] {
        self.body_at(site).evaluation_plans_at(site)
    }

    pub fn match_at(&self, site: Span) -> Option<&MatchSite> {
        self.body_at(site).match_at(site)
    }

    pub fn match_plan_at(&self, site: Span) -> Option<&MatchPlan> {
        self.body_at(site).match_plan_at(site)
    }

    pub fn foreach_plan_at(&self, site: Span) -> Option<&crate::types::ForEachPlan> {
        self.body_at(site).foreach_plan_at(site)
    }

    pub fn binding_declaration_at(&self, usage: Span) -> Option<Span> {
        self.body_at(usage).binding_declaration_at(usage)
    }

    /// 全計画の位置と種類です。codegenが描画し忘れた計画を検出するために使います。
    pub fn evaluation_plan_sites(&self) -> impl Iterator<Item = (Span, EvaluationPlanKind)> + '_ {
        self.semantic.evaluation_plan_sites()
    }

    /// 追加のstorage要求だけを返します。Legacy参照は既存計画の要求を再利用します。
    pub fn evaluation_temp_requests(&self) -> &[EvaluationTempRequest] {
        self.semantic.evaluation_temp_requests()
    }

    pub fn float_emission_at(&self, literal: Span) -> FloatEmission {
        self.body_at(literal).float_emission_at(literal)
    }
    pub fn float_plan_at(&self, site: Span) -> Option<&FloatPlan> {
        self.body_at(site).float_plan_at(site)
    }
    pub fn float_operation_sites(&self) -> &[(Span, FloatPlan)] {
        self.semantic.float_operation_sites()
    }

    /// 1 つの演算式のbitwise計画を返します。計画が付かない演算には `None` を返します。
    pub fn bitwise_plan_at(&self, site: Span) -> Option<&BitwisePlan> {
        self.body_at(site).bitwise_plan_at(site)
    }

    /// 出現位置つきの全bitwise計画を返します。
    pub fn bitwise_operation_sites(&self) -> &[(Span, BitwisePlan)] {
        self.semantic.bitwise_operation_sites()
    }

    /// 1 つの組み込み呼び出しの折り返し計画を返します。計画が付かない式には `None` を返します。
    pub fn wrapping_plan_at(&self, site: Span) -> Option<&WrappingPlan> {
        self.body_at(site).wrapping_plan_at(site)
    }

    /// 出現位置つきの全折り返し計画を返します。
    pub fn wrapping_operation_sites(&self) -> &[(Span, WrappingPlan)] {
        self.semantic.wrapping_operation_sites()
    }

    pub fn program(&self) -> &'a Program {
        self.program
    }

    pub fn emission_for(&self, span: Span) -> IntegerEmission {
        self.body_at(span).emission_for(span)
    }

    pub fn resolved_type_at(&self, declaration: Span) -> &ResolvedType {
        self.body_at(declaration).resolved_type_at(declaration)
    }

    pub fn cast_plan_at(&self, cast: Span) -> &CastPlan {
        self.body_at(cast).cast_plan_at(cast)
    }

    pub fn integer_cast_pairs(&self) -> Vec<CastPlan> {
        unique_plans(
            self.emission_body_models()
                .flat_map(SemanticModel::integer_cast_pairs)
                .chain(self.received_length_casts()),
        )
    }

    pub fn cast_operation_sites(&self) -> &[(Span, CastPlan)] {
        self.semantic.cast_operation_sites()
    }

    pub(crate) fn uses_c_int(&self, keep_set: &crate::reachability::KeepSet) -> bool {
        use crate::types::{BodyId, BodyOwner};
        let signature_uses_c_int = |signature: &FunctionSignature| {
            signature.return_type.contains_c_int()
                || signature
                    .params
                    .iter()
                    .any(|param| param.ty.contains_c_int())
        };
        if self.defined_functions().any(|(id, _)| {
            keep_set.keeps_function(id) && signature_uses_c_int(self.function_signature(id))
        }) || self.extern_functions().any(|(id, _)| {
            self.canonical_function(id) == id
                && keep_set.keeps_extern(id)
                && (signature_uses_c_int(self.function_signature(id))
                    || self.extern_c_layout(id).is_some_and(|layout| {
                        layout.parameters.iter().any(|parameter| {
                            matches!(
                                parameter,
                                crate::semantic::extern_buffers::ExternCParameter::Length { ty, .. }
                                    if ty.is_c_int()
                            )
                        })
                    }))
        }) {
            return true;
        }
        if self.semantic.declaration_sites().iter().any(|(span, ty)| {
            ty.contains_c_int()
                && self.source_function_at(*span).is_some_and(|id| {
                    keep_set.keeps_body(BodyId::Function(BodyOwner::Concrete(id)))
                })
        }) || self.bodies.iter().any(|(&id, model)| {
            keep_set.keeps_body(BodyId::Function(BodyOwner::Concrete(id)))
                && model
                    .declaration_sites()
                    .iter()
                    .any(|(_, ty)| ty.contains_c_int())
        }) || self.body_models().any(|model| {
            model.literal_body_models().any(|(body_id, body_model)| {
                matches!(body_id.owner(), BodyOwner::Concrete(_))
                    && keep_set.keeps_body(body_id)
                    && body_model
                        .declaration_sites()
                        .iter()
                        .any(|(_, ty)| ty.contains_c_int())
            })
        }) {
            return true;
        }
        self.body_uses(|body| {
            body.cast_operation_sites()
                .iter()
                .map(|(span, plan)| (*span, plan))
        })
        .any(|((body, _), plan)| {
            keep_set.keeps_body(body) && (plan.source.is_c_int() || plan.target.is_c_int())
        })
    }

    /// 1 つの演算式の検査計画を返します。計画が付かない演算（浮動小数・比較・論理）には
    /// `None` を返します。
    pub fn arithmetic_plan_at(&self, site: Span) -> Option<&ArithmeticPlan> {
        self.body_at(site).arithmetic_plan_at(site)
    }

    /// 使われた検査計画を、重複を除いた決定的な順序で返します。
    pub fn checked_operations(&self) -> Vec<ArithmeticPlan> {
        unique_plans(
            self.emission_body_models()
                .flat_map(SemanticModel::checked_operations),
        )
    }

    /// 出現位置つきの全検査計画を返します。
    pub fn checked_operation_sites(&self) -> &[(Span, ArithmeticPlan)] {
        self.semantic.checked_operation_sites()
    }

    /// 受理済みの配列型代入の計画を返します。配列型でない代入には `None` を返します。
    pub fn array_assignment_at(&self, assignment: Span) -> Option<&ArrayAssignPlan> {
        self.body_at(assignment).array_assignment_at(assignment)
    }

    /// 受理済みの配列型代入を、位置と計画の組として列挙します。
    pub fn array_assignment_sites(&self) -> &[(Span, ArrayAssignPlan)] {
        self.semantic.array_assignment_sites()
    }

    /// 実引数または`return`の値に書かれた最も外側の配列リテラルの計画を返します。
    /// それ以外の位置の配列リテラルには`None`を返します。
    pub fn array_literal_value_at(&self, literal: Span) -> Option<&ArrayLiteralValuePlan> {
        self.body_at(literal).array_literal_value_at(literal)
    }

    /// 値位置の配列リテラルを、位置と計画の組として列挙します。
    pub fn array_literal_value_sites(&self) -> &[(Span, ArrayLiteralValuePlan)] {
        self.semantic.array_literal_value_sites()
    }

    /// 関数呼出しを起点とする最大のアクセス列の計画を返します。
    /// 対象でない式や、アクセスを伴わない呼出しには `None` を返します。
    pub fn call_result_at(&self, chain: Span) -> Option<&CallResultPlan> {
        self.body_at(chain).call_result_at(chain)
    }

    /// 関数呼出しを起点とする最大のアクセス列を、位置と計画の組として列挙します。
    pub fn call_result_sites(&self) -> &[(Span, CallResultPlan)] {
        self.semantic.call_result_sites()
    }

    pub(crate) fn struct_source_index(&self, id: StructId) -> usize {
        self.semantic.struct_source_index(id)
    }

    pub(crate) fn enum_source_index(&self, id: EnumId) -> usize {
        self.semantic.enum_source_index(id)
    }

    pub(crate) fn singleton_struct_id(&self, source_index: usize) -> Option<StructId> {
        self.semantic.singleton_struct_id(source_index)
    }

    pub(crate) fn singleton_enum_id(&self, source_index: usize) -> Option<EnumId> {
        self.semantic.singleton_enum_id(source_index)
    }

    /// Cが完全型を要求する依存順で、struct・enum・配列wrapperの定義を返します。
    pub fn type_definitions(&self) -> &[TypeDefinition] {
        self.semantic.type_definitions()
    }

    pub fn enums(&self) -> &[EnumSchema] {
        self.semantic.enums()
    }

    pub fn enum_schema(&self, id: EnumId) -> &EnumSchema {
        self.semantic.enum_schema(id)
    }

    pub(crate) fn nullable_opaque_return(
        &self,
        id: FunctionId,
    ) -> Option<crate::semantic::NullableOpaqueReturn> {
        self.semantic
            .nullable_opaque_return(self.canonical_function(id))
    }

    pub(crate) fn opaque_types(&self) -> Vec<(crate::types::OpaqueTypeId, &str)> {
        self.semantic.opaque_types()
    }

    pub(crate) fn opaque_name(&self, id: crate::types::OpaqueTypeId) -> &str {
        self.semantic.opaque_name(id)
    }

    pub fn struct_name(&self, id: StructId) -> &str {
        &self.semantic.struct_schema(id).name
    }

    pub fn struct_fields(&self, id: StructId) -> &[ResolvedStructField] {
        &self.semantic.struct_schema(id).fields
    }

    /// 生成Cが文字列の型定義を必要とするかを返します。
    pub fn uses_strings(&self) -> bool {
        self.emission_body_models().any(SemanticModel::uses_strings)
            || self
                .type_definitions()
                .iter()
                .any(|definition| match definition {
                    TypeDefinition::Struct(id) => self
                        .struct_fields(*id)
                        .iter()
                        .any(|field| field.ty.contains_str()),
                    TypeDefinition::Enum(id) => self
                        .enum_schema(*id)
                        .variants
                        .iter()
                        .flat_map(|variant| &variant.payload)
                        .any(|payload| payload.ty.contains_str()),
                    TypeDefinition::Array(ty)
                    | TypeDefinition::Tuple(ty)
                    | TypeDefinition::Slice(ty) => ty.contains_str(),
                })
    }

    pub fn is_merged_extern(&self, id: FunctionId) -> bool {
        self.semantic.is_merged_extern(id)
    }

    pub fn canonical_function(&self, id: FunctionId) -> FunctionId {
        self.semantic.canonical_function(id)
    }
}

fn unique_plans<T: PartialEq>(plans: impl Iterator<Item = T>) -> Vec<T> {
    let mut unique = Vec::new();
    for plan in plans {
        if !unique.contains(&plan) {
            unique.push(plan);
        }
    }
    unique
}

/// 検証を実行する唯一の構築経路です。
///
/// 構文診断が0件であることを前提とします。診断が1件でもあれば部分的な結果を外へ出しません。
/// 診断のある入力から取り出せる中途半端な結果は、生成側が使えないためです。
pub fn validate_program(program: &Program) -> Result<ValidatedProgram<'_>, Vec<Diagnostic>> {
    analyze_program(program, None, None)
}

pub(crate) fn requires_function_instances(program: &Program) -> bool {
    requires_function_instances_except(program, None)
}

fn requires_function_instances_except(
    program: &Program,
    excluded_declaration_module: Option<ModuleId>,
) -> bool {
    program.functions.iter().any(|function| {
        !function.type_parameters.is_empty() && Some(function.module) != excluded_declaration_module
    }) || has_generic_calls(program)
}

pub(crate) fn analyze_program<'a>(
    program: &'a Program,
    checked: Option<CheckedOperations>,
    locate: Option<&dyn Fn(Span) -> String>,
) -> Result<ValidatedProgram<'a>, Vec<Diagnostic>> {
    analyze_program_with_sources(program, checked, locate, None, None)
}

#[cfg(test)]
pub(crate) fn analyze_loaded(
    loaded: &mut crate::modules::LoadedProgram,
    bundled: Option<crate::modules::BundledStd>,
) -> Result<ValidatedProgram<'_>, Vec<Diagnostic>> {
    let (checked, formats) = bundled
        .map(|std| crate::attach_helpers(loaded, std))
        .unzip();
    analyze_program_with_sources(
        &loaded.program,
        checked,
        None,
        Some(&loaded.sources),
        formats.as_ref(),
    )
}

pub(crate) fn analyze_program_with_sources<'a>(
    program: &'a Program,
    checked: Option<CheckedOperations>,
    locate: Option<&dyn Fn(Span) -> String>,
    sources: Option<&crate::source_map::SourceMap>,
    formats: Option<&crate::io_format::SharedFormats>,
) -> Result<ValidatedProgram<'a>, Vec<Diagnostic>> {
    let (semantic, bodies, instances) = if requires_function_instances(program) {
        let switched_by_bundled_std = checked.is_some_and(|std| {
            !requires_function_instances_except(program, Some(std.standard_module))
        });
        let analysis = analyze_function_instances_with_sources(
            program,
            checked,
            locate,
            sources,
            formats,
            switched_by_bundled_std,
        )?;
        (analysis.semantic, analysis.bodies, analysis.declarations)
    } else {
        (
            analyze_for_compilation_with_sources(program, checked, sources, formats)?,
            BTreeMap::new(),
            Vec::new(),
        )
    };
    assert!(
        program.functions.iter().all(|function| function
            .params
            .iter()
            .all(|parameter| parameter.length_of.is_none())),
        "length parameters of exports are bound before the analysis or rejected by it"
    );
    let functions = program
        .functions
        .iter()
        .map(|function| {
            if function.type_parameters.is_empty() {
                FunctionDeclaration::Defined(function)
            } else {
                FunctionDeclaration::Uninstantiated
            }
        })
        .chain(
            program
                .extern_functions
                .iter()
                .map(FunctionDeclaration::Extern),
        )
        .chain(
            instances
                .into_iter()
                .map(|id| FunctionDeclaration::Defined(&program.functions[id.0])),
        )
        .collect();
    let mut source_body_ranges: Vec<_> = program
        .functions
        .iter()
        .enumerate()
        .filter(|(_, function)| function.type_parameters.is_empty())
        .map(|(index, function)| {
            (
                Span::new(function.token.span.start, function.body.close.end),
                FunctionId(index),
            )
        })
        .collect();
    source_body_ranges.sort_by_key(|(span, _)| span.start);
    let format_indices = formats
        .into_iter()
        .flat_map(|calls| calls.helpers.iter().enumerate())
        .filter_map(|(index, helper)| Some((semantic.format_target(&helper.name)?, index)))
        .collect();
    let validated = ValidatedProgram {
        program,
        formats: formats.cloned(),
        format_indices,
        semantic,
        bodies,
        functions,
        source_body_ranges,
        checked,
    };
    validated.check_alloc_plans();
    validated.check_string_plans();
    Ok(validated)
}

#[cfg(test)]
#[path = "validated/builtin_bounds_tests.rs"]
mod builtin_bounds_tests;

#[cfg(test)]
#[path = "validated/postfix_propagation_tests.rs"]
mod postfix_propagation_tests;

#[cfg(test)]
#[path = "validated/propagation_evaluation_tests.rs"]
mod propagation_evaluation_tests;

#[cfg(test)]
#[path = "validated/value_if_evaluation_tests.rs"]
mod value_if_evaluation_tests;

#[cfg(test)]
mod tests {

    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::types::{FloatOp, FloatWidth, IntWidth, TypeDefinition};

    #[test]
    fn generic_call_gate_uses_the_callers_module_inside_function_literals() {
        use crate::modules::{InMemoryModuleSource, load_program};

        for (call, expected) in [
            ("local(1)", true),
            ("support.visible(1)", true),
            ("support.hidden(1)", false),
            ("visible(1)", false),
        ] {
            let mut modules = InMemoryModuleSource::new();
            modules.add_file("main.cyt", "import caller; fn main() {}");
            modules.add_file(
                "caller.cyt",
                format!(
                    "import support; fn local<T>(x: T) {{}} \
                     fn run(local: fn(i32) -> Unit) {{ let f = fn() -> Unit {{ {call}; }}; }}"
                ),
            );
            modules.add_file(
                "support.cyt",
                "pub fn visible<T>(x: T) {} fn hidden<T>(x: T) {}",
            );
            let loaded = load_program("main.cyt", &modules).unwrap();
            assert_eq!(has_generic_calls(&loaded.program), expected, "{call}");
        }
    }

    #[test]
    fn callback_selection_is_pure_in_ordered_and_propagating_arguments() {
        use crate::types::{BodyOwner, EvaluationPlan, EvaluationTempKind, PropagationAction};
        for first in ["before()", "fallible()?"] {
            let call = format!("install({first}, handler, &mut states[index()], after())");
            for wrapper in [
                format!(
                    "fn caller(states: &mut [i32; 2]) -> std.Option<i32> {{ {call}; return std.Option::<i32>::Some(0); }}"
                ),
                format!(
                    "fn caller<T>(states: &mut [i32; 2], value: T) -> std.Option<i32> {{ {call}; return std.Option::<i32>::Some(0); }} fn entry(states: &mut [i32; 2]) {{ caller::<bool>(&mut states, false); }}"
                ),
                format!(
                    "fn invoke(f: fn() -> std.Option<i32>) {{ f(); }} fn caller() {{ invoke(fn() -> std.Option<i32> {{ let mut states: [i32; 2] = [0, 0]; {call}; return std.Option::<i32>::Some(0); }}); }}"
                ),
            ] {
                let source = format!(
                    r#"
                extern "C" fn install(a: i32, cb: fn(&mut i32) -> Unit, #[callback_data(cb)] state: &mut i32, b: i32);
                #[callback] fn handler(state: &mut i32) {{ while true {{}} }}
                fn before() -> i32 {{ return 1; }}
                fn fallible() -> std.Option<i32> {{ return std.Option::<i32>::None(); }}
                fn index() -> i32 {{ return 0; }}
                fn after() -> i32 {{ return 2; }}
                {wrapper}
            "#
                );
                let mut files = crate::modules::InMemoryModuleSource::new();
                files.add_file("root.cyt", &source);
                let (mut loaded, standard) =
                    crate::modules::load_for_compilation("root.cyt", &files).unwrap();
                let validated = analyze_loaded(&mut loaded, standard)
                    .unwrap_or_else(|d| panic!("{source}\n{d:?}"));
                let start = source.find(&call).unwrap();
                let site = Span::new(start, start + call.len());
                let selected = validated.callback_arguments();
                let mut concrete = 0;
                for (body, callback, _) in selected {
                    if !matches!(body.owner(), BodyOwner::Concrete(_)) {
                        continue;
                    }
                    concrete += 1;
                    assert!(
                        validated
                            .body_evaluation_temp_requests(body)
                            .unwrap()
                            .iter()
                            .all(|r| !matches!(r.ty, ResolvedType::CCallback { .. }))
                    );
                    let facts = validated.body_analysis(body).unwrap();
                    assert!(facts.calls.iter().all(|(s, _)| *s != callback));
                    if first.contains('?') {
                        let plan = validated.propagation_evaluation_at(body, site).unwrap();
                        let PropagationAction::Ordered { operands } = &plan.action else {
                            panic!("{plan:?}");
                        };
                        assert_eq!(
                            operands
                                .iter()
                                .map(|o| &source[o.expression.start..o.expression.end])
                                .collect::<Vec<_>>(),
                            vec![first, "handler", "&mut states[index()]", "after()"]
                        );
                        assert!(operands[1].storage.is_none());
                        assert_eq!(
                            operands[2].storage.as_ref().unwrap().kind,
                            EvaluationTempKind::PlacePointer
                        );
                        let question = operands[0].expression;
                        let input = validated.propagation_evaluation_at(body, question).unwrap();
                        let PropagationAction::Input { operand, proof, .. } = &input.action else {
                            panic!("{input:?}");
                        };
                        assert_eq!(&source[operand.start..operand.end], "fallible()");
                        assert_eq!(proof.failure, crate::types::PropagationFailure::None);
                        assert_eq!(validated.propagation_at(body, question), Some(proof));
                    } else {
                        let model = validated
                            .body_semantics(body)
                            .unwrap()
                            .evaluation_plans_at(site);
                        let captures = model
                            .iter()
                            .find_map(|plan| match plan {
                                EvaluationPlan::OrderedValues { captures } => Some(captures),
                                _ => None,
                            })
                            .unwrap();
                        assert_eq!(
                            captures
                                .iter()
                                .map(|c| &source[c.operand().start..c.operand().end])
                                .collect::<Vec<_>>(),
                            vec![first, "&mut states[index()]"]
                        );
                    }
                }
                assert_eq!(concrete, 1);
            }
        }
    }
    fn parse_external_buffer_test(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}\n{:?}",
            parser.diagnostics
        );
        program
    }

    #[test]
    fn string_byte_view_evaluation_plans_validate_places_ranges_and_callers() {
        use crate::types::{EvaluationTempKind, ReferenceArgumentKind, SubsliceSource};
        let source = r#"
extern "C" fn index() -> i32;
extern "C" fn read_external(data: &[u8], #[length_of(data)] n: size_t) -> u8;
struct Packet { content: str }
struct Reader {}
impl Reader { fn read(self: &Self, data: &[u8]) -> u8 { return data[0]; } }
fn read(data: &[u8]) -> u8 { return data[0]; }
fn relay(strings: &[str], value: str) -> u8 {
    read(&value.bytes);
    return read(&strings[index()].bytes[0..1]);
}
fn probe() -> u8 {
    let text = "text";
    let packet = Packet { content: text };
    let strings: [str; 2] = [text, text];
    let reader = Reader {};
    read(&text.bytes);
    read(&text.bytes[0..2]);
    read(&strings[index()].bytes);
    relay(&strings, text);
    reader.read(&packet.content.bytes);
    return if true {
        let selected = index() in read_external(&strings[selected].bytes)
    } else { 0u8 };
}
"#;
        for extension in [
            "",
            r#"
fn read_generic<T>(data: &[u8], tag: T) -> u8 { return data[0]; }
fn call_generic(value: str) -> u8 {
    return read_generic::<i32>(&value.bytes[0..1], 0);
}
"#,
        ] {
            let text = format!("{source}{extension}");
            let program = parse_external_buffer_test(&text);
            let validated = validate_program(&program).unwrap();
            let full = "&text.bytes";
            let start = text.find(full).unwrap();
            assert_eq!(
                validated
                    .reference_argument_at(Span::new(start, start + full.len()))
                    .unwrap()
                    .kind,
                ReferenceArgumentKind::StrBytes,
            );
            let range = "&text.bytes[0..2]";
            let start = text.find(range).unwrap();
            let site = Span::new(start, start + range.len());
            assert_eq!(
                validated.reference_argument_at(site).unwrap().kind,
                ReferenceArgumentKind::Subslice {
                    source: SubsliceSource::StrBytes
                },
            );
            let plan = validated
                .evaluation_plans_at(site)
                .iter()
                .find_map(|plan| match plan {
                    EvaluationPlan::Subslice(plan) => Some(plan),
                    _ => None,
                })
                .unwrap();
            assert_eq!(plan.base.ty, ResolvedType::Str);
            assert_eq!(plan.base.kind, EvaluationTempKind::Value);
        }
    }

    #[test]
    fn string_byte_view_evaluation_plans_keep_propagating_indices_and_endpoints() {
        use crate::modules::{InMemoryModuleSource, load_for_compilation};
        let mut modules = InMemoryModuleSource::new();
        modules.add_file(
            "main.cyt",
            r#"
import std;
extern "C" fn index() -> i32;
fn read(data: &[u8]) -> u8 { return data[0]; }
fn next() -> std.Option<i32> { return std.Option::<i32>::Some(0); }
fn probe(text: str) -> std.Option<u8> {
    let strings: [str; 2] = [text, text];
    read(&strings[next()? + index()].bytes);
    read(&text.bytes[next()?..1]);
    return std.Option::<u8>::Some(read(&strings[next()?].bytes[0..1]));
}
"#,
        );
        let (mut loaded, standard) = load_for_compilation("main.cyt", &modules).unwrap();
        analyze_loaded(&mut loaded, standard).unwrap();
    }

    #[test]
    fn every_bundled_std_function_passes_semantic_analysis() {
        use crate::modules::{InMemoryModuleSource, load_for_compilation};
        let mut modules = InMemoryModuleSource::new();
        modules.add_file(
            "main.cyt",
            "import std; fn main() { let _ = std.Option::<i32>::None(); }",
        );
        let (mut loaded, standard) = load_for_compilation("main.cyt", &modules).unwrap();
        let standard = standard.unwrap();
        // 省略を通さず、参照されない同梱関数も解析する
        let (checked, formats) = crate::synthesize_helpers(&mut loaded, standard);
        let declared = |program: &crate::ast::Program| -> Vec<String> {
            program
                .functions
                .iter()
                .filter(|function| function.module == standard.module)
                .map(|function| function.name.value.clone())
                .collect()
        };
        let mut parser = crate::parser::Parser::new(crate::lexer::Lexer::new(
            include_str!("stdlib/std.cyt").to_owned(),
        ));
        let source = parser.parse_program();
        assert!(parser.diagnostics.is_empty());
        let expected: Vec<String> = source
            .functions
            .iter()
            .map(|function| function.name.value.clone())
            .collect();
        assert!(!expected.is_empty());
        assert_eq!(declared(&loaded.program), expected);
        analyze_program_with_sources(
            &loaded.program,
            Some(checked),
            None,
            Some(&loaded.sources),
            Some(&formats),
        )
        .unwrap();
    }

    #[test]
    fn external_argument_checks_follow_concrete_generic_and_literal_bodies() {
        use crate::modules::{InMemoryModuleSource, load_for_compilation};
        use crate::types::ExternArgumentCheck;
        let source = r#"
import std;
extern "C" fn text_first(text: str, x: i32);
extern "C" fn g() -> i32;
fn option() -> std.Option<i32> { return std.Option::<i32>::Some(0); }
fn generic<T>(tag: T) {
    text_first("generic", g());
    let convert = fn() -> i32 { text_first("literal", g()); return 0; };
    convert();
}
fn probe() -> std.Option<i32> {
    generic::<i32>(0);
    text_first("propagation", option()?);
    return std.Option::<i32>::Some(0);
}
"#;
        let mut modules = InMemoryModuleSource::new();
        modules.add_file("main.cyt", source);
        let (mut loaded, standard) = load_for_compilation("main.cyt", &modules).unwrap();
        let validated = analyze_loaded(&mut loaded, standard).unwrap();
        let generic = validated
            .defined_functions()
            .find_map(|(id, f)| (f.name.value == "generic").then_some(id))
            .unwrap();
        let generic = validated.body(Some(generic));
        let literal = generic.literal_body_models().next().unwrap().1;
        let probe = validated
            .defined_functions()
            .find_map(|(id, f)| (f.name.value == "probe").then_some(id))
            .unwrap();
        for (operand, body) in [
            ("\"generic\"", generic),
            ("\"literal\"", literal),
            ("\"propagation\"", validated.body(Some(probe))),
        ] {
            let start = source.find(operand).unwrap();
            let site = Span::new(start, start + operand.len());
            assert_eq!(
                body.extern_argument_check_at(site),
                Some(&ExternArgumentCheck::CString),
                "{operand}",
            );
            let call = source[start..].find(");").unwrap() + start + 1;
            let call_start = start - "text_first(".len();
            let plans = body.evaluation_plans_at(Span::new(call_start, call));
            assert!(
                plans.iter().any(|plan| matches!(
                    plan,
                    EvaluationPlan::OrderedValues { captures }
                        if captures.len() == 1 && captures[0].operand() == site
                )),
                "{operand}: {plans:?}",
            );
        }
    }

    #[test]
    fn external_c_buffers_accept_existing_slice_arguments_and_shared_reborrows() {
        let calls = r#"
extern "C" fn read(view: &[u8], #[length_of(view)] n: size_t);
extern "C" fn write(view: &mut [u8], #[length_of(view)] n: size_t);
extern "C" fn both(left: &[u8], right: &[u8], #[length_of(left)] n: size_t, #[length_of(right)] m: size_t);
extern "C" fn text(value: str);
fn relay(shared: &[u8], edit: &mut [u8]) {
    read(&shared);
    read(&shared[0..1]);
    write(&mut edit);
    write(&mut edit[0..1]);
    read(&edit);
}
fn caller() {
    let mut a: [u8; 2] = [1, 2];
    let mut b: [u8; 2] = [3, 4];
    read(&a);
    read(&a[0..1]);
    write(&mut b);
    write(&mut b[0..1]);
    relay(&a, &mut b);
    both(&a, &a[0..1]);
    text("hello");
}
"#;
        for prefix in ["", "fn marker<T>(value: T) {} "] {
            let source = format!("{prefix}{calls}");
            validate_program(&parse_external_buffer_test(&source))
                .unwrap_or_else(|diagnostics| panic!("{source}\n{diagnostics:?}"));
        }
    }

    #[test]
    fn external_c_buffers_reject_explicit_lengths_aliases_and_unavailable_abi_slots() {
        let export = "exported function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)";
        let external = "external function types must be fixed-width integers, C integer types, f32, f64, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)";
        let overlap = "overlapping reference arguments are not allowed when either is mutable";
        for (source, message) in [
            (
                r#"extern "C" fn use_slice(view: &[u8], #[length_of(view)] n: size_t); fn caller() { let a: [u8; 2] = [1, 2]; use_slice(&a, 2); }"#,
                "`use_slice` takes 1 argument(s) but 2 were supplied",
            ),
            (
                r#"extern "C" fn both(left: &mut [u8], right: &[u8], #[length_of(left)] n: size_t, #[length_of(right)] m: size_t); fn caller() { let mut a: [u8; 2] = [1, 2]; both(&mut a, &a); }"#,
                overlap,
            ),
            (
                r#"extern "C" fn update(view: &mut [u8], #[length_of(view)] n: size_t) -> u8; fn caller() -> u8 { let mut a: [u8; 2] = [1, 2]; return update(&mut a) + a[0]; }"#,
                "place overlaps a mutable reference call in the same full expression",
            ),
            (
                r#"extern "C" fn both(view: &mut [c_char], #[length_of(view)] n: size_t, element: &c_char); fn caller() { let ch = 65 as c_char; let mut frame: [c_char; 2] = [ch, ch]; both(&mut frame, &frame[0]); }"#,
                overlap,
            ),
            (
                "#[export] fn f() -> &[u8] {}",
                "reference types are only allowed as function parameter types",
            ),
            ("#[export] fn f(text: str) {}", export),
            (r#"#[export] fn f() -> str { return "text"; }"#, export),
            (r#"extern "C" fn f() -> str;"#, external),
            (
                r#"extern "C" fn f(text: &str);"#,
                "references cannot be used at the external C boundary",
            ),
            (
                r#"extern "C" fn f(text: &mut str);"#,
                "references cannot be used at the external C boundary",
            ),
        ] {
            for prefix in ["", "fn marker<T>(value: T) {} "] {
                let source = format!("{prefix}{source}");
                let program = parse_external_buffer_test(&source);
                let errors = validate_program(&program).unwrap_err();
                assert_eq!(
                    errors
                        .iter()
                        .map(|error| error.message.as_str())
                        .collect::<Vec<_>>(),
                    [message],
                    "{source}\n{errors:?}",
                );
            }
        }
    }

    #[test]
    fn external_c_buffer_signature_keeps_visible_arguments_and_c_order() {
        use crate::semantic::extern_buffers::ExternCParameter::{Argument, Length};
        use crate::types::{CIntKind, ReferenceAccess};
        for prefix in ["", "fn marker<T>(value: T) {} "] {
            let source = format!(
                r#"{prefix}extern "C" fn f(#[length_of(bytes)] n: size_t, bytes: &[u8], out: &mut [c_char], #[length_of(out)] m: i16, label: str);"#,
            );
            let parsed = parse_external_buffer_test(&source);
            let validated = validate_program(&parsed).unwrap();
            let (id, _) = validated.extern_functions().next().unwrap();
            let params = &validated.function_signature(id).params;
            assert_eq!(params.len(), 3);
            assert!(matches!(
                params[0].ty,
                ResolvedType::Slice {
                    access: ReferenceAccess::Shared,
                    ..
                }
            ));
            assert!(matches!(
                params[1].ty,
                ResolvedType::Slice {
                    access: ReferenceAccess::Mutable,
                    ..
                }
            ));
            assert_eq!(params[2].ty, ResolvedType::Str);
            assert_eq!(
                validated.semantic.extern_layouts[&id].parameters,
                [
                    Length {
                        slice: 0,
                        ty: ResolvedType::CInt(CIntKind::SizeT)
                    },
                    Argument(0),
                    Argument(1),
                    Length {
                        slice: 1,
                        ty: ResolvedType::Int {
                            width: IntWidth::W16,
                            signed: true
                        }
                    },
                    Argument(2),
                ],
            );
            for length in [
                "i8",
                "i16",
                "i32",
                "i64",
                "u8",
                "u16",
                "u32",
                "u64",
                "c_char",
                "c_schar",
                "c_uchar",
                "c_short",
                "c_ushort",
                "c_int",
                "c_uint",
                "c_long",
                "c_ulong",
                "c_longlong",
                "c_ulonglong",
                "size_t",
            ] {
                let source = format!(
                    r#"{prefix}extern "C" fn f(out: &mut [i16], #[length_of(out)] n: {length});"#
                );
                assert!(
                    validate_program(&parse_external_buffer_test(&source)).is_ok(),
                    "{source}"
                );
            }
        }
    }

    #[test]
    fn external_c_buffer_declaration_errors_have_one_diagnostic_at_the_intended_site() {
        for (source, marker, message) in [
            (
                r#"extern "C" fn f(bytes: &[u8]);"#,
                "&[u8]",
                "slice parameter `bytes` of an external C function needs a length parameter marked `#[length_of(bytes)]`",
            ),
            (
                r#"extern "C" fn f(value: i32, #[length_of(missing)] n: size_t);"#,
                "#[length_of(missing)]",
                "`#[length_of(missing)]` must name a slice parameter of the same declaration",
            ),
            (
                r#"extern "C" fn f(value: i32, #[length_of(value)] n: size_t);"#,
                "#[length_of(value)]",
                "`#[length_of(value)]` must name a slice parameter of the same declaration",
            ),
            (
                r#"extern "C" fn f(#[length_of(n)] n: size_t);"#,
                "#[length_of(n)]",
                "`#[length_of(n)]` must name a slice parameter of the same declaration",
            ),
            (
                r#"extern "C" fn f(label: str, #[length_of(label)] n: size_t);"#,
                "#[length_of(label)]",
                "`str` parameters are passed as NUL-terminated strings and cannot have a length parameter",
            ),
            (
                r#"extern "C" fn f(bytes: &[u8], #[length_of(bytes)] n: size_t, #[length_of(bytes)] m: size_t);"#,
                "#[length_of(bytes)]",
                "slice parameter `bytes` already has a length parameter",
            ),
            (
                r#"extern "C" fn f(bytes: &[u8], #[length_of(bytes)] n: bool);"#,
                "bool",
                "a length parameter must have a fixed-width integer or C integer type",
            ),
            (
                r#"extern "C" fn f(bytes: &[u8], #[length_of(bytes)] n: &size_t);"#,
                "&size_t",
                "a length parameter must have a fixed-width integer or C integer type",
            ),
            (
                r#"extern "C" fn f(bytes: &[bool], #[length_of(bytes)] n: size_t);"#,
                "&[bool]",
                "external C slice elements must be fixed-width integers, `c_char` or `#[repr(C)]` structs",
            ),
        ] {
            for prefix in ["", "fn marker<T>(value: T) {} "] {
                let source = format!("{prefix}{source}");
                let parsed = parse_external_buffer_test(&source);
                let start = source.rfind(marker).unwrap();
                assert_eq!(
                    validate_program(&parsed).unwrap_err(),
                    [Diagnostic::new(
                        message,
                        Span::new(start, start + marker.len())
                    )],
                    "{source}",
                );
            }
        }
    }

    #[test]
    fn same_name_external_c_buffers_merge_only_when_c_layouts_match() {
        use crate::modules::{InMemoryModuleSource, load_program};
        use crate::types::{CIntKind, ExternArgumentCheck};
        let root = r#"import vendor; extern "C" fn read_buffer(data: &[u8], #[length_of(data)] n: size_t);"#;
        for prefix in ["", "fn marker<T>(value: T) {} "] {
            for (vendor, matches) in [
                (
                    r#"extern "C" fn read_buffer(buf: &[u8], #[length_of(buf)] length: size_t);"#,
                    true,
                ),
                (
                    r#"extern "C" fn read_buffer(buf: &[u8], #[length_of(buf)] length: u32);"#,
                    false,
                ),
                (
                    r#"extern "C" fn read_buffer(#[length_of(buf)] length: size_t, buf: &[u8]);"#,
                    false,
                ),
            ] {
                let mut modules = InMemoryModuleSource::new();
                modules.add_file("root.cyt", format!("{root} {prefix}"));
                let wrapper = "pub fn forward(buf: &[u8]) { read_buffer(&buf); }";
                let vendor = if matches {
                    format!("{vendor} {wrapper}")
                } else {
                    vendor.to_owned()
                };
                modules.add_file("vendor.cyt", &vendor);
                let loaded = load_program("root.cyt", &modules).unwrap();
                let result = validate_program(&loaded.program);
                if matches {
                    let validated = result.unwrap();
                    let ids: Vec<_> = validated
                        .extern_functions()
                        .filter(|(_, def)| def.name.value == "read_buffer")
                        .map(|(id, _)| id)
                        .collect();
                    assert_eq!(ids.len(), 2);
                    assert_eq!(
                        validated.canonical_function(ids[0]),
                        validated.canonical_function(ids[1])
                    );
                    let (caller, function) = validated
                        .defined_functions()
                        .find(|(_, f)| f.name.value == "forward")
                        .unwrap();
                    let (file, _) = loaded.sources.locate(function.name.token.span);
                    let start = file.base + vendor.find("&buf").unwrap();
                    assert!(matches!(
                        validated
                            .body(Some(caller))
                            .extern_argument_check_at(Span::new(start, start + 4)),
                        Some(ExternArgumentCheck::Length {
                            length: ResolvedType::CInt(CIntKind::SizeT),
                            ..
                        }),
                    ));
                } else {
                    let diagnostics = result.unwrap_err();
                    assert_eq!(diagnostics.len(), 1, "{vendor}: {diagnostics:?}");
                    assert_eq!(
                        diagnostics[0].message,
                        "extern \"C\" function `read_buffer` has a conflicting signature with an earlier declaration"
                    );
                }
            }
        }
    }

    #[test]
    fn checked_shift_identity_uses_the_attached_module_in_both_analysis_paths() {
        for (generic, call) in [
            ("", "checked_shl(1i8, 2); checked_shr(1u64, 2);"),
            (
                "fn shift<T>(value: T) { checked_shl(1i8, 2); checked_shr(1u64, 2); }",
                "shift::<bool>(true);",
            ),
        ] {
            let mut modules = crate::modules::InMemoryModuleSource::new();
            modules.add_file(
                "main.cyt",
                format!(
                    "import std; fn shl_i32() {{}} fn shr_i32() {{}} {generic} fn main() {{ {call} }}"
                ),
            );
            let (mut loaded, standard) =
                crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
            let validated = analyze_loaded(&mut loaded, standard).unwrap();
            let mut representatives = 0;
            for (id, function) in validated.defined_functions() {
                match (function.module, function.name.value.as_str()) {
                    (crate::ast::ModuleId(0), "shl_i32" | "shr_i32") => {
                        assert!(validated.checked_shift(id).is_none());
                    }
                    (_, name @ ("shl_i8" | "shr_u64")) => {
                        let shift = validated.checked_shift(id).unwrap();
                        let (op, width, signed) = if name == "shl_i8" {
                            (CheckedOperation::Shl, IntWidth::W8, true)
                        } else {
                            (CheckedOperation::Shr, IntWidth::W64, false)
                        };
                        assert_eq!(shift.operation, op);
                        assert_eq!(*shift.ty, ResolvedType::Int { width, signed });
                        assert_eq!(
                            validated.function_signature(id).return_type,
                            ResolvedType::Enum(shift.option)
                        );
                        representatives += 1;
                    }
                    _ => {}
                }
            }
            assert_eq!(representatives, 2);
        }
    }

    #[test]
    fn access_aware_slice_definitions_and_signatures_preserve_pointer_permissions() {
        use crate::TargetProfile;
        use crate::codegen::CodeGenerator;
        use crate::types::ReferenceAccess;
        let mut modules = crate::modules::InMemoryModuleSource::new();
        modules.add_file(
            "root.cyt",
            "import model; fn take(shared: &[i32], mutable: &mut [i32], again: &mut [i32]) {} fn main() -> i32 { let a: [i32; 1] = [1]; let mut b: [i32; 1] = [2]; let mut c: [i32; 1] = [3]; take(&a, &mut b, &mut c); return 0; }",
        );
        modules.add_file("model.cyt", "fn unused(xs: &[bool]) {}");
        let loaded = crate::modules::load_program("root.cyt", &modules).unwrap();
        let mut validated = validate_program(&loaded.program).unwrap();
        let shared = validated.function_signature(FunctionId(0)).params[0]
            .ty
            .clone();
        let mutable = validated.function_signature(FunctionId(0)).params[1]
            .ty
            .clone();
        assert_ne!(shared, mutable);
        assert_eq!(
            validated
                .type_definitions()
                .iter()
                .filter(|d| **d == TypeDefinition::Slice(mutable.clone()))
                .count(),
            1
        );
        let keep = crate::reachability::KeepSet::compute(&validated);
        assert!(keep.keeps_type(&shared) && keep.keeps_type(&mutable));
        let unused = &validated.function_signature(FunctionId(2)).params[0].ty;
        assert!(!keep.keeps_type(unused));
        let names = crate::cnames::CNames::build_with_entry_plan(
            &validated,
            &crate::entry_point::EntryPointPlan::None,
            &keep,
        );
        let shared_name = names.slice_type(&shared);
        let mutable_name = names.slice_type(&mutable);
        assert_eq!(shared_name, "cytlus_slice_0");
        assert_ne!(shared_name, mutable_name);
        let (data, len) = names.slice_members();
        for profile in [TargetProfile::Hosted, TargetProfile::Freestanding] {
            let output = CodeGenerator::with_profile(&validated, profile)
                .with_keep_set(crate::reachability::KeepSet::compute(&validated))
                .generate();
            assert!(output.contains(&format!("typedef struct {shared_name} {{\n    const i32 *{data};\n    int64_t {len};\n}} {shared_name};")), "{output}");
            assert!(output.contains(&format!("typedef struct {mutable_name} {{\n    i32 *{data};\n    int64_t {len};\n}} {mutable_name};")), "{output}");
            assert_eq!(output.matches("typedef struct cytlus_slice_").count(), 2);
            assert!(!output.contains("unused"));
            assert_eq!(output.matches(&format!("void take({shared_name} shared, {mutable_name} mutable, {mutable_name} again)")).count(), 2);
            for compiler in ["gcc", "clang"] {
                use std::io::Write;
                use std::process::{Command, Stdio};
                let mut child = Command::new(compiler)
                    .args([
                        "-std=c11",
                        "-pedantic-errors",
                        "-fsyntax-only",
                        "-x",
                        "c",
                        "-",
                    ])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(output.as_bytes())
                    .unwrap();
                let result = child.wait_with_output().unwrap();
                assert!(
                    result.status.success(),
                    "{compiler}: {}",
                    String::from_utf8_lossy(&result.stderr)
                );
            }
        }
        for passing in [
            ParameterPassing::Value,
            ParameterPassing::Reference(ReferenceAccess::Shared),
        ] {
            validated.semantic.signatures[0].params[1].passing = passing;
            assert!(
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| validated
                    .semantic
                    .signatures[0]
                    .params[1]
                    .assert_slice_passing()))
                .is_err()
            );
        }
    }

    #[test]
    fn result_errdefer_facts_survive_the_validated_body_boundary() {
        let mut modules = crate::modules::InMemoryModuleSource::new();
        modules.add_file(
            "main.cyt",
            "import std;
            fn f<T, E>(x: T) -> std.Result<T, E> { return std.Result::<T, E>::Ok(x); }
            fn normal() -> std.Result<bool, i32> { return std.Result::<bool, i32>::Err(1); }
            fn main() { f::<i32, str>(1); f::<bool, i64>(false); }",
        );
        let (mut loaded, standard) =
            crate::modules::load_for_compilation("main.cyt", &modules).unwrap();
        let validated = analyze_loaded(&mut loaded, standard).unwrap();
        let mut instances = Vec::new();
        for (id, definition) in validated.defined_functions() {
            if definition.name.value == "main" {
                assert_eq!(validated.standard_result_of_id(id), None);
                continue;
            }
            let result = validated.standard_result_of_id(id).unwrap();
            assert_eq!(
                validated.function_signature(id).return_type,
                ResolvedType::Enum(result.enum_id)
            );
            let schema = validated.enum_schema(result.enum_id);
            assert_eq!(schema.variant("Ok").unwrap().id, result.ok_variant);
            assert_eq!(schema.variant("Err").unwrap().id, result.err_variant);
            let crate::ast::Statement::Return {
                return_value: Some(value),
                ..
            } = &definition.body.statements[0]
            else {
                panic!("expected return")
            };
            let expected_variant = if validated.is_instance(id) {
                result.ok_variant
            } else {
                result.err_variant
            };
            assert_eq!(
                validated.body(Some(id)).constructor_at(value.span()),
                Some(ConstructorSite {
                    enum_id: result.enum_id,
                    variant_id: expected_variant
                })
            );
            if validated.is_instance(id) {
                instances.push(result.enum_id);
            }
        }
        assert_eq!(instances.len(), 2);
        assert_ne!(instances[0], instances[1]);
        assert_eq!(
            validated.standard_result_of_id(FunctionId(usize::MAX)),
            None
        );
    }

    #[test]
    fn checked_operations_without_their_bundled_std_facts_are_rejected() {
        let source = "fn main() -> i32 { let _ = checked_add(1, 2); return 0; }";
        let diagnostics = match validate_program(&parse_ok(source)) {
            Ok(_) => panic!("a program without the bundled std must be rejected"),
            Err(diagnostics) => diagnostics,
        };
        assert_eq!(
            diagnostics,
            [Diagnostic::new(
                "`checked_add` is unavailable because this analysis was not given the checked operations of the bundled `std` module",
                at(source, "checked_add"),
            )],
        );
    }

    fn parse_ok(source: &str) -> Program {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        program
    }

    fn at(source: &str, needle: &str) -> Span {
        let start = source.find(needle).expect("needle must occur");
        Span::new(start, start + needle.len())
    }

    fn at_last(source: &str, needle: &str) -> Span {
        let start = source.rfind(needle).expect("needle must occur");
        Span::new(start, start + needle.len())
    }

    fn generic_validated(program: &Program) -> ValidatedProgram<'_> {
        validate_program(program).unwrap()
    }

    #[test]
    fn public_main_is_only_the_root_top_level_definition() {
        use crate::modules::{InMemoryModuleSource, load_program};
        let mut sources = InMemoryModuleSource::new();
        sources.add_file(
            "root.cyt",
            "import lib; trait Run { fn main(); } impl Run for i32 { fn main() {} } \
             extern \"C\" fn external(); fn generic<T>(x: T) -> T { return x; } \
             fn helper() {} fn main() { generic::<i32>(1); Run::<i32>::main(); lib.run(); }",
        );
        sources.add_file("lib.cyt", "pub fn run() {} fn helper() {}");
        let loaded = load_program("root.cyt", &sources).unwrap();
        let validated = generic_validated(&loaded.program);
        let public: Vec<_> = (0..validated.function_count())
            .map(FunctionId)
            .filter(|id| validated.is_public_main(*id))
            .collect();
        assert_eq!(public.len(), 1);
        let FunctionDeclaration::Defined(main) = validated.function(public[0]) else {
            unreachable!("public main is defined");
        };
        assert_eq!(
            (main.name.value.as_str(), main.module),
            ("main", ModuleId(0))
        );
        assert_eq!(main.owner, FunctionOwner::TopLevel);
        assert!(validated.has_instances());
        assert!(validated.defined_functions().any(|(id, f)| {
            validated.is_impl(id) && f.name.value == "main" && !validated.is_public_main(id)
        }));
        assert!(
            validated
                .extern_functions()
                .all(|(id, _)| !validated.is_public_main(id))
        );
        assert!(
            (0..validated.function_count())
                .map(FunctionId)
                .filter(|id| validated.is_instance(*id))
                .all(|id| !validated.is_public_main(id))
        );
    }

    #[test]
    fn generic_c_names_use_concrete_ids_and_preserve_singletons() {
        let program = parse_ok(
            "struct Box<T> { value: T } struct Plain { value: i32 }
             struct Empty<T> {} struct Unused<T> {} struct Wrap<T> { value: Box<T> }
             enum Maybe<T> { Some(T), None } enum PlainEnum { Value }
             fn cytlus_generic_struct_1() {} fn cytlus_generic_enum_1() {}
             fn main() { let a: Box<i32> = Box::<i32> { value: 1 };
               let b: Box<bool> = Box::<bool> { value: true };
               let e: Empty<i32> = Empty::<i32> {};
               let m: Maybe<i32> = Maybe::<i32>::Some(1);
               let n: Maybe<bool> = Maybe::<bool>::Some(true);
               let w: Wrap<i32> = Wrap::<i32> { value: Box::<i32> { value: 3 } }; }",
        );
        let validated = generic_validated(&program);
        assert_eq!(validated.singleton_struct_id(1), Some(StructId(0)));
        assert_eq!(validated.singleton_enum_id(1), Some(EnumId(0)));
        let names = crate::cnames::CNames::build(&validated);
        assert_eq!(names.struct_c_name(StructId(0)), "Plain");
        assert_eq!(names.enum_c_name(EnumId(0)), "cytlus_enum_PlainEnum");
        let mut allocated = std::collections::HashSet::new();
        for index in 0..program.functions.len() {
            assert!(allocated.insert(names.function_c_name(FunctionId(index))));
        }
        let generated = crate::codegen::CodeGenerator::new(&validated)
            .with_keep_set(crate::reachability::KeepSet::compute(&validated))
            .generate();
        let mut previous = 0;
        for definition in validated.type_definitions() {
            let name = match definition {
                TypeDefinition::Struct(id) => names.struct_c_name(*id),
                TypeDefinition::Enum(id) => names.enum_c_name(*id),
                TypeDefinition::Array(_) | TypeDefinition::Tuple(_) | TypeDefinition::Slice(_) => {
                    continue;
                }
            };
            assert!(allocated.insert(name), "duplicate C name: {name}");
            assert!(name.len() <= 63);
            let position = generated.find(&format!("}} {name};")).unwrap();
            assert!(position >= previous);
            previous = position;
        }
        let kept = crate::reachability::KeepSet::compute(&validated);
        assert!(!kept.keeps_type(&ResolvedType::Struct(crate::types::StructId(1000))));
        assert_eq!(validated.type_definitions().len(), 8);
        assert!(!names.empty_struct_member().is_empty());
        let repeated = generic_validated(&program);
        assert_eq!(validated.type_definitions(), repeated.type_definitions());
    }

    #[test]
    fn generic_reachability_uses_storage_and_kept_functions() {
        use crate::modules::{InMemoryModuleSource, load_program};
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", "import a; import b; struct Root<T> {} struct Plain {} fn main() { a.used(); b.used(); }");
        sources.add_file("a.cyt", "pub struct Box<T> { value: T } struct Phantom<T> {} struct Hidden {} #[repr(C)] struct Abi { value: i32 } pub fn used() { let x: Box<i32> = Box::<i32> { value: 1 }; let p: Phantom<Hidden> = Phantom::<Hidden> {}; } fn unused() { let x: Box<bool> = Box::<bool> { value: true }; }");
        sources.add_file("b.cyt", "pub struct Box<T> { value: T } pub fn used() { let x: Box<i32> = Box::<i32> { value: 2 }; }");
        let loaded = load_program("root.cyt", &sources).unwrap();
        let validated = generic_validated(&loaded.program);
        let kept = crate::reachability::KeepSet::compute(&validated);
        let names = crate::cnames::CNames::build(&validated);
        let generated = crate::codegen::CodeGenerator::new(&validated)
            .with_keep_set(crate::reachability::KeepSet::compute(&validated))
            .generate();
        let mut box_names = Vec::new();
        let mut kept_boxes = 0;
        for definition in validated.type_definitions() {
            let TypeDefinition::Struct(id) = definition else {
                continue;
            };
            let source = &loaded.program.structs[validated.struct_source_index(*id)];
            let retained = kept.keeps_type(&ResolvedType::Struct(*id));
            assert_eq!(
                generated.contains(&format!("typedef struct {} {{", names.struct_c_name(*id))),
                retained,
                "{}",
                source.name.value,
            );
            match source.name.value.as_str() {
                "Plain" => assert!(retained),
                "Hidden" => assert!(!retained),
                "Abi" => assert_eq!(names.struct_c_name(*id), "Abi"),
                "Box" => {
                    box_names.push(names.struct_c_name(*id));
                    kept_boxes += usize::from(retained);
                }
                "Phantom" => assert!(retained),
                name => panic!("unexpected concrete definition: {name}"),
            }
        }
        assert_eq!(box_names.len(), 3);
        assert_eq!(kept_boxes, 2);
        assert_eq!(
            box_names
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            3
        );
    }

    #[test]
    fn generic_model_rejects_real_body_errors_before_codegen() {
        for source in [
            "struct Box<T> { value: T } fn main() { let x: Box<i32> = Box::<i32> { value: true }; }",
            "#[move] struct Owned {} struct Box<T> { value: T } fn take(x: Box<Owned>) {} fn main() { let x: Box<Owned> = Box::<Owned> { value: Owned {} }; take(x); take(x); }",
        ] {
            let program = parse_ok(source);
            let diagnostics = validate_program(&program).unwrap_err();
            assert!(!diagnostics.is_empty());
            assert!(
                diagnostics
                    .iter()
                    .all(|d| !d.message.contains("not yet connected"))
            );
        }
    }

    #[test]
    fn bounds_sites_classify_constants_and_runtime_indices_by_access_span() {
        use crate::types::{BoundsLength, BoundsSite};

        let source = "fn f(a: [i32; 3], wide: [i32; 300], i: i8, u: u64) {\n\
            a[2]; a[(0)]; a[1 + 2]; a[i]; a[u]; wide[i]; wide[255u8];\n\
            let mut b: [i32; 3] = [0, 1, 2]; b[i] = 1;\n\
            let s: str = \"abc\"; s[5];\n\
        }";
        let program = parse_ok(source);
        let validated = validate_program(&program).unwrap();
        let expected = [
            (at(source, "a[2]"), BoundsSite::Constant),
            (at(source, "a[(0)]"), BoundsSite::Constant),
            (
                at(source, "a[1 + 2]"),
                BoundsSite::Runtime {
                    signed: true,
                    length: BoundsLength::Fixed(3),
                },
            ),
            (
                at(source, "a[i]"),
                BoundsSite::Runtime {
                    signed: true,
                    length: BoundsLength::Fixed(3),
                },
            ),
            (
                at(source, "a[u]"),
                BoundsSite::Runtime {
                    signed: false,
                    length: BoundsLength::Fixed(3),
                },
            ),
            (
                at(source, "wide[i]"),
                BoundsSite::Runtime {
                    signed: true,
                    length: BoundsLength::Fixed(300),
                },
            ),
            (at(source, "wide[255u8]"), BoundsSite::Constant),
            (
                at(source, "b[i]"),
                BoundsSite::Runtime {
                    signed: true,
                    length: BoundsLength::Fixed(3),
                },
            ),
        ];
        assert_eq!(validated.bounds_sites(), expected);
        for (span, site) in &expected {
            assert_eq!(validated.bounds_site_at(*span), Some(site));
        }
        assert_eq!(validated.bounds_site_at(at(source, "s[5]")), None);
        assert_eq!(validated.bounds_site_at(at(source, "2")), None);
    }

    #[test]
    fn the_gate_exposes_complete_array_assignment_and_call_result_plans() {
        let source = "struct Matrix { grid: [[i32; 2]; 2] }\n\
             struct Index { i: i32 }\n\
             fn make_right() -> Matrix { return Matrix { grid: [[1, 2], [3, 4]] }; }\n\
             fn pick_left() -> Index { return Index { i: 0 }; }\n\
             fn other_right() -> Index { return Index { i: 1 }; }\n\
             fn assign() -> i32 {\n\
                 let mut m: [[i32; 2]; 2] = [[5, 6], [7, 8]];\n\
                 let row: [i32; 2] = [9, 10];\n\
                 let copied = row;\n\
                 m[pick_left().i] = make_right().grid[other_right().i];\n\
                 let mut scalar: i32 = 0;\n\
                 scalar = 1;\n\
                 return copied[0];\n\
             }\n";
        let program = parse_ok(source);
        let validated = validate_program(&program).expect("the fixture must be accepted");
        let i32_ty = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };
        let row_ty = ResolvedType::Array {
            element: Box::new(i32_ty),
            length: 2,
        };
        let assignment_site = at_last(
            source,
            "m[pick_left().i] = make_right().grid[other_right().i]",
        );

        assert_eq!(validated.array_assignment_sites().len(), 1);
        let assignment = validated
            .array_assignment_at(assignment_site)
            .expect("the accepted array assignment must have a plan");
        assert_eq!(assignment.ty, row_ty);
        assert_eq!(assignment.literal, None);
        assert_eq!(assignment.anchors.len(), 1);
        assert_eq!(
            assignment.anchors[0].access,
            at_last(source, "m[pick_left().i]")
        );
        assert_eq!(assignment.anchors[0].ty, row_ty);
        assert_eq!(
            validated.array_assignment_at(at_last(source, "scalar = 1")),
            None
        );

        let matrix_ty = ResolvedType::Struct(StructId(0));
        let index_ty = ResolvedType::Struct(StructId(1));
        let expected_calls = [
            (
                at_last(source, "pick_left().i"),
                at_last(source, "pick_left()"),
                index_ty.clone(),
            ),
            (
                at_last(source, "make_right().grid[other_right().i]"),
                at_last(source, "make_right()"),
                matrix_ty,
            ),
            (
                at_last(source, "other_right().i"),
                at_last(source, "other_right()"),
                index_ty,
            ),
        ];
        assert_eq!(validated.call_result_sites().len(), expected_calls.len());
        for (chain, call, ty) in expected_calls {
            let plan = validated
                .call_result_at(chain)
                .unwrap_or_else(|| panic!("missing call-result plan at {chain:?}"));
            assert_eq!(plan.call, call);
            assert_eq!(plan.ty, ty);
        }
        assert_eq!(
            validated.call_result_at(at_last(source, "make_right()")),
            None,
            "a bare call is not an access chain"
        );

        let assign_function = program
            .functions
            .iter()
            .find(|definition| definition.name.value == "assign")
            .expect("the fixture declares assign");
        for site in validated
            .array_assignment_sites()
            .iter()
            .map(|(site, _)| site)
            .chain(validated.call_result_sites().iter().map(|(site, _)| site))
        {
            assert!(assign_function.body.token.span.start <= site.start);
            assert!(site.end <= assign_function.body.close.end);
        }
        assert_eq!(*validated.resolved_type_at(at(source, "copied")), row_ty);
    }

    #[test]
    fn the_gate_records_one_maximal_plan_per_array_returning_call_access() {
        let i32_ty = ResolvedType::Int {
            width: IntWidth::W32,
            signed: true,
        };
        let row_ty = ResolvedType::Array {
            element: Box::new(i32_ty),
            length: 2,
        };
        let grid_ty = ResolvedType::Array {
            element: Box::new(row_ty.clone()),
            length: 2,
        };
        let points_ty = ResolvedType::Array {
            element: Box::new(ResolvedType::Struct(StructId(0))),
            length: 2,
        };
        let cases = [
            (
                "struct Point { x: i32 }\n\
                 fn make() -> [i32; 2] { let xs: [i32; 2] = [1, 2]; return xs; }\n\
                 fn main() -> i32 { return make()[1]; }\n",
                "make()[1]",
                "make()",
                row_ty.clone(),
            ),
            (
                "struct Point { x: i32 }\n\
                 fn grid() -> [[i32; 2]; 2] { let g: [[i32; 2]; 2] = [[1, 2], [3, 4]]; return g; }\n\
                 fn main() -> i32 { return grid()[1][0]; }\n",
                "grid()[1][0]",
                "grid()",
                grid_ty,
            ),
            (
                "struct Point { x: i32 }\n\
                 fn points() -> [Point; 2] { let ps: [Point; 2] = [Point { x: 3 }, Point { x: 4 }]; return ps; }\n\
                 fn main() -> i32 { return points()[1].x; }\n",
                "points()[1].x",
                "points()",
                points_ty,
            ),
        ];

        for (source, chain, call, ty) in cases {
            let program = parse_ok(source);
            let validated = validate_program(&program).expect("the fixture must be accepted");

            assert_eq!(validated.call_result_sites().len(), 1, "{source}");
            let plan = validated
                .call_result_at(at_last(source, chain))
                .unwrap_or_else(|| panic!("missing plan at the largest access of {chain}"));
            assert_eq!(plan.call, at_last(source, call));
            assert_eq!(plan.ty, ty);
            assert_eq!(validated.call_result_at(at_last(source, call)), None);
        }
    }

    #[test]
    fn array_signatures_are_accepted_by_validation() {
        for source in [
            "fn take(xs: [i32; 2]) -> i32 { return 0; }\n",
            "fn make() -> [i32; 2] { return [1, 2]; }\n",
            "fn pass(xs: [i32; 2]) -> [i32; 2] { return xs; }\n",
        ] {
            validate_program(&parse_ok(source)).expect("array signatures are accepted");
        }
    }

    #[test]
    fn the_gate_records_exactly_the_outermost_argument_and_return_literals() {
        let source = "struct Box { values: [i32; 2] }\n\
             fn take(xs: [i32; 2]) -> i32 { return xs[0]; }\n\
             fn rows(m: [[i32; 2]; 2]) -> i32 { return m[0][0]; }\n\
             fn make() -> [i32; 2] { return [1, 2]; }\n\
             fn grid() -> [[i32; 2]; 2] { return [[5, 6], [7, 8]]; }\n\
             fn host() -> i32 {\n\
                 let mut xs: [i32; 2] = [9, 10];\n\
                 xs = [11, 12];\n\
                 let table: [[i32; 2]; 2] = [[13, 14], [15, 16]];\n\
                 let boxed: Box = Box { values: [17, 18] };\n\
                 let total: i32 = take([19, 20]) + rows([[21, 22], [23, 24]]);\n\
                 return total;\n\
             }\n";
        let program = parse_ok(source);
        let validated = validate_program(&program).expect("the fixture must be accepted");
        let row_ty = ResolvedType::Array {
            element: Box::new(ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            }),
            length: 2,
        };
        let grid_ty = ResolvedType::Array {
            element: Box::new(row_ty.clone()),
            length: 2,
        };
        let expected = [
            ("make", "[1, 2]", &row_ty),
            ("grid", "[[5, 6], [7, 8]]", &grid_ty),
            ("host", "[19, 20]", &row_ty),
            ("host", "[[21, 22], [23, 24]]", &grid_ty),
        ];

        assert_eq!(validated.array_literal_value_sites().len(), expected.len());
        for (owner, literal, ty) in expected {
            let site = at(source, literal);
            let plan = validated
                .array_literal_value_at(site)
                .unwrap_or_else(|| panic!("missing literal plan for {literal}"));
            assert_eq!(&plan.ty, ty, "{literal}");
            let function = program
                .functions
                .iter()
                .find(|definition| definition.name.value == owner)
                .expect("the fixture declares the owner");
            assert!(function.body.token.span.start <= site.start, "{literal}");
            assert!(site.end <= function.body.close.end, "{literal}");
        }
        for unrecorded in [
            "[9, 10]",
            "[11, 12]",
            "[[13, 14], [15, 16]]",
            "[13, 14]",
            "[17, 18]",
            "[5, 6]",
            "[21, 22]",
        ] {
            assert_eq!(
                validated.array_literal_value_at(at(source, unrecorded)),
                None,
                "{unrecorded}"
            );
        }
    }

    #[test]
    fn plan_integration_preserves_existing_array_rejections() {
        let source = "fn main() -> i32 { let xs: [i32; 2] = if true { [1, 2] } else { [3, 4] }; return xs[0]; }\n";
        validate_program(&parse_ok(source)).expect("typed array branches are supported");
        for (source, expected) in [
            (
                "fn main() -> i32 { let xs: [i32; 2] = [1, 2]; let ys: [i32; 2] = [1, 2]; let same = xs == ys; return 0; }\n",
                "`==` does not accept",
            ),
            (
                "fn main() -> i32 { let xs = [1, 2]; return 0; }\n",
                "an array literal without a type annotation is unsupported",
            ),
        ] {
            let diagnostics = validate_program(&parse_ok(source))
                .expect_err("the existing unsupported boundary must remain rejected");
            assert!(
                diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.message.contains(expected)),
                "{source}: {diagnostics:?}"
            );
        }

        let rejected =
            "fn main() -> i32 { let mut xs: [i32; 2] = [1, 2]; xs = [1, 2, 3]; return 0; }\n";
        let failure = crate::compile(crate::CompileInput {
            source_name: "array-plan-gate.cyt",
            source: rejected,
        })
        .expect_err("a diagnostic input must not produce C source");
        assert_eq!(failure.diagnostics.len(), 1, "{failure:?}");
        assert!(
            failure.diagnostics[0].message.contains("expected")
                && failure.diagnostics[0].message.contains("found"),
            "{failure:?}"
        );
    }

    #[test]
    fn a_valid_program_yields_a_gate_carrying_the_analysis() {
        let source = "fn main() -> i32 { let value: u8 = 7; return 0; }\n";
        let program = parse_ok(source);

        let validated = validate_program(&program).expect("a valid program must build the gate");

        assert_eq!(
            *validated.resolved_type_at(at(source, "value")),
            ResolvedType::Int {
                width: IntWidth::W8,
                signed: false
            }
        );
        assert_eq!(
            validated.emission_for(at(source, "7")),
            IntegerEmission::LegacyDecimal
        );
        assert_eq!(validated.program().functions.len(), 1);
    }

    #[test]
    fn independent_mistakes_are_reported_together_in_source_order() {
        // 値域の違反と未定義変数は互いに独立した誤り。片方の診断を理由に他方の検査を
        // 省くと、この2件は同じ実行で揃わない。
        let source = "fn main() -> i32 { let narrow: u8 = 300; return absent; }\n";

        let diagnostics =
            validate_program(&parse_ok(source)).expect_err("both mistakes must be reported");

        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "300"));
        assert_eq!(diagnostics[1].span, at(source, "absent"));
    }

    #[test]
    fn a_single_diagnostic_still_prevents_the_gate() {
        for source in [
            "fn main() -> i32 { let wide = 9223372036854775808; return 0; }\n",
            "fn main() -> i32 { return absent; }\n",
        ] {
            assert!(validate_program(&parse_ok(source)).is_err(), "{source}");
        }
    }

    #[test]
    fn a_value_out_of_range_is_reported_exactly_once() {
        // 値域の検査は型検査だけが持つ。同じ誤りへ2件目が付かない
        let source = "fn main() -> i32 { let wide = 9223372036854775808; return 0; }\n";

        let diagnostics = validate_program(&parse_ok(source)).expect_err("out of range");

        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert_eq!(diagnostics[0].span, at(source, "9223372036854775808"));
    }

    #[test]
    fn a_wide_literal_is_accepted_wherever_the_context_asks_for_u64() {
        // 受理範囲の拡大。文脈が u64 を要求していれば、宣言の初期値に限らず通る
        for source in [
            "fn wide() -> u64 { return 18446744073709551615; }\n",
            "fn take(v: u64) -> u64 { return v; }\nfn main() -> u64 { return take(18446744073709551615); }\n",
            "struct Box { v: u64 }\nfn main() -> i32 { let b: Box = Box { v: 18446744073709551615 }; return 0; }\n",
        ] {
            assert!(
                validate_program(&parse_ok(source)).is_ok(),
                "{source}: {:?}",
                validate_program(&parse_ok(source)).err()
            );
        }
    }

    #[test]
    fn the_gate_exposes_structs_in_the_order_semantic_analysis_decided() {
        let source = concat!(
            "struct Outer { inner: Inner }\n",
            "struct Inner { value: i32 }\n",
            "fn main() -> i32 { return 0; }\n"
        );

        let program = parse_ok(source);
        let validated = validate_program(&program).expect("a valid program builds");

        let order = validated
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
        let names: Vec<&str> = order.iter().map(|id| validated.struct_name(*id)).collect();
        assert_eq!(names, vec!["Inner", "Outer"]);
        assert_eq!(validated.struct_fields(order[0])[0].name, "value");
    }

    #[test]
    fn the_gate_exposes_structs_and_every_required_array_wrapper_in_dependency_order() {
        let source = concat!(
            "struct Point { value: i32 }\n",
            "struct Holder { points: [Point; 2] }\n",
            "fn main() -> i32 {\n",
            "  let grid: [[i32; 3]; 2] = [[1, 2, 3], [4, 5, 6]];\n",
            "  let shared: [Point; 2] = [Point { value: 1 }, Point { value: 2 }];\n",
            "  return 0;\n",
            "}\n",
        );

        let program = parse_ok(source);
        let validated = validate_program(&program).expect("a valid program builds");
        let definitions = validated.type_definitions();

        assert_eq!(definitions.len(), 5, "{definitions:?}");
        assert_eq!(definitions[0], TypeDefinition::Struct(StructId(0)));
        assert_eq!(
            definitions[1],
            TypeDefinition::Array(ResolvedType::Array {
                element: Box::new(ResolvedType::Struct(StructId(0))),
                length: 2,
            })
        );
        assert_eq!(definitions[2], TypeDefinition::Struct(StructId(1)));
        assert!(matches!(
            &definitions[3],
            TypeDefinition::Array(ResolvedType::Array { element, length: 3 })
                if element.as_ref() == &ResolvedType::Int { width: IntWidth::W32, signed: true }
        ));
        assert!(matches!(
            &definitions[4],
            TypeDefinition::Array(ResolvedType::Array { element, length: 2 })
                if element.as_ref() == match &definitions[3] {
                    TypeDefinition::Array(ty) => ty,
                    _ => unreachable!(),
                }
        ));

        let repeated_program = parse_ok(source);
        let repeated = validate_program(&repeated_program).expect("the same input stays valid");
        assert_eq!(repeated.type_definitions(), definitions);
    }
    #[test]
    fn float_fidelity_direct_rounding_fixed_bits() {
        let cases = [
            ("1.000000059604644775390624", 0x3f800000),
            ("1.000000059604644775390625", 0x3f800000),
            ("1.000000059604644775390626", 0x3f800001),
            ("1.000000178813934326171875", 0x3f800002),
            ("1.0000000596046448", 0x3f800001),
            ("1.1754943508222875e-38", 0x00800000),
            ("1.401298464324817e-45", 1),
            ("7.006492321624085e-46", 0),
            ("0.0", 0),
        ];
        for (body, bits) in cases {
            for literal in [body.to_string(), format!("{body}f32")] {
                let source =
                    format!("fn main() -> i32 {{ let value: f32 = -{literal}; return 0; }}");
                let program = parse_ok(&source);
                let gate = validate_program(&program).unwrap();
                assert_eq!(
                    gate.float_emission_at(at(&source, &literal)),
                    FloatEmission::F32(bits),
                    "{literal}"
                );
                assert_eq!(
                    gate.float_plan_at(at(&source, &format!("-{literal}"))),
                    None
                );
                assert!(gate.float_operation_sites().is_empty());
            }
        }
    }

    #[test]
    fn float_fidelity_f64_midpoints_context_suffix_and_default() {
        for (literal, bits) in [
            (
                "1.00000000000000011102230246251565404236316680908203124",
                0x3ff0000000000000,
            ),
            (
                "1.00000000000000011102230246251565404236316680908203125",
                0x3ff0000000000000,
            ),
            (
                "1.00000000000000011102230246251565404236316680908203126",
                0x3ff0000000000001,
            ),
            ("2.2250738585072014e-308", 0x0010000000000000),
            ("4.9406564584124654e-324", 1),
            ("2.4703282292062327e-324", 0),
            ("0.0", 0),
            ("1.0_0f64", 0x3ff0000000000000),
        ] {
            for annotation in ["", ": f64"] {
                let source = format!(
                    "fn main() -> i32 {{ let value{annotation} = --{literal}; return 0; }}"
                );
                let program = parse_ok(&source);
                let gate = validate_program(&program).unwrap();
                assert_eq!(
                    gate.float_emission_at(at(&source, literal)),
                    FloatEmission::F64(bits)
                );
            }
        }
    }

    #[test]
    fn float_fidelity_all_pending_and_known_sites_are_retained() {
        for (expression, width) in [
            ("(1.0 + 2.0) * (3.0 - 4.0) / 5.0", FloatWidth::F64),
            ("(1.0 + 2.0) * (3.0 - 4.0) / 5.0f32", FloatWidth::F32),
            ("5.0f32 / ((1.0 + 2.0) * (3.0 - 4.0))", FloatWidth::F32),
        ] {
            let source = format!("fn main() -> i32 {{ let value = {expression}; return 0; }}");
            let program = parse_ok(&source);
            let gate = validate_program(&program).unwrap();
            assert_eq!(gate.float_operation_sites().len(), 4, "{expression}");
            for (site, plan) in gate.float_operation_sites() {
                assert_eq!(plan.width, width);
                assert_eq!(gate.float_plan_at(*site), Some(plan));
            }
            for op in [FloatOp::Add, FloatOp::Sub, FloatOp::Mul, FloatOp::Div] {
                assert!(gate.float_operation_sites().iter().any(|(_, p)| p.op == op));
            }
            let second = validate_program(&program).unwrap();
            assert_eq!(gate.float_operation_sites(), second.float_operation_sites());
        }
        let source = "fn main() -> i32 { let a: f32 = 1.0; let b: f32 = 2.0; let c = (a + b) < (3.0 * 4.0); let d = -a; return 0; }";
        let program = parse_ok(source);
        let gate = validate_program(&program).unwrap();
        assert_eq!(gate.float_operation_sites().len(), 2);
        assert_eq!(
            gate.float_plan_at(at(source, "a + b")).unwrap().width,
            FloatWidth::F32
        );
        assert_eq!(
            gate.float_plan_at(at(source, "3.0 * 4.0")).unwrap().width,
            FloatWidth::F32
        );
        assert_eq!(
            gate.float_plan_at(at(source, "(a + b) < (3.0 * 4.0)")),
            None
        );
        assert_eq!(gate.float_plan_at(at(source, "-a")), None);
    }

    #[test]
    #[should_panic(expected = "was not accepted")]
    fn float_fidelity_missing_literal_panics() {
        let program = parse_ok("fn main() -> i32 { return 0; }");
        validate_program(&program)
            .unwrap()
            .float_emission_at(Span::new(0, 1));
    }
    #[test]
    fn float_fidelity_contexts_and_every_exact_site() {
        let source = "struct Point { x: f32 } fn take(x: f32) -> f32 { return x; } fn value() -> f32 { return 1.0000000596046448; } fn main() -> i32 { let a: [f32; 1] = [1.0000000596046448]; let p = Point { x: 1.0000000596046448 }; let b = take(1.0000000596046448); let mut c: f32 = 0.0; c = 1.0000000596046448; let d: f32 = (2.0 + 3.0) * (4.0 - 5.0) / 6.0; return 0; }";
        let program = parse_ok(source);
        let gate = validate_program(&program).unwrap();
        for (start, literal) in source.match_indices("1.0000000596046448") {
            assert_eq!(
                gate.float_emission_at(Span::new(start, start + literal.len())),
                FloatEmission::F32(0x3f800001)
            );
        }
        for (fragment, op) in [
            ("2.0 + 3.0", FloatOp::Add),
            ("4.0 - 5.0", FloatOp::Sub),
            ("2.0 + 3.0) * (4.0 - 5.0", FloatOp::Mul),
            ("2.0 + 3.0) * (4.0 - 5.0) / 6.0", FloatOp::Div),
        ] {
            assert_eq!(
                gate.float_plan_at(at(source, fragment)),
                Some(&FloatPlan {
                    op,
                    width: FloatWidth::F32
                }),
                "{fragment}"
            );
        }
        assert_eq!(gate.float_operation_sites().len(), 4);
    }

    #[test]
    fn loop_control_codegen_accepts_valid_break_and_continue() {
        let result = crate::compile(crate::CompileInput {
            source_name: "test.cyt",
            source: "fn main() { while true { break; } }",
        });
        let c_code = result.expect("break is accepted by codegen");
        assert!(c_code.contains("goto cytlus_break_0;"));
        assert!(c_code.contains("cytlus_break_0:;"));

        let result = crate::compile(crate::CompileInput {
            source_name: "test.cyt",
            source: "fn main() { while true { continue; } }",
        });
        let c_code = result.expect("continue is accepted by codegen");
        assert!(c_code.contains("goto cytlus_continue_0;"));
        assert!(c_code.contains("cytlus_continue_0:;"));
    }
}

#[cfg(test)]
#[path = "validated/closure_tests.rs"]
mod closure_tests;

#[cfg(test)]
mod closure_evaluation_tests;
