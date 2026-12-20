use super::{CExpr, CExprContext, CExprForm, CodeGenerator, Demand};
use crate::ast::{BlockStatement, Expression, MatchArm};
use crate::creserved::NamePosition;
use crate::diagnostic::Span;
use crate::types::{
    EnumId, EvaluationPlanKind, MatchArmPlan, MatchPlan, MatchSubjectCapture, ResolvedBinding,
    ResolvedPattern, StructId, VariantId,
};
use std::sync::Arc;

#[cfg_attr(test, derive(Debug, PartialEq, Eq))]
enum Cond {
    Test {
        path: String,
        check: PatternCheck,
    },
    StringEqual {
        path: String,
        value: Arc<str>,
    },
    And(Vec<Cond>),
    Or(Vec<Cond>),
    Select {
        cond: Box<Cond>,
        then: Box<Cond>,
        otherwise: Box<Cond>,
    },
    Read {
        path: String,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum PatternCheck {
    Tag(VariantId),
    Integer(i128),
    IntegerAtLeast(i128),
    IntegerBelow(i128),
    Bool(bool),
}

struct MatchPath {
    text: String,
    pointer: bool,
}

impl MatchPath {
    fn subject(capture: &MatchSubjectCapture, temp: &str) -> Self {
        Self {
            text: temp.to_string(),
            pointer: matches!(capture, MatchSubjectCapture::ObservedPlace { .. }),
        }
    }

    fn member(&self, member: &str) -> Self {
        let separator = if self.pointer { "->" } else { "." };
        Self {
            text: format!("{}{separator}{member}", self.text),
            pointer: false,
        }
    }

    fn read(&self) -> String {
        if self.pointer {
            format!("*{}", self.text)
        } else {
            self.text.clone()
        }
    }
}

impl Cond {
    #[cfg(test)]
    fn render(&self) -> String {
        self.render_with(&|_, _| unreachable!("scalar tree rendering does not use string names"))
    }

    fn render_with(&self, render_string: &impl Fn(&str, &str) -> String) -> String {
        match self {
            Self::Test { path, check } => match check {
                PatternCheck::Tag(variant) => format!("{path} == UINT64_C({})", variant.0),
                PatternCheck::Integer(value) => {
                    format!("{path} == {}", pattern_integer_constant(*value))
                }
                PatternCheck::IntegerAtLeast(value) => {
                    format!("{path} >= {}", pattern_integer_constant(*value))
                }
                PatternCheck::IntegerBelow(value) => {
                    format!("{path} < {}", pattern_integer_constant(*value))
                }
                PatternCheck::Bool(true) => path.clone(),
                PatternCheck::Bool(false) => format!("!{path}"),
            },
            Self::StringEqual { path, value } => render_string(path, value),
            Self::And(terms) => format!(
                "({})",
                terms
                    .iter()
                    .map(|term| match term {
                        Self::Or(_) => format!("({})", term.render_with(render_string)),
                        _ => term.render_with(render_string),
                    })
                    .collect::<Vec<_>>()
                    .join(" && ")
            ),
            Self::Or(alternatives) => alternatives
                .iter()
                .map(|alternative| match alternative {
                    Self::And(_) => alternative.render_with(render_string),
                    _ => format!("({})", alternative.render_with(render_string)),
                })
                .collect::<Vec<_>>()
                .join(" || "),
            Self::Select {
                cond,
                then,
                otherwise,
            } => format!(
                "{} ? {} : {}",
                cond.render_with(render_string),
                then.render_with(render_string),
                otherwise.render_with(render_string)
            ),
            Self::Read { path } => path.clone(),
        }
    }
}

fn pattern_integer_constant(value: i128) -> String {
    if value == i128::from(i64::MIN) {
        "INT64_MIN".to_string()
    } else if value > i128::from(i64::MAX) {
        format!("UINT64_C({value})")
    } else if value < 0 {
        format!("({value})")
    } else {
        value.to_string()
    }
}

impl CodeGenerator<'_> {
    /// enumのC99型定義を出力します。
    ///
    /// 全variantが空のenumは`u64` tagのみを持つstructとし、空のunionや空のstructを生成しません。
    /// payloadを持つvariantが1つでもある場合はunionを出し、空variantと混在するときだけ
    /// union先頭に`unsigned char`の空memberを置きます。
    pub(super) fn generate_enum(&mut self, id: EnumId) {
        let schema = self.validated.enum_schema(id);
        let enum_name = self.names.enum_c_name(id).to_string();
        let tag_member = self.names.enum_tag_member().to_string();
        let has_payload = schema
            .variants
            .iter()
            .any(|variant| !variant.payload.is_empty());
        let has_nullary = schema
            .variants
            .iter()
            .any(|variant| variant.payload.is_empty());

        self.emit("typedef struct {");
        self.indent_level += 1;
        self.emit(&format!("u64 {tag_member};"));
        if has_payload {
            let payload_member = self.names.enum_payload_member().to_string();
            self.emit("union {");
            self.indent_level += 1;
            if has_nullary {
                let empty_member = self.names.enum_empty_member().to_string();
                self.emit(&format!("unsigned char {empty_member};"));
            }
            for variant in &schema.variants {
                if variant.payload.is_empty() {
                    continue;
                }
                let variant_member = self.names.enum_variant_member(variant.id).to_string();
                self.emit("struct {");
                self.indent_level += 1;
                for (index, payload) in variant.payload.iter().enumerate() {
                    let field_member = self.names.enum_field_member(index);
                    let declarator = self.c_decl(&payload.ty, field_member);
                    self.emit(&format!("{declarator};"));
                }
                self.indent_level -= 1;
                self.emit(&format!("}} {variant_member};"));
            }
            self.indent_level -= 1;
            self.emit(&format!("}} {payload_member};"));
        }
        self.indent_level -= 1;
        self.emit(&format!("}} {enum_name};"));
    }

    /// 順序化一時slotを必要としないconstructorをC99複合リテラルとして描画します。
    pub(super) fn render_constructor(
        &self,
        site: Span,
        arguments: &[Expression],
        replacements: &[(Span, CExpr)],
    ) -> (String, CExprForm) {
        let constructor = self
            .body()
            .constructor_at(site)
            .expect("constructor site must have a resolved enum and variant");
        let arguments: Vec<_> = arguments
            .iter()
            .map(|argument| self.generate_initializer_with(argument, replacements))
            .collect();
        (
            self.render_enum_value(constructor.enum_id, constructor.variant_id, &arguments),
            CExprForm::Postfix,
        )
    }

    pub(super) fn render_enum_value(
        &self,
        enum_id: EnumId,
        variant_id: VariantId,
        arguments: &[String],
    ) -> String {
        let schema = self.validated.enum_schema(enum_id);
        let enum_name = self.names.enum_c_name(enum_id);
        let tag_member = self.names.enum_tag_member();
        let tag_value = format!("UINT64_C({})", variant_id.0);
        let has_payload = schema
            .variants
            .iter()
            .any(|variant| !variant.payload.is_empty());

        if arguments.is_empty() {
            if has_payload {
                let payload_member = self.names.enum_payload_member();
                let empty_member = self.names.enum_empty_member();
                format!(
                    "({enum_name}){{ .{tag_member} = {tag_value}, .{payload_member} = {{ .{empty_member} = 0 }} }}"
                )
            } else {
                format!("({enum_name}){{ .{tag_member} = {tag_value} }}")
            }
        } else {
            let payload_member = self.names.enum_payload_member();
            let variant_member = self.names.enum_variant_member(variant_id);
            let fields: Vec<_> = arguments
                .iter()
                .enumerate()
                .map(|(index, value)| {
                    let field_member = self.names.enum_field_member(index);
                    format!(".{field_member} = {value}")
                })
                .collect();
            format!(
                "({enum_name}){{ .{tag_member} = {tag_value}, .{payload_member} = {{ .{variant_member} = {{ {} }} }} }}",
                fields.join(", ")
            )
        }
    }

    /// 複数の順序感受引数を持つconstructorをsource順にpayloadへ格納し、最後にtagを確定します。
    pub(super) fn render_ordered_constructor(
        &self,
        site: Span,
        arguments: &[Expression],
        target: &str,
        replacements: &[(Span, CExpr)],
        prefix: &mut Vec<String>,
    ) {
        let constructor = self
            .body()
            .constructor_at(site)
            .expect("ordered constructor site must have a resolved enum and variant");
        let payload_member = self.names.enum_payload_member();
        let variant_member = self.names.enum_variant_member(constructor.variant_id);
        for (index, value) in arguments.iter().enumerate() {
            let field_member = self.names.enum_field_member(index);
            self.render_aggregate_member(
                value,
                &format!("{target}.{payload_member}.{variant_member}.{field_member}"),
                replacements,
                prefix,
            );
        }
        let tag_member = self.names.enum_tag_member();
        prefix.push(format!(
            "{target}.{tag_member} = UINT64_C({})",
            constructor.variant_id.0
        ));
    }

    /// 文としての `match` を C の分岐文として生成します。
    pub(super) fn generate_match_statement(
        &mut self,
        site: Span,
        scrutinee: &Expression,
        arms: &[MatchArm<BlockStatement>],
    ) {
        self.emit_match_branches(site, scrutinee, arms, |generator, index| {
            generator.emit_block_body(&arms[index].body);
        });
    }

    /// 文位置に置かれた Unit 型の式 `match` を C の分岐文として生成します。
    pub(super) fn generate_expression_match_statement(
        &mut self,
        site: Span,
        scrutinee: &Expression,
        arms: &[MatchArm<Box<Expression>>],
    ) {
        self.emit_match_branches(site, scrutinee, arms, |generator, index| {
            generator.indent_level += 1;
            generator.generate_expression_statement(&arms[index].body);
            generator.indent_level -= 1;
        });
    }

    /// 式としての `match` を scrutinee の単回捕捉 + 条件演算子連鎖として描画します。
    pub(super) fn render_match_expression(
        &self,
        site: Span,
        scrutinee: &Expression,
        arms: &[MatchArm<Box<Expression>>],
        replacements: &[(Span, CExpr)],
        demand: Demand,
    ) -> CExpr {
        let plan = self
            .body()
            .match_plan_at(site)
            .expect("match expression must have a MatchPlan");
        self.record_plan(site, EvaluationPlanKind::Match);
        let (mut parts, subject_var) =
            self.match_subject_setup(scrutinee, &plan.subject, replacements);
        if self.needs_subject_touch(plan, &subject_var) {
            parts.push(format!("(void){subject_var}"));
        }

        let arm_demand = if plan.result_type == crate::types::ResolvedType::Unit {
            demand
        } else {
            Demand::Value
        };
        let arm_count = plan.arms.len();
        let last_index = arm_count - 1;
        let mut combined = self.render_match_expression_arm(
            &plan.subject,
            &subject_var,
            &plan.arms[last_index],
            &arms[last_index].body,
            arm_demand,
            replacements,
        );
        for index in (0..last_index).rev() {
            let cond = self.match_arm_condition(
                &plan.subject,
                &subject_var,
                &plan.arms[index],
                arms[index].guard.as_deref(),
                replacements,
            );
            let arm_value = self.render_match_expression_arm(
                &plan.subject,
                &subject_var,
                &plan.arms[index],
                &arms[index].body,
                arm_demand,
                replacements,
            );
            combined = format!("{cond} ? {arm_value} : {combined}");
        }
        parts.push(combined);
        CExpr {
            text: parts.join(", "),
            form: CExprForm::Comma,
        }
    }

    fn emit_match_branches<B>(
        &mut self,
        site: Span,
        scrutinee: &Expression,
        arms: &[MatchArm<B>],
        mut emit_arm_body: impl FnMut(&mut Self, usize),
    ) {
        let plan = self
            .body()
            .match_plan_at(site)
            .expect("match site must have a MatchPlan")
            .clone();
        if self
            .validated
            .propagation_evaluation_at(self.body_context(), scrutinee.span())
            .is_some()
            || arms.iter().any(|arm| {
                arm.guard.as_ref().is_some_and(|guard| {
                    self.validated
                        .propagation_evaluation_at(self.body_context(), guard.span())
                        .is_some()
                })
            })
        {
            self.emit_propagating_match_branches(site, scrutinee, arms, emit_arm_body);
            return;
        }
        self.record_plan(site, EvaluationPlanKind::Match);
        let (setup, subject_var) = self.match_subject_setup(scrutinee, &plan.subject, &[]);
        for step in setup {
            self.emit(&format!("{step};"));
        }
        if self.needs_subject_touch(&plan, &subject_var) {
            self.emit(&format!("(void){subject_var};"));
        }

        let arm_count = plan.arms.len();
        for (index, (arm, arm_plan)) in arms.iter().zip(&plan.arms).enumerate() {
            if arm_count == 1 {
                self.emit("{");
            } else if index == 0 {
                let cond = self.match_arm_condition(
                    &plan.subject,
                    &subject_var,
                    arm_plan,
                    arm.guard.as_deref(),
                    &[],
                );
                self.emit(&format!("if ({cond}) {{"));
            } else if index + 1 < arm_count {
                let cond = self.match_arm_condition(
                    &plan.subject,
                    &subject_var,
                    arm_plan,
                    arm.guard.as_deref(),
                    &[],
                );
                self.emit(&format!("}} else if ({cond}) {{"));
            } else {
                self.emit("} else {");
            }

            let assigns =
                self.match_arm_binding_assignments(&plan.subject, &subject_var, arm_plan, false);
            self.indent_level += 1;
            for assign in assigns {
                self.emit(&format!("{assign};"));
            }
            self.indent_level -= 1;
            emit_arm_body(self, index);
        }
        self.emit("}");
    }

    pub(super) fn evaluate_match_expression(
        &mut self,
        site: Span,
        scrutinee: &Expression,
        arms: &[MatchArm<Box<Expression>>],
        storage: Option<&crate::types::EvaluationTempRequest>,
    ) -> CExpr {
        self.emit_propagating_match_branches(site, scrutinee, arms, |generator, index| {
            generator.evaluate_value_tail(
                &arms[index].body,
                storage,
                CExprContext::AssignmentValue,
            );
        });
        CExpr {
            text: storage.map_or_else(
                || "(void)0".into(),
                |storage| self.temp_for(storage.key).to_owned(),
            ),
            form: CExprForm::Atom,
        }
    }

    fn emit_propagating_match_branches<B>(
        &mut self,
        site: Span,
        scrutinee: &Expression,
        arms: &[MatchArm<B>],
        mut emit_arm_body: impl FnMut(&mut Self, usize),
    ) {
        let plan = self
            .body()
            .match_plan_at(site)
            .expect("validated match plan")
            .clone();
        self.record_plan(site, EvaluationPlanKind::Match);
        let (setup, subject_var) = if self
            .validated
            .propagation_evaluation_at(self.body_context(), scrutinee.span())
            .is_some()
        {
            let value = if let (
                MatchSubjectCapture::ObservedPlace { .. },
                Expression::ReferenceArgument { place, .. },
            ) = (&plan.subject, scrutinee)
            {
                let propagation = self
                    .validated
                    .propagation_evaluation_at(self.body_context(), scrutinee.span())
                    .unwrap();
                self.record_plan(scrutinee.span(), EvaluationPlanKind::Propagation);
                for kind in &propagation.reuses {
                    self.record_plan(scrutinee.span(), *kind);
                }
                let place = self.evaluate_expression(place);
                CExpr {
                    text: format!(
                        "&{}",
                        super::in_context(
                            place,
                            CExprContext::Operand {
                                parent: CExprForm::Prefix,
                                side: super::OperandSide::Right
                            }
                        )
                    ),
                    form: CExprForm::Prefix,
                }
            } else {
                self.evaluate_expression(scrutinee)
            };
            match &plan.subject {
                MatchSubjectCapture::OwnedValue { .. } => {
                    self.match_subject_setup(scrutinee, &plan.subject, &[(scrutinee.span(), value)])
                }
                MatchSubjectCapture::ObservedPlace { key, .. } => {
                    let name = self.temp_for(*key).to_owned();
                    (
                        vec![format!(
                            "{name} = {}",
                            super::in_context(value, CExprContext::AssignmentValue)
                        )],
                        name,
                    )
                }
            }
        } else {
            self.match_subject_setup(scrutinee, &plan.subject, &[])
        };
        for step in setup {
            self.emit(&format!("{step};"));
        }
        if self.needs_subject_touch(&plan, &subject_var) {
            self.emit(&format!("(void){subject_var};"));
        }
        self.emit("do {");
        self.indent_level += 1;
        for (index, (arm, arm_plan)) in arms.iter().zip(&plan.arms).enumerate() {
            let condition =
                self.match_arm_condition(&plan.subject, &subject_var, arm_plan, None, &[]);
            if index + 1 == arms.len() {
                self.emit("{");
            } else {
                self.emit(&format!("if ({condition}) {{"));
            }
            self.indent_level += 1;
            if let Some(guard) = &arm.guard {
                for assign in
                    self.match_arm_binding_assignments(&plan.subject, &subject_var, arm_plan, true)
                {
                    self.emit(&format!("{assign};"));
                }
                let guard =
                    super::in_context(self.evaluate_expression(guard), CExprContext::Condition);
                self.emit(&format!("if ({guard}) {{"));
                self.indent_level += 1;
            }
            for assign in
                self.match_arm_binding_assignments(&plan.subject, &subject_var, arm_plan, false)
            {
                self.emit(&format!("{assign};"));
            }
            emit_arm_body(self, index);
            self.emit("break;");
            if arm.guard.is_some() {
                self.indent_level -= 1;
                self.emit("}");
            }
            self.indent_level -= 1;
            self.emit("}");
        }
        self.indent_level -= 1;
        self.emit("} while (0);");
    }

    fn render_match_expression_arm(
        &self,
        subject: &MatchSubjectCapture,
        subject_var: &str,
        arm_plan: &MatchArmPlan,
        body: &Expression,
        demand: Demand,
        replacements: &[(Span, CExpr)],
    ) -> String {
        let mut parts = self.match_arm_binding_assignments(subject, subject_var, arm_plan, false);
        let raw_value = super::in_context(
            self.render_expression_for(body, replacements, true, demand),
            CExprContext::AssignmentValue,
        );
        let value = if demand == Demand::Discard {
            format!("(void)({raw_value})")
        } else {
            raw_value
        };
        if parts.is_empty() {
            return value;
        }
        parts.push(value);
        format!("({})", parts.join(", "))
    }

    fn match_subject_setup(
        &self,
        scrutinee: &Expression,
        subject: &MatchSubjectCapture,
        replacements: &[(Span, CExpr)],
    ) -> (Vec<String>, String) {
        match subject {
            MatchSubjectCapture::OwnedValue { key, .. } => {
                let temp = self.temp_for(*key).to_string();
                let rhs = self.expression_in_with(
                    scrutinee,
                    CExprContext::AssignmentValue,
                    replacements,
                    true,
                );
                (vec![format!("{temp} = {rhs}")], temp)
            }
            MatchSubjectCapture::ObservedPlace { anchors, key, .. } => {
                let temp = self.temp_for(*key).to_string();
                match scrutinee {
                    Expression::ReferenceArgument { place, .. } => {
                        let (mut parts, addr) = self.render_place_pointer_parts(
                            place,
                            anchors
                                .iter()
                                .map(|capture| (capture.anchor.access, capture.key)),
                            replacements,
                        );
                        parts.push(format!("{temp} = {addr}"));
                        (parts, temp)
                    }
                    Expression::Identifier(ident) => {
                        let name = self.names.c_name(&ident.value, NamePosition::BlockScope);
                        (vec![format!("{temp} = {name}")], temp)
                    }
                    other => {
                        unreachable!("unexpected observed match scrutinee: {other:?}")
                    }
                }
            }
        }
    }

    fn match_arm_condition(
        &self,
        subject: &MatchSubjectCapture,
        subject_var: &str,
        arm: &MatchArmPlan,
        guard: Option<&Expression>,
        replacements: &[(Span, CExpr)],
    ) -> String {
        let pattern = self
            .pattern_condition(&arm.pattern, &MatchPath::subject(subject, subject_var))
            .map_or_else(
                || "1".to_string(),
                |cond| self.render_match_condition(&cond),
            );
        let Some(guard) = guard else {
            return pattern;
        };
        let mut steps = self.match_arm_binding_assignments(subject, subject_var, arm, true);
        steps.push(self.expression_in_with(
            guard,
            CExprContext::AssignmentValue,
            replacements,
            true,
        ));
        format!("({pattern}) && ({})", steps.join(", "))
    }

    fn pattern_condition(&self, pattern: &ResolvedPattern, path: &MatchPath) -> Option<Cond> {
        let mut terms = Vec::new();
        self.append_pattern_tests(pattern, path, &mut terms);
        match terms.len() {
            0 | 1 => terms.pop(),
            _ => Some(Cond::And(terms)),
        }
    }

    fn render_match_condition(&self, condition: &Cond) -> String {
        condition.render_with(&|path, value| {
            let names = self.names.string_names();
            let helper = names
                .eq
                .as_deref()
                .expect("a string pattern implies a comparison name");
            let literal = super::strings::string_literal(value, names);
            self.match_string_eq_used.set(true);
            format!("{helper}({path}, {literal})")
        })
    }

    fn append_pattern_tests(
        &self,
        pattern: &ResolvedPattern,
        path: &MatchPath,
        terms: &mut Vec<Cond>,
    ) {
        let check = match pattern {
            ResolvedPattern::Wildcard | ResolvedPattern::Binding { .. } => return,
            ResolvedPattern::Variant {
                variant, payload, ..
            } => {
                terms.push(Cond::Test {
                    path: path.member(self.names.enum_tag_member()).text,
                    check: PatternCheck::Tag(*variant),
                });
                for (index, child) in payload.iter().enumerate() {
                    self.append_pattern_tests(
                        child,
                        &self.payload_path(path, *variant, index),
                        terms,
                    );
                }
                return;
            }
            ResolvedPattern::Tuple(elements) => {
                for (index, child) in elements.iter().enumerate() {
                    self.append_pattern_tests(
                        child,
                        &path.member(self.names.tuple_member(index)),
                        terms,
                    );
                }
                return;
            }
            ResolvedPattern::Or(alternatives) => {
                if let Some(conditions) = alternatives
                    .iter()
                    .map(|alternative| self.pattern_condition(&alternative.pattern, path))
                    .collect::<Option<Vec<_>>>()
                {
                    terms.push(Cond::Or(conditions));
                }
                return;
            }
            ResolvedPattern::Integer { value, .. } => PatternCheck::Integer(*value),
            ResolvedPattern::IntegerRange { interval, ty } => {
                // `char` is stored as a `u32`, so its comparisons are skipped against the u32 domain.
                let domain = match ty {
                    crate::types::ResolvedType::Int { width, signed } => {
                        crate::types::IntegerInterval::domain(*width, *signed)
                    }
                    _ => crate::types::IntegerInterval {
                        first: 0,
                        limit: 1 << 32,
                    },
                };
                for check in [
                    (interval.first > domain.first)
                        .then_some(PatternCheck::IntegerAtLeast(interval.first)),
                    (interval.limit < domain.limit)
                        .then_some(PatternCheck::IntegerBelow(interval.limit)),
                ]
                .into_iter()
                .flatten()
                {
                    terms.push(Cond::Test {
                        path: path.read(),
                        check,
                    });
                }
                return;
            }
            ResolvedPattern::Struct { id, fields } => {
                for (child, member) in self.struct_pattern_paths(*id, fields, path) {
                    self.append_pattern_tests(child, &member, terms);
                }
                return;
            }
            ResolvedPattern::Array(elements) => {
                for (child, member) in self.array_pattern_paths(elements, path) {
                    self.append_pattern_tests(child, &member, terms);
                }
                return;
            }
            ResolvedPattern::Bool(value) => PatternCheck::Bool(*value),
            ResolvedPattern::String(value) => {
                terms.push(Cond::StringEqual {
                    path: path.read(),
                    value: Arc::clone(value),
                });
                return;
            }
        };
        terms.push(Cond::Test {
            path: path.read(),
            check,
        });
    }

    fn payload_path(&self, path: &MatchPath, variant: VariantId, index: usize) -> MatchPath {
        let payload = self.names.enum_payload_member();
        let variant = self.names.enum_variant_member(variant);
        let field = self.names.enum_field_member(index);
        path.member(&format!("{payload}.{variant}.{field}"))
    }

    pub(super) fn enum_payload_value(
        &self,
        value: &str,
        variant: VariantId,
        index: usize,
    ) -> String {
        self.payload_path(
            &MatchPath {
                text: value.to_owned(),
                pointer: false,
            },
            variant,
            index,
        )
        .read()
    }

    fn struct_pattern_paths<'a>(
        &'a self,
        id: StructId,
        patterns: &'a [ResolvedPattern],
        path: &'a MatchPath,
    ) -> impl Iterator<Item = (&'a ResolvedPattern, MatchPath)> {
        let fields = self.validated.struct_fields(id);
        debug_assert_eq!(fields.len(), patterns.len());
        patterns.iter().zip(fields).map(|(pattern, field)| {
            let member = self.names.c_name(&field.name, NamePosition::Member);
            (pattern, path.member(member.as_ref()))
        })
    }

