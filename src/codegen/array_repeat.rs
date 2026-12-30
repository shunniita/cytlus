use super::{CExpr, CExprContext, CExprForm, CodeGenerator, in_context};
use crate::ast::Expression;
use crate::creserved::NamePosition;
use crate::diagnostic::Span;
use crate::semantic::SemanticModel;
use crate::types::{RepeatFill, RepeatPlan, ResolvedType};

impl CodeGenerator<'_> {
    /// 繰り返しリテラルなら、値の式と計画を返します。
    pub(super) fn repeat_literal<'e>(
        &self,
        expr: &'e Expression,
    ) -> Option<(&'e Expression, &RepeatPlan)> {
        let Expression::ArrayLiteral {
            elements,
            repeat: Some(_),
            ..
        } = expr
        else {
            return None;
        };
        let plan = self
            .body()
            .repeat_literal_at(expr.span())
            .expect("a typed repeat literal has a plan");
        Some((&elements[0], plan))
    }

    /// ゼロで埋める繰り返しリテラルの初期化子。省いた残りの要素は C がゼロにします。
    pub(super) fn zero_initializer(&self, expr: &Expression) -> Option<String> {
        let (value, plan) = self.repeat_literal(expr)?;
        if plan.fill != RepeatFill::Zero {
            return None;
        }
        let value = self.zero_initializer(value).unwrap_or_else(|| {
            in_context(
                self.render_expression_with(value, &[], true),
                CExprContext::AssignmentValue,
            )
        });
        Some(format!("{{ {{ {value} }} }}"))
    }

    pub(super) fn render_repeat_literal(
        &self,
        expr: &Expression,
        replacements: &[(Span, CExpr)],
    ) -> Option<CExpr> {
        let (value, plan) = self.repeat_literal(expr)?;
        Some(match &plan.fill {
            RepeatFill::Zero => CExpr {
                text: format!(
                    "({}){}",
                    self.names.array_type(&plan.ty),
                    self.zero_initializer(expr)?
                ),
                form: CExprForm::Postfix,
            },
            RepeatFill::Declared(name) => {
                let target = self.names.c_name(name, NamePosition::BlockScope);
                CExpr {
                    text: self.fill_call(target, value, plan, replacements),
                    form: CExprForm::Postfix,
                }
            }
            RepeatFill::Temporary => {
                let target = self.temp_at(expr.span());
                CExpr {
                    text: format!(
                        "{}, {target}",
                        self.fill_call(target, value, plan, replacements)
                    ),
                    form: CExprForm::Comma,
                }
            }
        })
    }

    fn fill_call(
        &self,
        target: &str,
        value: &Expression,
        plan: &RepeatPlan,
        replacements: &[(Span, CExpr)],
    ) -> String {
        let element = plan.element();
        let listed = value.listed_elements().is_some()
            && self.ordered_aggregate_key(value).is_none()
            && !replacements.iter().any(|(site, _)| *site == value.span());
        let value = if listed {
            // 並べた要素の初期化子は、型名を付けないと実引数にできない。
            let initializer = self.generate_initializer_with(value, replacements);
            format!("({}){initializer}", self.names.array_type(element))
        } else {
            self.expression_in_with(value, CExprContext::AssignmentValue, replacements, true)
        };
        format!(
            "{}({target}.{}, {}, {value})",
            self.names.repeat_names().function(element),
            self.names.array_items(),
            plan.length(),
        )
    }

    /// 残す本体が使う要素型の補助関数だけを出力します。
    pub(super) fn repeat_helpers(&self) -> Vec<String> {
        let used: Vec<&ResolvedType> = self
            .validated
            .body_uses(SemanticModel::repeat_literal_sites)
            .filter(|((body, _), plan)| {
                plan.fill != RepeatFill::Zero && self.keep_set.keeps_body(*body)
            })
            .map(|(_, plan)| plan.element())
            .collect();
        if used.is_empty() {
            return Vec::new();
        }
        let names = self.names.repeat_names();
        let (items, count, value, index) = (&names.items, &names.count, &names.value, &names.index);
        let i64_type = self.c_type(&ResolvedType::Int {
            width: crate::types::IntWidth::W64,
            signed: true,
        });
        names
            .functions()
            .filter(|(element, _)| used.contains(element))
            .map(|(element, function)| {
                format!(
                    "static void {function}({}, {i64_type} {count}, {}) {{\n    \
                     {i64_type} {index};\n    \
                     for ({index} = 0; {index} < {count}; {index}++) {{ {items}[{index}] = {value}; }}\n}}",
                    self.c_decl(element, &format!("*{items}")),
                    self.c_decl(element, value),
                )
            })
            .collect()
    }
}
