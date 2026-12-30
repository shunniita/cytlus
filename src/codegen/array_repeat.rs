use super::{CExpr, CExprContext, CExprForm, CodeGenerator, in_context};
use crate::ast::Expression;
use crate::types::{RepeatFill, RepeatPlan};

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
        match plan.fill {
            RepeatFill::Zero => {
                let value = self.zero_initializer(value).unwrap_or_else(|| {
                    in_context(
                        self.render_expression_with(value, &[], true),
                        CExprContext::AssignmentValue,
                    )
                });
                Some(format!("{{ {{ {value} }} }}"))
            }
        }
    }

    pub(super) fn render_repeat_literal(&self, expr: &Expression) -> Option<CExpr> {
        let (_, plan) = self.repeat_literal(expr)?;
        let initializer = self.zero_initializer(expr)?;
        Some(CExpr {
            text: format!("({}){initializer}", self.names.array_type(&plan.ty)),
            form: CExprForm::Postfix,
        })
    }
}