    fn array_pattern_paths<'a>(
        &'a self,
        elements: &'a [(u64, ResolvedPattern)],
        path: &'a MatchPath,
    ) -> impl Iterator<Item = (&'a ResolvedPattern, MatchPath)> {
        let items = self.names.array_items();
        elements
            .iter()
            .map(move |(index, element)| (element, path.member(&format!("{items}[{index}]"))))
    }

    fn pattern_binding_value(
        &self,
        pattern: &ResolvedPattern,
        declaration: Span,
        path: &MatchPath,
    ) -> Option<Cond> {
        match pattern {
            ResolvedPattern::Binding {
                declaration: binding,
            } if *binding == declaration => Some(Cond::Read { path: path.read() }),
            ResolvedPattern::Variant {
                variant, payload, ..
            } => payload.iter().enumerate().find_map(|(index, child)| {
                self.pattern_binding_value(
                    child,
                    declaration,
                    &self.payload_path(path, *variant, index),
                )
            }),
            ResolvedPattern::Tuple(elements) => {
                elements.iter().enumerate().find_map(|(index, child)| {
                    self.pattern_binding_value(
                        child,
                        declaration,
                        &path.member(self.names.tuple_member(index)),
                    )
                })
            }
            ResolvedPattern::Struct { id, fields } => self
                .struct_pattern_paths(*id, fields, path)
                .find_map(|(child, member)| {
                    self.pattern_binding_value(child, declaration, &member)
                }),
            ResolvedPattern::Array(elements) => {
                self.array_pattern_paths(elements, path)
                    .find_map(|(child, member)| {
                        self.pattern_binding_value(child, declaration, &member)
                    })
            }
            ResolvedPattern::Or(alternatives) => {
                let (last, preceding) = alternatives
                    .split_last()
                    .expect("or-pattern needs alternatives");
                let mut value = self.pattern_binding_value(&last.pattern, declaration, path)?;
                for alternative in preceding.iter().rev() {
                    let then = self
                        .pattern_binding_value(&alternative.pattern, declaration, path)
                        .expect("every alternative must supply the same bindings");
                    value = match self.pattern_condition(&alternative.pattern, path) {
                        Some(cond) => Cond::Select {
                            cond: Box::new(cond),
                            then: Box::new(then),
                            otherwise: Box::new(value),
                        },
                        None => then,
                    };
                }
                Some(value)
            }
            _ => None,
        }
    }

    fn match_arm_binding_assignments(
        &self,
        subject: &MatchSubjectCapture,
        subject_var: &str,
        arm: &MatchArmPlan,
        before_guard: bool,
    ) -> Vec<String> {
        let path = MatchPath::subject(subject, subject_var);
        let mut assignments = Vec::with_capacity(2 * arm.bindings.len());
        for capture in &arm.bindings {
            let used_by_guard = arm
                .guard
                .as_ref()
                .is_some_and(|guard| guard.captures.contains(&capture.declaration));
            if used_by_guard != before_guard {
                continue;
            }
            let value = self
                .pattern_binding_value(&arm.pattern, capture.declaration, &path)
                .expect("binding capture requires a matching pattern");
            let temp = self.temp_for(capture.key);
            assignments.push(format!("{temp} = {}", self.render_match_condition(&value)));
            // 未使用の名前付き束縛で -Werror=unused-but-set-variable を起こさない
            assignments.push(format!("(void){temp}"));
        }
        assignments
    }

    pub(super) fn pattern_let_condition(
        &self,
        pattern: &ResolvedPattern,
        root_var: &str,
    ) -> String {
        let path = MatchPath {
            text: root_var.to_string(),
            pointer: false,
        };
        match self.pattern_condition(pattern, &path) {
            Some(cond) => self.render_match_condition(&cond),
            None => "1".to_string(),
        }
    }

    pub(super) fn pattern_binding_declarations(
        &self,
        pattern: &crate::ast::Pattern,
        arm: &crate::types::ResolvedMatchArm,
        subject: &str,
    ) -> Vec<String> {
        if arm.bindings.is_empty() {
            return vec![format!("(void){subject};")];
        }
        let mut identifiers = Vec::new();
        pattern.collect_binding_identifiers(&mut identifiers);
        let values = self.pattern_binding_values(&arm.pattern, &arm.bindings, subject);
        let mut declarations = Vec::new();
        for (binding, value) in arm.bindings.iter().zip(values) {
            let ident = identifiers
                .iter()
                .find(|id| id.token.span == binding.declaration)
                .expect("validated pattern binding has a source identifier");
            let name = self.names.c_name(&ident.value, NamePosition::BlockScope);
            let decl = self.c_const_decl(&binding.ty, name);
            declarations.push(format!("{decl} = {value};"));
            declarations.push(format!("(void){name};"));
        }
        declarations
    }

    fn pattern_binding_values(
        &self,
        pattern: &ResolvedPattern,
        bindings: &[ResolvedBinding],
        root_var: &str,
    ) -> Vec<String> {
        let path = MatchPath {
            text: root_var.to_string(),
            pointer: false,
        };
        bindings
            .iter()
            .map(|binding| {
                let value = self
                    .pattern_binding_value(pattern, binding.declaration, &path)
                    .expect("binding capture requires a matching pattern");
                self.render_match_condition(&value)
            })
            .collect()
    }

    fn needs_subject_touch(&self, plan: &MatchPlan, subject_var: &str) -> bool {
        let arms = &plan.arms;
        if matches!(arms.as_slice(), [only] if only.bindings.is_empty()) {
            return true;
        }
        if !arms.iter().any(|arm| arm.guard.is_some())
            || arms.iter().any(|arm| !arm.bindings.is_empty())
        {
            return false;
        }
        let path = MatchPath::subject(&plan.subject, subject_var);
        arms.iter()
            .take(arms.len() - 1)
            .all(|arm| self.pattern_condition(&arm.pattern, &path).is_none())
    }
}

#[cfg(test)]
mod tests;
