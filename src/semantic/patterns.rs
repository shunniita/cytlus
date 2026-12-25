use std::collections::{HashMap, HashSet};

use super::evaluation::{BodyNode, walk_body, walk_node};
use super::tagged_unions::{resolve_enum_variant, resolve_pattern_enum, resolve_pattern_struct};
use super::typing::{PendingInt, TypingContext, check_integer_pattern_literal};
use super::{record_used_type, report_duplicate};
use crate::ast::{
    Expression, ForEachBinding, Identifier, IntegerPatternLiteral, Mutability, Parameter, Pattern,
    RangeEnd, Statement,
};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::numeric::IntegerMagnitude;
use crate::token::Token;
use crate::types::{
    EnumId, IntegerInterval, MatchMode, ParameterPassing, ResolvedAlternative, ResolvedBinding,
    ResolvedMatchArm, ResolvedPattern, ResolvedType, StructSchema, TypeSyntax,
};

mod coverage;

pub(super) const FLOAT_PATTERN_REJECTED: &str = "floating-point literal patterns are not supported; bind the value and compare it in a guard, e.g. `v if std.approx_eq::<f64>(v, 0.3, 1e-9)`";
pub(super) use coverage::check_coverage;
pub(super) use coverage::{PatternRegion, PatternRegions};
pub(crate) use coverage::{check_irrefutable_coverage, pattern_is_irrefutable};

pub(super) fn check_arm_pattern(
    pattern: &Pattern,
    ty: &ResolvedType,
    mode: MatchMode,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedMatchArm> {
    let span = pattern_span(pattern);
    let legacy_variant = match pattern {
        Pattern::Variant { variant, .. } => Some(variant.token.span),
        _ => None,
    };
    let diagnostics_before = cx.diagnostics.len();
    report_float_literals(pattern, cx.diagnostics);
    let invalid_at_declaration = cx.globals.source_types.invalid_match_pattern_at(span);
    let ty = (!invalid_at_declaration).then_some(ty);
    let mut checker = PatternChecker {
        cx,
        mode,
        binding_kind: "variable",
        representatives: HashMap::new(),
    };
    let mut bindings = Vec::new();
    let pattern = checker.check_pattern(pattern, ty, &mut bindings);
    let bindings = checker.declare_bindings(bindings);
    if invalid_at_declaration {
        // 束縛名の回復で出る診断も宣言時に報告済み
        cx.diagnostics.truncate(diagnostics_before);
        return None;
    }
    if cx.diagnostics.len() != diagnostics_before {
        cx.matches.invalid_patterns.insert(span);
        return None;
    }
    Some(ResolvedMatchArm {
        span,
        legacy_variant,
        pattern: pattern?,
        bindings,
        guard: None,
    })
}

struct BoundName<'pat> {
    ident: &'pat Identifier,
    determined: Option<(ResolvedType, Span)>,
}

impl BoundName<'_> {
    fn name(&self) -> &str {
        &self.ident.value
    }
}

type BindingSet<'pat> = Vec<BoundName<'pat>>;

struct PatternChecker<'a, 'cx, 'pat> {
    cx: &'a mut TypingContext<'cx>,
    mode: MatchMode,
    binding_kind: &'static str,
    representatives: HashMap<&'pat str, &'pat Identifier>,
}

impl<'pat> PatternChecker<'_, '_, 'pat> {
    fn check_pattern(
        &mut self,
        pattern: &'pat Pattern,
        ty: Option<&ResolvedType>,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedPattern> {
        let span = pattern_span(pattern);
        match pattern {
            Pattern::Wildcard(_) => ty
                .filter(|ty| !ty.contains_unknown())
                .map(|_| ResolvedPattern::Wildcard),
            Pattern::Binding(ident) => self.check_binding(ident, ty, bindings),
            Pattern::Variant {
                type_name,
                variant,
                payload,
                rest,
                ..
            } => {
                let Some(ty) = ty else {
                    return self.recover_children(payload, bindings);
                };
                let expected = match ty {
                    ResolvedType::Enum(id) => Some(*id),
                    ResolvedType::Unknown => None,
                    _ => {
                        self.report_shape("a variant pattern", ty, span);
                        return self.recover_children(payload, bindings);
                    }
                };
                self.check_variant(
                    type_name,
                    variant,
                    payload,
                    rest.map(|(offset, _)| offset),
                    expected,
                    bindings,
                )
            }
            Pattern::Tuple { elements, rest, .. } => {
                self.check_tuple(elements, rest.map(|(offset, _)| offset), ty, span, bindings)
            }
            Pattern::Array { elements, rest, .. } => {
                self.check_array(elements, rest.map(|(offset, _)| offset), ty, span, bindings)
            }
            Pattern::Struct {
                type_name,
                fields,
                rest,
                ..
            } => self.check_struct(type_name, fields, rest.is_some(), ty, span, bindings),
            Pattern::Integer {
                minus,
                token,
                magnitude,
            } => {
                let ty = ty?;
                if !ty.is_integer() {
                    self.report_shape("an integer literal pattern", ty, span);
                    return None;
                }
                match resolve_integer_pattern(token, *minus, *magnitude, ty) {
                    Ok(pattern) => Some(pattern),
                    Err(diagnostic) => {
                        self.cx.diagnostics.push(diagnostic);
                        None
                    }
                }
            }
            Pattern::IntegerRange {
                first,
                last,
                endpoint,
            } => {
                let ty = ty?;
                let ResolvedType::Int { .. } = *ty else {
                    self.report_shape("an integer range pattern", ty, span);
                    return None;
                };
                match resolve_integer_range(first, last, endpoint, ty) {
                    Ok(interval) => Some(ResolvedPattern::IntegerRange {
                        interval,
                        ty: ty.clone(),
                    }),
                    Err(diagnostic) => {
                        self.cx.diagnostics.push(diagnostic);
                        None
                    }
                }
            }
            Pattern::Char { value, .. } => {
                let ty = ty?;
                if *ty == ResolvedType::Char {
                    Some(ResolvedPattern::Integer {
                        value: i128::from(u32::from(*value)),
                        ty: ResolvedType::Char,
                    })
                } else {
                    self.report_shape("a character literal pattern", ty, span);
                    None
                }
            }
            Pattern::CharRange {
                first,
                last,
                endpoint,
                ..
            } => {
                let ty = ty?;
                if *ty != ResolvedType::Char {
                    self.report_shape("a character range pattern", ty, span);
                    return None;
                }
                match resolve_char_range(*first, *last, endpoint, span) {
                    Ok(interval) => Some(ResolvedPattern::IntegerRange {
                        interval,
                        ty: ResolvedType::Char,
                    }),
                    Err(diagnostic) => {
                        self.cx.diagnostics.push(diagnostic);
                        None
                    }
                }
            }
            // Reported up front by `report_float_literals`, which also reaches recovery paths.
            Pattern::Float { .. } => None,
            Pattern::String { value, .. } => {
                let ty = ty?;
                if *ty == ResolvedType::Str {
                    Some(ResolvedPattern::String(value.as_str().into()))
                } else {
                    self.report_shape("a string literal pattern", ty, span);
                    None
                }
            }
            Pattern::Bool { value, .. } => {
                let ty = ty?;
                if *ty == ResolvedType::Bool {
                    Some(ResolvedPattern::Bool(*value))
                } else {
                    self.report_shape("a `bool` literal pattern", ty, span);
                    None
                }
            }
            Pattern::Or(alternatives) => self.check_or(alternatives, ty, bindings),
        }
    }

    fn check_binding(
        &mut self,
        ident: &'pat Identifier,
        ty: Option<&ResolvedType>,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedPattern> {
        let representative = *self.representatives.entry(&ident.value).or_insert(ident);
        let ty = ty.filter(|ty| !ty.contains_unknown());
        bindings.push(BoundName {
            ident,
            determined: ty.cloned().map(|ty| (ty, ident.token.span)),
        });
        let ty = ty?;
        if self.mode == MatchMode::Observe && self.cx.move_kinds.contains_move(ty) {
            self.cx.report(
                "cannot bind a move payload in an observed `match`; use `_` to ignore it"
                    .to_string(),
                ident.token.span,
            );
            return None;
        }
        Some(ResolvedPattern::Binding {
            declaration: representative.token.span,
        })
    }

    fn declare_bindings(&mut self, bindings: BindingSet<'pat>) -> Vec<ResolvedBinding> {
        let mut types: HashMap<_, _> = bindings
            .into_iter()
            .filter_map(|binding| {
                binding
                    .determined
                    .map(|(ty, _)| (binding.ident.value.as_str(), ty))
            })
            .collect();
        let mut representatives: Vec<_> = self.representatives.values().copied().collect();
        representatives.sort_unstable_by_key(|ident| ident.token.span.start);
        representatives
            .into_iter()
            .map(|ident| {
                // 最初の候補にない名前も登録し、本体で未定義の派生診断を出さない。
                let ty = types
                    .remove(ident.value.as_str())
                    .unwrap_or(ResolvedType::Unknown);
                super::typing::declare_immutable_binding(ident, ty.clone(), self.cx);
                ResolvedBinding {
                    declaration: ident.token.span,
                    ty,
                }
            })
            .collect()
    }

    fn check_struct(
        &mut self,
        type_name: &TypeSyntax,
        fields: &'pat [(Identifier, Pattern)],
        has_rest: bool,
        ty: Option<&ResolvedType>,
        span: Span,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedPattern> {
        let expected = ty.and_then(|ty| match ty {
            ResolvedType::Struct(id) => resolve_pattern_struct(type_name, *id, self.cx),
            _ => {
                self.report_shape("a struct pattern", ty, span);
                None
            }
        });
        let expected = expected.filter(|&id| {
            !super::owned_string::report_internal_use(
                id,
                "cannot be destructured",
                type_name.span(),
                self.cx,
            ) && !super::allocator::report_internal_use(
                id,
                "cannot be destructured",
                type_name.span(),
                self.cx,
            )
        });
        let patterns = fields.iter().map(|(_, pattern)| pattern);
        let Some(id) = expected else {
            self.check_children(patterns, std::iter::repeat(None), bindings);
            return None;
        };
        let schema = &self.cx.globals.structs[id.0];
        let diagnostics_before = self.cx.diagnostics.len();
        let indexed_fields = self.index_struct_fields(schema, type_name.span(), fields, has_rest);
        let children = self.check_children(
            indexed_fields.iter().map(|(_, pattern)| *pattern),
            indexed_fields
                .iter()
                .map(|(index, _)| index.map(|index| &schema.fields[index].ty)),
            bindings,
        )?;
        if self.cx.diagnostics.len() != diagnostics_before {
            return None;
        }
        let mut ordered = vec![ResolvedPattern::Wildcard; schema.fields.len()];
        for ((index, _), child) in indexed_fields.into_iter().zip(children) {
            ordered[index?] = child;
        }
        Some(ResolvedPattern::Struct {
            id,
            fields: ordered,
        })
    }

    fn index_struct_fields(
        &mut self,
        schema: &StructSchema,
        name: Span,
        fields: &'pat [(Identifier, Pattern)],
        has_rest: bool,
    ) -> Vec<(Option<usize>, &'pat Pattern)> {
        let mut seen = vec![false; schema.fields.len()];
        let indices = fields
            .iter()
            .filter_map(|(field, pattern)| {
                let Some(index) = schema
                    .fields
                    .iter()
                    .position(|item| item.name == field.value)
                else {
                    self.cx.report(
                        format!("`{}` has no field `{}`", schema.name, field.value),
                        field.token.span,
                    );
                    return Some((None, pattern));
                };
                if std::mem::replace(&mut seen[index], true) {
                    report_duplicate(self.cx.diagnostics, "field", &field.value, field.token.span);
                    return None;
                }
                Some((Some(index), pattern))
            })
            .collect();
        if has_rest {
            return indices;
        }
        let missing: Vec<_> = schema
            .fields
            .iter()
            .zip(seen)
            .filter_map(|(field, seen)| (!seen).then_some(field.name.as_str()))
            .collect();
        if !missing.is_empty() {
            self.cx.report(
                format!(
                    "`{}` pattern is missing field(s) `{}`",
                    schema.name,
                    missing.join("`, `")
                ),
                name,
            );
        }
        indices
    }

    fn check_array(
        &mut self,
        elements: &'pat [Pattern],
        rest: Option<usize>,
        ty: Option<&ResolvedType>,
        span: Span,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedPattern> {
        let Some(ty) = ty else {
            return self.recover_children(elements, bindings);
        };
        let ResolvedType::Array { element, length } = ty else {
            self.report_shape("an array pattern", ty, span);
            return self.recover_children(elements, bindings);
        };
        let Some(positions) = array_pattern_positions(elements.len(), rest, *length) else {
            let message = if rest.is_some() {
                format!(
                    "an array pattern with `..` can name at most {length} elements, found {}",
                    elements.len()
                )
            } else {
                format!(
                    "expected an array pattern with {length} elements, found {}",
                    elements.len()
                )
            };
            self.cx.report(message, span);
            return self.recover_children(elements, bindings);
        };
        if elements.is_empty() && element.contains_unknown() {
            return None;
        }
        let children = self.check_children(
            elements,
            std::iter::repeat(Some(element.as_ref())),
            bindings,
        )?;
        Some(ResolvedPattern::Array(positions.zip(children).collect()))
    }

    fn check_tuple(
        &mut self,
        elements: &'pat [Pattern],
        rest: Option<usize>,
        ty: Option<&ResolvedType>,
        span: Span,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedPattern> {
        let Some(ty) = ty else {
            return self.recover_children(elements, bindings);
        };
        let ResolvedType::Tuple(types) = ty else {
            self.report_shape("a tuple pattern", ty, span);
            return self.recover_children(elements, bindings);
        };
        if elements.len() != types.len() && rest.is_none() {
            self.cx.report(
                format!(
                    "expected a tuple pattern with {} elements, found {}",
                    types.len(),
                    elements.len()
                ),
                span,
            );
            return self.recover_children(elements, bindings);
        }
        let Some(gap) = types.len().checked_sub(elements.len()) else {
            self.cx.report(
                format!(
                    "a tuple pattern with `..` can name at most {} elements, found {}",
                    types.len(),
                    elements.len()
                ),
                span,
            );
            return self.recover_children(elements, bindings);
        };
        let offset = rest.unwrap_or(elements.len());
        let expected = types[..offset]
            .iter()
            .chain(&types[offset + gap..])
            .map(Some);
        let mut children = self.check_children(elements, expected, bindings)?;
        if gap > 0 {
            children.splice(
                offset..offset,
                std::iter::repeat_n(ResolvedPattern::Wildcard, gap),
            );
        }
        Some(ResolvedPattern::Tuple(children))
    }

    fn check_variant(
        &mut self,
        type_name: &TypeSyntax,
        variant: &Identifier,
        patterns: &'pat [Pattern],
        rest: Option<usize>,
        expected: Option<EnumId>,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedPattern> {
        let enum_id = resolve_pattern_enum(type_name, expected, self.cx);
        if let (Some(expected), Some(actual)) = (expected, enum_id)
            && expected != actual
        {
            let expected_name = &self.cx.globals.enums[expected.0].name;
            let actual_name = &self.cx.globals.enums[actual.0].name;
            self.cx.report(
                format!("expected enum `{expected_name}`, found `{actual_name}`"),
                type_name.span(),
            );
        }
        // 別enumでも存在しないvariantはその名前の位置で診断する
        let resolved = enum_id.and_then(|id| {
            resolve_enum_variant(id, variant, self.cx).map(|resolved| (id, resolved))
        });
        let Some((enum_id, resolved)) = resolved else {
            return self.recover_children(patterns, bindings);
        };
        if expected != Some(enum_id) {
            return self.recover_children(patterns, bindings);
        }

        let arity = resolved.payload.len();
        let explicit = patterns.len();
        let gap = arity.checked_sub(explicit);
        let Some(gap) = gap.filter(|gap| rest.is_some() || *gap == 0) else {
            let enum_name = &self.cx.globals.enums[enum_id.0].name;
            let message = if rest.is_some() {
                format!(
                    "pattern for `{enum_name}::{}` with `..` can name at most {arity} payload fields, found {explicit}",
                    variant.value
                )
            } else {
                format!(
                    "pattern for `{enum_name}::{}` expects {arity} binding(s), found {explicit}",
                    variant.value
                )
            };
            self.cx.report(message, variant.token.span);
            return self.recover_children(patterns, bindings);
        };
        let offset = rest.unwrap_or(explicit);
        let types = resolved.payload[..offset]
            .iter()
            .chain(&resolved.payload[offset + gap..])
            .map(|field| Some(&field.ty));
        let mut payload = self.check_children(patterns, types, bindings)?;
        if gap > 0 {
            payload.splice(
                offset..offset,
                std::iter::repeat_n(ResolvedPattern::Wildcard, gap),
            );
        }
        Some(ResolvedPattern::Variant {
            enum_id,
            variant: resolved.id,
            payload,
        })
    }

    fn check_children<'a>(
        &mut self,
        patterns: impl IntoIterator<Item = &'pat Pattern>,
        types: impl IntoIterator<Item = Option<&'a ResolvedType>>,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<Vec<ResolvedPattern>> {
        let checked: Vec<_> = patterns
            .into_iter()
            .zip(types)
            .map(|(pattern, ty)| {
                let mut child_bindings = Vec::new();
                let checked = self.check_pattern(pattern, ty, &mut child_bindings);
                for binding in child_bindings {
                    if bindings
                        .iter()
                        .any(|earlier| earlier.name() == binding.name())
                    {
                        report_duplicate(
                            self.cx.diagnostics,
                            self.binding_kind,
                            binding.name(),
                            binding.ident.token.span,
                        );
                    } else {
                        bindings.push(binding);
                    }
                }
                checked
            })
            .collect();
        checked.into_iter().collect()
    }

    fn recover_children(
        &mut self,
        patterns: &'pat [Pattern],
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedPattern> {
        // 親の位置が解決できなくても、子の束縛名は候補間の検査に使う。
        let _ = self.check_children(patterns, std::iter::repeat(None), bindings);
        None
    }

    fn check_or(
        &mut self,
        alternatives: &'pat [Pattern],
        ty: Option<&ResolvedType>,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedPattern> {
        let (first, rest) = alternatives
            .split_first()
            .expect("an or-pattern has alternatives");
        let mut checked = vec![self.check_alternative(first, ty, bindings)];
        let first_len = bindings.len();
        let mut name_mismatch = false;
        let mut type_mismatch = false;
        for alternative in rest {
            let mut candidate = Vec::new();
            checked.push(self.check_alternative(alternative, ty, &mut candidate));
            if !name_mismatch && let Some(name) = differing_name(&bindings[..first_len], &candidate)
            {
                self.cx.report(
                    format!("`{name}` must be bound in every alternative"),
                    pattern_span(alternative),
                );
                name_mismatch = true;
            }
            for binding in candidate {
                type_mismatch |= self.merge_alternative_binding(bindings, binding, type_mismatch);
            }
        }
        bindings.truncate(first_len);
        checked
            .into_iter()
            .collect::<Option<_>>()
            .map(ResolvedPattern::Or)
    }

    fn check_alternative(
        &mut self,
        alternative: &'pat Pattern,
        ty: Option<&ResolvedType>,
        bindings: &mut BindingSet<'pat>,
    ) -> Option<ResolvedAlternative> {
        Some(ResolvedAlternative {
            span: pattern_span(alternative),
            pattern: self.check_pattern(alternative, ty, bindings)?,
        })
    }

    fn merge_alternative_binding(
        &mut self,
        bindings: &mut BindingSet<'pat>,
        binding: BoundName<'pat>,
        already_reported: bool,
    ) -> bool {
        let Some(first) = bindings
            .iter_mut()
            .find(|first| first.name() == binding.name())
        else {
            bindings.push(binding);
            return false;
        };
        let (Some((first_ty, _)), Some((ty, span))) = (&first.determined, &binding.determined)
        else {
            first.determined = first.determined.take().or(binding.determined);
            return false;
        };
        if already_reported || first_ty == ty {
            return false;
        }
        self.cx.report(
            format!(
                "`{}` has type `{}` here but `{}` in the first alternative",
                binding.name(),
                self.cx.show(ty),
                self.cx.show(first_ty),
            ),
            *span,
        );
        true
    }

    fn report_shape(&mut self, shape: &str, ty: &ResolvedType, span: Span) {
        if !ty.contains_unknown() {
            self.cx
                .report(format!("{shape} cannot match `{}`", self.cx.show(ty)), span);
        }
    }
}

fn resolve_integer_pattern(
    token: &Token,
    minus: Option<Span>,
    magnitude: IntegerMagnitude,
    ty: &ResolvedType,
) -> Result<ResolvedPattern, Diagnostic> {
    let value = resolve_integer_value(token, minus, magnitude, ty)?;
    Ok(ResolvedPattern::Integer {
        value,
        ty: ty.clone(),
    })
}

fn resolve_integer_range(
    first: &IntegerPatternLiteral,
    last: &IntegerPatternLiteral,
    endpoint: &RangeEnd,
    ty: &ResolvedType,
) -> Result<IntegerInterval, Diagnostic> {
    let a = resolve_integer_value(&first.token, first.minus, first.magnitude, ty)?;
    let b = resolve_integer_value(&last.token, last.minus, last.magnitude, ty)?;
    let limit = b + i128::from(*endpoint == RangeEnd::Inclusive);
    if a >= limit {
        return Err(Diagnostic::new(
            "empty integer range pattern",
            integer_range_span(first, last),
        ));
    }
    Ok(IntegerInterval { first: a, limit })
}

fn resolve_char_range(
    first: char,
    last: char,
    endpoint: &RangeEnd,
    span: Span,
) -> Result<IntegerInterval, Diagnostic> {
    let first = i128::from(u32::from(first));
    let limit = i128::from(u32::from(last)) + i128::from(*endpoint == RangeEnd::Inclusive);
    if first >= limit {
        return Err(Diagnostic::new("empty character range pattern", span));
    }
    Ok(IntegerInterval { first, limit })
}

fn resolve_integer_value(
    token: &Token,
    minus: Option<Span>,
    magnitude: IntegerMagnitude,
    ty: &ResolvedType,
) -> Result<i128, Diagnostic> {
    let magnitude = i128::from(magnitude.value());
    let value = if minus.is_some() {
        -magnitude
    } else {
        magnitude
    };
    let literal = PendingInt {
        token: token.span,
        span: numeric_pattern_span(token, minus),
        value,
    };
    check_integer_pattern_literal(token, &literal, ty)?;
    Ok(value)
}

fn numeric_pattern_span(token: &Token, minus: Option<Span>) -> Span {
    Span::new(minus.unwrap_or(token.span).start, token.span.end)
}

fn integer_range_span(first: &IntegerPatternLiteral, last: &IntegerPatternLiteral) -> Span {
    Span::new(
        numeric_pattern_span(&first.token, first.minus).start,
        last.token.span.end,
    )
}

fn differing_name<'a>(
    first: &'a [BoundName<'_>],
    candidate: &'a [BoundName<'_>],
) -> Option<&'a str> {
    first
        .iter()
        .find(|binding| !candidate.iter().any(|other| other.name() == binding.name()))
        .or_else(|| {
            candidate
                .iter()
                .find(|binding| !first.iter().any(|other| other.name() == binding.name()))
        })
        .map(BoundName::name)
}

fn array_pattern_positions(
    explicit: usize,
    rest: Option<usize>,
    length: u64,
) -> Option<impl Iterator<Item = u64>> {
    let count = u64::try_from(explicit).ok()?;
    let gap = length.checked_sub(count)?;
    if rest.is_none() && gap != 0 {
        return None;
    }
    let prefix = u64::try_from(rest.unwrap_or(explicit)).ok()?;
    Some((0..prefix).chain(prefix + gap..length))
}

pub(super) fn report_float_patterns_in_constant(
    expression: &Expression,
    diagnostics: &mut Vec<Diagnostic>,
) {
    walk_node(BodyNode::Expression(expression), &mut |node| {
        report_float_patterns_in_node(node, diagnostics);
    });
}

fn report_float_patterns_in_node(node: BodyNode<'_>, diagnostics: &mut Vec<Diagnostic>) {
    match node {
        BodyNode::Expression(Expression::Match { arms, .. }) => {
            for arm in arms {
                report_float_literals(&arm.pattern, diagnostics);
            }
        }
        BodyNode::Statement(Statement::Match { arms, .. }) => {
            for arm in arms {
                report_float_literals(&arm.pattern, diagnostics);
            }
        }
        BodyNode::Statement(
            Statement::PatternLet { pattern, .. } | Statement::LetElse { pattern, .. },
        ) => report_float_literals(pattern, diagnostics),
        BodyNode::Statement(Statement::ForEach {
            binding: ForEachBinding::Pattern(pattern),
            ..
        }) => report_float_literals(pattern, diagnostics),
        BodyNode::Expression(Expression::FunctionLiteral { body, .. }) => {
            walk_body(body, &mut |node| {
                report_float_patterns_in_node(node, diagnostics)
            });
        }
        _ => {}
    }
}

/// Every float literal is rejected once, including those inside patterns that another error
/// makes the checker skip.
fn report_float_literals(pattern: &Pattern, diagnostics: &mut Vec<Diagnostic>) {
    match pattern {
        Pattern::Float { .. } => {
            diagnostics.push(Diagnostic::new(
                FLOAT_PATTERN_REJECTED,
                pattern_span(pattern),
            ));
        }
        Pattern::Variant { payload, .. } => {
            for child in payload {
                report_float_literals(child, diagnostics);
            }
        }
        Pattern::Tuple { elements, .. } | Pattern::Array { elements, .. } => {
            for child in elements {
                report_float_literals(child, diagnostics);
            }
        }
        Pattern::Struct { fields, .. } => {
            for (_, child) in fields {
                report_float_literals(child, diagnostics);
            }
        }
        Pattern::Or(alternatives) => {
            for child in alternatives {
                report_float_literals(child, diagnostics);
            }
        }
        Pattern::Wildcard(_)
        | Pattern::Binding(_)
        | Pattern::Integer { .. }
        | Pattern::IntegerRange { .. }
        | Pattern::Char { .. }
        | Pattern::CharRange { .. }
        | Pattern::Bool { .. }
        | Pattern::String { .. } => {}
    }
}

pub(super) fn pattern_span(pattern: &Pattern) -> Span {
    match pattern {
        Pattern::Wildcard(span)
        | Pattern::Bool { span, .. }
        | Pattern::String { span, .. }
        | Pattern::Char { span, .. }
        | Pattern::CharRange { span, .. } => *span,
        Pattern::Binding(ident) => ident.token.span,
        Pattern::Variant {
            type_name, close, ..
        }
        | Pattern::Struct {
            type_name, close, ..
        } => Span::new(type_name.span().start, close.end),
        Pattern::Tuple { open, close, .. } | Pattern::Array { open, close, .. } => {
            Span::new(open.start, close.end)
        }
        Pattern::Integer { minus, token, .. } | Pattern::Float { minus, token } => {
            numeric_pattern_span(token, *minus)
        }
        Pattern::IntegerRange { first, last, .. } => integer_range_span(first, last),
        Pattern::Or(alternatives) => {
            let [first, .., last] = alternatives.as_slice() else {
                unreachable!("an or-pattern has at least two alternatives");
            };
            Span::new(pattern_span(first).start, pattern_span(last).end)
        }
    }
}

fn collect_let_binding_identifiers<'a>(pattern: &'a Pattern, idents: &mut Vec<&'a Identifier>) {
    match pattern {
        Pattern::Binding(ident) => idents.push(ident),
        Pattern::Tuple { elements, .. } | Pattern::Array { elements, .. } => {
            for elem in elements {
                collect_let_binding_identifiers(elem, idents);
            }
        }
        Pattern::Struct { fields, .. } => {
            for (_, pat) in fields {
                collect_let_binding_identifiers(pat, idents);
            }
        }
        Pattern::Variant { payload, .. } => {
            for pat in payload {
                collect_let_binding_identifiers(pat, idents);
            }
        }
        Pattern::Or(alternatives) => {
            for alternative in alternatives {
                collect_let_binding_identifiers(alternative, idents);
            }
        }
        Pattern::Wildcard(_)
        | Pattern::Integer { .. }
        | Pattern::IntegerRange { .. }
        | Pattern::Char { .. }
        | Pattern::CharRange { .. }
        | Pattern::Float { .. }
        | Pattern::Bool { .. }
        | Pattern::String { .. } => {}
    }
}

pub(crate) struct PendingLetPattern<'p> {
    pub(crate) token_span: Span,
    pub(crate) span: Span,
    pub(crate) invalid_at_declaration: bool,
    pub(crate) pattern_ok: bool,
    pub(crate) declared_ty: ResolvedType,
    pub(crate) resolved_pattern: Option<ResolvedPattern>,
    pub(crate) pre_declared: Vec<(&'p str, Option<crate::semantic::scopes::BindingId>)>,
    pub(crate) representatives: Vec<&'p Identifier>,
    pub(crate) representative_names: HashSet<&'p str>,
    pub(crate) types: HashMap<&'p str, ResolvedType>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LetPatternKind {
    Plain,
    Else,
}

pub(crate) fn begin_let_pattern<'p>(
    token: &Token,
    pattern: &'p Pattern,
    value_type: Option<&TypeSyntax>,
    value: &Expression,
    cx: &mut TypingContext<'_>,
) -> PendingLetPattern<'p> {
    begin_owned_pattern(
        token.span,
        pattern,
        |cx| {
            let annotation = value_type.map(|syntax| {
                let ty = super::resolve_type(
                    syntax,
                    super::TypePosition::LetAnnotation,
                    cx.current_module,
                    cx.globals,
                    cx.diagnostics,
                );
                cx.move_kinds
                    .check_aggregate_storage(syntax, &ty, cx.diagnostics);
                cx.declarations.record_aggregate_uses(syntax, &ty);
                ty
            });
            let declared_ty = super::resolve_let_type(value, annotation, cx);
            // The subject temp is assigned, not initialized, so an array literal needs a planned value slot.
            if matches!(value, Expression::ArrayLiteral { .. }) && !declared_ty.contains_unknown() {
                cx.array_literal_values
                    .record(value.span(), declared_ty.clone());
            }
            cx.declarations.register(token.span, declared_ty.clone());
            declared_ty
        },
        cx,
    )
}

fn begin_owned_pattern<'p>(
    token_span: Span,
    pattern: &'p Pattern,
    initializer: impl FnOnce(&mut TypingContext<'_>) -> ResolvedType,
    cx: &mut TypingContext<'_>,
) -> PendingLetPattern<'p> {
    let span = pattern.span();
    let diagnostics_before = cx.diagnostics.len();
    let invalid_at_declaration = cx.globals.source_types.invalid_match_pattern_at(span);

    // 1. Collect all binding identifiers in the pattern
    let mut binding_idents = Vec::new();
    collect_let_binding_identifiers(pattern, &mut binding_idents);

    // 2. Pre-declare unique names in scopes as Initializing so RHS evaluation cannot use them
    let mut pre_declared: Vec<(&'p str, Option<crate::semantic::scopes::BindingId>)> = Vec::new();
    for ident in &binding_idents {
        if !pre_declared
            .iter()
            .any(|(name, _)| *name == ident.value.as_str())
        {
            let mut declaration_diagnostics = Vec::new();
            let id = cx.scopes.declare_binding(
                ident,
                Mutability::Immutable,
                cx.struct_names,
                cx.import_names,
                &mut declaration_diagnostics,
            );
            if let Some(keyword) = cx.defer_names.conflicts_with_earlier_defer(&ident.value) {
                cx.report(
                    format!(
                        "`{}` is used by an earlier `{keyword}` in this block and cannot be declared again",
                        ident.value
                    ),
                    ident.token.span,
                );
            } else {
                cx.diagnostics.extend(declaration_diagnostics);
            }
            pre_declared.push((ident.value.as_str(), id));
        }
    }

    let declared_ty = initializer(cx);
    report_float_literals(pattern, cx.diagnostics);

    // 4. Type check the pattern against the RHS type
    let pat_ty = (!invalid_at_declaration).then_some(&declared_ty);
    let mut bindings = Vec::new();
    let (resolved_pattern, representatives_map) = {
        let mut checker = PatternChecker {
            cx,
            mode: MatchMode::Owned,
            binding_kind: "variable",
            representatives: HashMap::new(),
        };
        let pattern = checker.check_pattern(pattern, pat_ty, &mut bindings);
        (pattern, checker.representatives)
    };

    let types: HashMap<_, _> = bindings
        .into_iter()
        .filter_map(|binding| {
            binding
                .determined
                .map(|(ty, _)| (binding.ident.value.as_str(), ty))
        })
        .collect();
    let mut representatives: Vec<_> = representatives_map.values().copied().collect();
    representatives.sort_unstable_by_key(|ident| ident.token.span.start);
    let representative_names: HashSet<&'p str> = representatives_map.into_keys().collect();

    if invalid_at_declaration {
        cx.diagnostics.truncate(diagnostics_before);
    }
    let pattern_ok = cx.diagnostics.len() == diagnostics_before && resolved_pattern.is_some();

    PendingLetPattern {
        token_span,
        span,
        invalid_at_declaration,
        pattern_ok,
        declared_ty,
        resolved_pattern,
        pre_declared,
        representatives,
        representative_names,
        types,
    }
}

pub(crate) fn finish_let_pattern(
    mut pending: PendingLetPattern<'_>,
    kind: LetPatternKind,
    cx: &mut TypingContext<'_>,
) {
    let Some(arm) = finish_owned_pattern(&mut pending, cx) else {
        return;
    };
    match kind {
        LetPatternKind::Plain => {
            if require_irrefutable_binding(&pending, &arm, cx) {
                cx.matches.record_let_pattern(pending.token_span, arm);
            }
        }
        LetPatternKind::Else => {
            let is_irrefutable = pattern_is_irrefutable(&pending.declared_ty, &arm, cx);
            if is_irrefutable {
                cx.matches.coverage_diagnostics.push(Diagnostic::new(
                    "irrefutable pattern in `let`-`else`: the `else` block can never run",
                    pending.span,
                ));
                cx.matches.invalid_patterns.insert(pending.span);
                return;
            }
            cx.matches.record_let_pattern(pending.token_span, arm);
            cx.matches.let_else_sites.push(pending.token_span);
        }
    }
}

fn finish_owned_pattern(
    pending: &mut PendingLetPattern<'_>,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedMatchArm> {
    let mut resolved_bindings: Vec<ResolvedBinding> = Vec::new();
    for ident in &pending.representatives {
        let ty = pending
            .types
            .remove(ident.value.as_str())
            .unwrap_or(ResolvedType::Unknown);
        cx.declarations.register(ident.token.span, ty.clone());
        if !ty.contains_unknown() {
            record_used_type(cx.used_types, &ty);
        }
        if let Some((_, Some(id))) = pending
            .pre_declared
            .iter()
            .find(|(name, _)| *name == ident.value.as_str())
        {
            if ty.contains_unknown() {
                cx.scopes.invalidate_binding(*id);
            } else {
                cx.scopes.complete_binding(*id, ty.clone());
            }
        }
        resolved_bindings.push(ResolvedBinding {
            declaration: ident.token.span,
            ty,
        });
    }

    for (name, id) in &pending.pre_declared {
        if let Some(id) = id
            && !pending.representative_names.contains(name)
        {
            cx.scopes.invalidate_binding(*id);
        }
    }

    if pending.invalid_at_declaration {
        return None;
    }
    if !pending.pattern_ok {
        cx.matches.invalid_patterns.insert(pending.span);
        return None;
    }

    Some(ResolvedMatchArm {
        span: pending.span,
        legacy_variant: None,
        pattern: pending.resolved_pattern.take().unwrap(),
        bindings: resolved_bindings,
        guard: None,
    })
}

fn require_irrefutable_binding(
    pending: &PendingLetPattern<'_>,
    arm: &ResolvedMatchArm,
    cx: &mut TypingContext<'_>,
) -> bool {
    let before = cx.matches.coverage_diagnostics.len();
    let irrefutable =
        check_irrefutable_coverage(pending.span, &pending.declared_ty, arm, "`let` binding", cx);
    if !irrefutable || cx.matches.coverage_diagnostics.len() != before {
        cx.matches.invalid_patterns.insert(pending.span);
        return false;
    }
    true
}

pub(super) fn check_iterator_binding(
    header: Span,
    pattern: &Pattern,
    payload: &ResolvedType,
    cx: &mut TypingContext<'_>,
) -> Option<ResolvedMatchArm> {
    let mut pending = begin_owned_pattern(header, pattern, |_| payload.clone(), cx);
    let arm = finish_owned_pattern(&mut pending, cx)?;
    require_irrefutable_binding(&pending, &arm, cx).then_some(arm)
}

pub(crate) fn check_let_pattern(
    token: &Token,
    pattern: &Pattern,
    value_type: Option<&TypeSyntax>,
    value: &Expression,
    cx: &mut TypingContext<'_>,
) {
    let pending = begin_let_pattern(token, pattern, value_type, value, cx);
    finish_let_pattern(pending, LetPatternKind::Plain, cx);
}

pub(crate) fn check_param_pattern(
    parameter: &Parameter,
    ty: &ResolvedType,
    passing: ParameterPassing,
    seen_single_param_names: &std::collections::HashSet<&str>,
    seen_pattern_param_names: &mut std::collections::HashSet<String>,
    cx: &mut TypingContext<'_>,
) -> Option<(Span, ResolvedMatchArm)> {
    let span = parameter.pattern.span();
    let diagnostics_before = cx.diagnostics.len();
    report_float_literals(&parameter.pattern, cx.diagnostics);
    let invalid_at_declaration = cx.globals.source_types.invalid_match_pattern_at(span);

    // 1. Check if parameter is a reference type (&T or &mut T)
    if !invalid_at_declaration
        && (passing != ParameterPassing::Value
            || matches!(parameter.param_type, TypeSyntax::Reference { .. }))
    {
        cx.report(
            "patterns are not supported in reference parameters".to_string(),
            span,
        );
        cx.matches.invalid_patterns.insert(span);
        // Declare the names with an unknown type so body uses do not add "undefined variable".
        let mut names = Vec::new();
        parameter.pattern.collect_binding_identifiers(&mut names);
        for name in names {
            cx.scopes.declare_parameter(
                name,
                Mutability::Immutable,
                cx.struct_names,
                cx.import_names,
                ResolvedType::Unknown,
            );
        }
        return None;
    }

    // 2. Type check the pattern against the parameter type
    let pat_ty = (!invalid_at_declaration).then_some(ty);
    let mut bindings = Vec::new();
    let (resolved_pattern, representatives_map) = {
        let mut checker = PatternChecker {
            cx,
            mode: MatchMode::Owned,
            binding_kind: "parameter",
            representatives: HashMap::new(),
        };
        let pattern = checker.check_pattern(&parameter.pattern, pat_ty, &mut bindings);
        (pattern, checker.representatives)
    };

    // 3. Check for duplicates across parameters
    let mut types: HashMap<_, _> = bindings
        .into_iter()
        .filter_map(|binding| {
            binding
                .determined
                .map(|(ty, _)| (binding.ident.value.as_str(), ty))
        })
        .collect();
    let mut representatives: Vec<_> = representatives_map.values().copied().collect();
    representatives.sort_unstable_by_key(|ident| ident.token.span.start);

    for ident in &representatives {
        if seen_single_param_names.contains(ident.value.as_str())
            || seen_pattern_param_names.contains(ident.value.as_str())
        {
            report_duplicate(cx.diagnostics, "parameter", &ident.value, ident.token.span);
        } else {
            seen_pattern_param_names.insert(ident.value.clone());
        }
    }

    // 4. Register bindings as parameters in scopes
    let mut resolved_bindings: Vec<ResolvedBinding> = Vec::new();
    for ident in &representatives {
        let binding_ty = types
            .remove(ident.value.as_str())
            .unwrap_or(ResolvedType::Unknown);
        cx.scopes.declare_parameter(
            ident,
            Mutability::Immutable,
            cx.struct_names,
            cx.import_names,
            binding_ty.clone(),
        );
        cx.declarations
            .register(ident.token.span, binding_ty.clone());
        if !binding_ty.contains_unknown() {
            record_used_type(cx.used_types, &binding_ty);
        }
        resolved_bindings.push(ResolvedBinding {
            declaration: ident.token.span,
            ty: binding_ty,
        });
    }

    if invalid_at_declaration {
        cx.diagnostics.truncate(diagnostics_before);
        return None;
    }
    let pattern_ok = cx.diagnostics.len() == diagnostics_before && resolved_pattern.is_some();
    if !pattern_ok {
        cx.matches.invalid_patterns.insert(span);
        return None;
    }

    let arm = ResolvedMatchArm {
        span,
        legacy_variant: None,
        pattern: resolved_pattern.unwrap(),
        bindings: resolved_bindings,
        guard: None,
    };

    // 5. Check refutability
    let coverage_diagnostics_before = cx.matches.coverage_diagnostics.len();
    let is_irrefutable = check_irrefutable_coverage(span, ty, &arm, "function parameter", cx);
    if !is_irrefutable || cx.matches.coverage_diagnostics.len() != coverage_diagnostics_before {
        cx.matches.invalid_patterns.insert(span);
        return None;
    }

    // 6. Success: return arm for recording by the caller after all parameters are validated
    Some((span, arm))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Statement;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::semantic::analyze_semantics;
    use crate::types::IntWidth;

    fn parse(source: &str) -> crate::ast::Program {
        let mut parser = Parser::new(Lexer::new(source.to_string()));
        let program = parser.parse_program();
        assert!(
            parser.diagnostics.is_empty(),
            "{source}: {:?}",
            parser.diagnostics
        );
        program
    }

    fn diagnostics(source: &str) -> Vec<crate::diagnostic::Diagnostic> {
        match analyze_semantics(&parse(source)) {
            Ok(_) => Vec::new(),
            Err(diagnostics) => diagnostics,
        }
    }

    fn rejects(source: &str, rejected: &str, message: &str) {
        assert_rejection(source, rejected, message, diagnostics(source));
    }

    fn assert_rejection(
        source: &str,
        rejected: &str,
        message: &str,
        diagnostics: Vec<crate::diagnostic::Diagnostic>,
    ) {
        let start = source.rfind(rejected).unwrap();
        assert_eq!(
            diagnostics,
            [crate::diagnostic::Diagnostic::new(
                message,
                Span::new(start, start + rejected.len())
            )],
            "{source}"
        );
    }

    #[test]
    fn a_pattern_suffix_does_not_infer_the_subject_type() {
        rejects(
            "fn f() -> i32 { return match (1) { 1u8 => 0, _ => 1 }; }",
            "1u8",
            "expected `i32`, found `u8`",
        );
    }

    #[test]
    fn array_rest_positions_use_only_explicit_elements() {
        let limit = i64::MAX as u64;
        let positions = |count, rest, length| {
            array_pattern_positions(count, rest, length).map(Iterator::collect::<Vec<_>>)
        };
        assert_eq!(positions(0, Some(0), limit), Some(vec![]));
        assert_eq!(positions(2, Some(1), limit), Some(vec![0, limit - 1]));
        assert_eq!(positions(2, Some(0), 2), Some(vec![0, 1]));
        assert_eq!(positions(2, Some(0), 1), None);
        assert_eq!(positions(2, None, 3), None);
    }

    #[test]
    fn array_rest_checks_length_before_child_type() {
        let cases = [
            (
                "[1, .., false]",
                "[1, .., false]",
                "an array pattern with `..` can name at most 1 elements, found 2",
            ),
            (
                "[.., 1]",
                "1",
                "an integer literal pattern cannot match `bool`",
            ),
        ];
        for (pattern, rejected, message) in cases {
            let source =
                format!("fn f(v: [bool; 1]) {{ match (v) {{ {pattern} => {{}}, _ => {{}} }} }}");
            rejects(&source, rejected, message);
        }
    }

    #[test]
    fn owned_tuple_and_bool_subjects_are_accepted() {
        for matched in [
            "match ((1, true)) { (value, true) => value, _ => 0 }",
            "match (true) { true | false => 1 }",
        ] {
            let diagnostics = diagnostics(&format!("fn f() -> i32 {{ return {matched}; }}"));
            assert!(diagnostics.is_empty(), "{matched}: {diagnostics:?}");
        }
    }

    fn integer_pattern(spelling: &str, ty: &ResolvedType) -> ResolvedPattern {
        let source = format!("fn f() {{ match (0) {{ {spelling} => {{}} }} }}");
        let program = parse(&source);
        let Statement::Match { arms, .. } = &program.functions[0].body.statements[0] else {
            panic!("expected a match statement");
        };
        let Pattern::Integer {
            token,
            minus,
            magnitude,
        } = &arms[0].pattern
        else {
            panic!("expected an integer pattern");
        };
        resolve_integer_pattern(token, *minus, *magnitude, ty).unwrap()
    }

    #[test]
    fn integer_patterns_store_the_value_and_position_type() {
        let ty = ResolvedType::Int {
            width: IntWidth::W8,
            signed: false,
        };
        for spelling in ["1", "0x1", "1u8"] {
            assert_eq!(
                integer_pattern(spelling, &ty),
                ResolvedPattern::Integer {
                    value: 1,
                    ty: ty.clone()
                },
                "{spelling}"
            );
        }
        let ty = ResolvedType::Int {
            width: IntWidth::W64,
            signed: true,
        };
        for spelling in ["-9223372036854775808", "-9223372036854775808i64"] {
            assert_eq!(
                integer_pattern(spelling, &ty),
                ResolvedPattern::Integer {
                    value: i128::from(i64::MIN),
                    ty: ty.clone()
                },
                "{spelling}"
            );
        }
    }

    #[test]
    fn integer_range_coverage_preserves_gaps_and_alternative_order() {
        let missing = "match (x) { 0..10 => 1, 11..=255 => 2 }";
        rejects(
            &format!("fn f(x: u8) -> i32 {{ return {missing}; }}"),
            missing,
            "non-exhaustive `match`: `10` is not covered",
        );
        rejects(
            "fn f(x: u8) -> i32 { return match (x) { 0..10 | 9 => 1, 10..=255 => 2 }; }",
            "9",
            "unreachable pattern",
        );
        rejects(
            "fn f(x: u8) -> i32 { return match (x) { 0..6 => 1, 6..12 => 2, 3..12 => 3, _ => 4 }; }",
            "3..12",
            "unreachable `match` arm",
        );
        let nested =
            "match ((x, b)) { (0..=10, true) => 1, (11..=255, _) => 2, (0..9, false) => 3 }";
        rejects(
            &format!("fn f(x: u8, b: bool) -> i32 {{ return {nested}; }}"),
            nested,
            "non-exhaustive `match`: `(9, false)` is not covered",
        );
        let exhausts = "match (x) { 0..=18446744073709551615 => 1 }";
        assert!(diagnostics(&format!("fn f(x: u64) -> i32 {{ return {exhausts}; }}")).is_empty());
    }

    #[test]
    fn integer_ranges_normalize_the_64_bit_boundaries() {
        for (spelling, signed, first, limit) in [
            ("0x0u64..=18446744073709551615u64", false, 0, 1i128 << 64),
            (
                "-9223372036854775808i64..=9223372036854775807i64",
                true,
                -(1i128 << 63),
                1i128 << 63,
            ),
            ("-10..-2", true, -10, -2),
            ("7..=7", false, 7, 8),
        ] {
            let program = parse(&format!("fn f() {{ match (0) {{ {spelling} => {{}} }} }}"));
            let Statement::Match { arms, .. } = &program.functions[0].body.statements[0] else {
                panic!("expected a match statement");
            };
            let Pattern::IntegerRange {
                first: lower,
                last,
                endpoint,
            } = &arms[0].pattern
            else {
                panic!("expected an integer range pattern");
            };
            let ty = ResolvedType::Int {
                width: IntWidth::W64,
                signed,
            };
            assert_eq!(
                resolve_integer_range(lower, last, endpoint, &ty).unwrap(),
                IntegerInterval { first, limit },
                "{spelling}"
            );
        }
    }

    #[test]
    fn integer_range_errors_use_the_position_type_and_reject_empty_ranges() {
        for (spelling, rejected, message) in [
            ("0..256", "256", "`256` does not fit in `u8`"),
            ("0..=1i8", "1i8", "expected `u8`, found `i8`"),
            ("1..1", "1..1", "empty integer range pattern"),
            ("2..=1", "2..=1", "empty integer range pattern"),
        ] {
            rejects(
                &format!(
                    "fn f(x: u8) -> i32 {{ return match (x) {{ {spelling} => 1, _ => 2 }}; }}"
                ),
                rejected,
                message,
            );
        }
        rejects(
            "fn f(x: bool) -> i32 { return match (x) { 0..1 => 1, _ => 2 }; }",
            "0..1",
            "an integer range pattern cannot match `bool`",
        );
    }

    #[test]
    fn integer_pattern_errors_use_literal_diagnostics() {
        for (spelling, rejected, message) in [
            ("-0", "0", "unary `-` does not accept `u8`"),
            ("256", "256", "`256` does not fit in `u8`"),
            ("1i8", "1i8", "expected `u8`, found `i8`"),
            ("1usize", "1usize", "`usize` is not a Cytlus type name"),
        ] {
            rejects(
                &format!(
                    "fn f(x: u8) -> i32 {{ return match (x) {{ {spelling} => 1, _ => 2 }}; }}"
                ),
                rejected,
                message,
            );
        }
    }

    #[test]
    fn incompatible_pattern_shapes_report_the_failing_position() {
        for (subject, pattern, rejected, message) in [
            (
                "1",
                "Missing::V(x)",
                "Missing::V(x)",
                "a variant pattern cannot match `i32`",
            ),
            (
                "1",
                "(x, Other::V(_))",
                "(x, Other::V(_))",
                "a tuple pattern cannot match `i32`",
            ),
            (
                "(1, 2)",
                "(x, Other::V(_), _)",
                "(x, Other::V(_), _)",
                "expected a tuple pattern with 2 elements, found 3",
            ),
            (
                "E::V(0)",
                "E::V(x, Missing::V(_))",
                "V",
                "pattern for `E::V` expects 1 binding(s), found 2",
            ),
            (
                "true",
                "0",
                "0",
                "an integer literal pattern cannot match `bool`",
            ),
            (
                "1",
                "true",
                "true",
                "a `bool` literal pattern cannot match `i32`",
            ),
            ("E::V(0)", "F::V(x)", "F", "expected enum `E`, found `F`"),
            (
                "(1, true)",
                "(_, Missing::V(x))",
                "Missing::V(x)",
                "a variant pattern cannot match `bool`",
            ),
        ] {
            let source = format!(
                "enum E {{ V(i32) }} enum F {{ V(i32) }} fn f() -> i32 {{ return match ({subject}) {{ {pattern} => 3, _ => 4 }}; }}"
            );
            let diagnostics = diagnostics(&source);
            assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:?}");
            let start = source.rfind(pattern).unwrap() + pattern.find(rejected).unwrap();
            assert_eq!(
                diagnostics,
                [crate::diagnostic::Diagnostic::new(
                    message,
                    Span::new(start, start + rejected.len())
                )],
                "{source}"
            );
        }
    }

    #[test]
    fn nested_variants_check_the_concrete_payload_type() {
        rejects(
            "enum I<T> { Item(T) } enum E<T> { V(I<T>) } fn f(x: E<u8>) -> u8 { return match (x) { E::V(I::Item(256)) => 1u8, _ => 0u8 }; }",
            "256",
            "`256` does not fit in `u8`",
        );
    }

    #[test]
    fn failed_positions_register_binders_without_inventing_a_payload_type() {
        rejects(
            "enum E { V(bool) } fn f() -> i32 { return match (1) { E::V(x) => x, _ => 0 }; }",
            "E::V(x)",
            "a variant pattern cannot match `i32`",
        );
        rejects(
            "enum E { V(bool, bool), Empty } fn f(e: E) -> i32 { return match (e) { E::V(x) => x, _ => 0 }; }",
            "V",
            "pattern for `E::V` expects 2 binding(s), found 1",
        );
    }

    #[test]
    fn duplicates_are_reported_on_the_second_binding_in_a_path() {
        for pattern in ["(x, x)", "(x | x, x)"] {
            rejects(
                &format!("fn f(pair: (i32, i32)) {{ match (pair) {{ {pattern} => {{}} }} }}"),
                "x",
                "duplicate variable declaration `x`",
            );
        }
    }

    #[test]
    fn alternatives_report_the_first_different_name_set() {
        rejects(
            "fn f(pair: (i32, i32)) { match (pair) { (x, y) | (_, 0) | (0, _) => {} } }",
            "(_, 0)",
            "`x` must be bound in every alternative",
        );
        rejects(
            "fn f() -> i32 { return match ((0, 0)) { _ | (extra, _) => extra }; }",
            "(extra, _)",
            "`extra` must be bound in every alternative",
        );
    }

    #[test]
    fn alternatives_report_the_first_different_determined_type() {
        let source = "fn f(pair: (i32, bool)) { match (pair) { (x, _) | (_, x) | (_, x) => {} } }";
        let start = source.find("(_, x)").unwrap() + "(_, ".len();
        assert_eq!(
            diagnostics(source),
            [crate::diagnostic::Diagnostic::new(
                "`x` has type `bool` here but `i32` in the first alternative",
                Span::new(start, start + 1),
            )],
        );
    }

    #[test]
    fn an_undetermined_binding_still_counts_as_a_name() {
        rejects(
            "enum F { A(bool) } enum E { B(i32) } fn f(e: E) -> i32 { return match (e) { F::A(x) | E::B(x) => x }; }",
            "F",
            "expected enum `E`, found `F`",
        );
    }

    #[test]
    fn nested_alternatives_pass_the_first_determined_type_to_the_parent() {
        let source = "enum F { P(bool) } enum I { Q(i32) } enum E { A(I), B(bool) } fn f(e: E) { match (e) { E::A(F::P(x) | I::Q(x)) | E::B(x) => {} } }";
        let wrong_enum = source.find("F::P").unwrap();
        let wrong_type = source.rfind('x').unwrap();
        assert_eq!(
            diagnostics(source),
            [
                crate::diagnostic::Diagnostic::new(
                    "expected enum `I`, found `F`",
                    Span::new(wrong_enum, wrong_enum + 1),
                ),
                crate::diagnostic::Diagnostic::new(
                    "`x` has type `bool` here but `i32` in the first alternative",
                    Span::new(wrong_type, wrong_type + 1),
                ),
            ],
        );
    }

    #[test]
    fn a_nested_type_mismatch_points_to_the_determined_occurrence() {
        let source = "enum F { P(bool) } enum I { Q(i32) } enum E { A(bool), B(I) } fn f(e: E) { match (e) { E::A(x) | E::B(F::P(x) | I::Q(x)) => {} } }";
        let wrong_enum = source.find("F::P").unwrap();
        let wrong_type = source.rfind('x').unwrap();
        assert_eq!(
            diagnostics(source),
            [
                crate::diagnostic::Diagnostic::new(
                    "expected enum `I`, found `F`",
                    Span::new(wrong_enum, wrong_enum + 1),
                ),
                crate::diagnostic::Diagnostic::new(
                    "`x` has type `i32` here but `bool` in the first alternative",
                    Span::new(wrong_type, wrong_type + 1),
                ),
            ],
        );
    }

    fn check_pattern_in_context<T>(
        program: &crate::ast::Program,
        check: impl FnOnce(&mut TypingContext<'_>) -> T,
    ) -> (T, super::super::DeclarationTypes, Vec<Diagnostic>) {
        use crate::semantic::{
            self, DeclarationTypes, DeferShadowFrames, ScopeStack, evaluation, references,
            tagged_unions, typing,
        };

        let mut diagnostics = Vec::new();
        let mut declarations = DeclarationTypes::default();
        let raw = semantic::collect_globals(program, &mut diagnostics);
        let (globals, move_kinds) =
            semantic::resolve_globals(program, &raw, &mut declarations, &mut diagnostics);
        let mut scopes = ScopeStack::new();
        scopes.enter_scope();
        let mut cx = TypingContext {
            owner: typing::TypingOwner::Body(crate::types::BodyId::Function(
                crate::types::BodyOwner::Concrete(crate::types::FunctionId(0)),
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
            struct_names: &Default::default(),
            import_names: &Default::default(),
            current_module: semantic::ModuleId(0),
            declarations: &mut declarations,
            literals: &mut typing::LiteralTable::default(),
            casts: &mut typing::CastTable::default(),
            arithmetic: &mut typing::ArithmeticTable::default(),
            array_assignments: &mut typing::ArrayAssignmentTable::default(),
            array_literal_values: &mut typing::ArrayLiteralValueTable::default(),
            call_results: &mut typing::CallResultTable::default(),
            call_functions: &mut typing::CallFunctionTable::default(),
            struct_literals: &mut typing::StructLiteralTable::default(),
            constructors: &mut tagged_unions::ConstructorTable::default(),
            matches: &mut tagged_unions::MatchTable::default(),
            strings: &mut typing::StringTable::default(),
            bounds_sites: &mut Vec::new(),
            evaluation: &mut evaluation::EvaluationCandidates::default(),
            diagnostics: &mut diagnostics,
        };
        let checked = check(&mut cx);
        (checked, declarations, diagnostics)
    }

    #[test]
    fn alternatives_share_the_leftmost_declaration() {
        let source = "fn f() { match ((0, 1)) { (0, x) | (x, 1) => {} } }";
        let program = parse(source);
        let Statement::Match { arms, .. } = &program.functions[0].body.statements[0] else {
            panic!("expected a match statement");
        };
        let int = super::super::primitive_type("i32").unwrap();
        let (arm, declarations, diagnostics) = check_pattern_in_context(&program, |cx| {
            check_arm_pattern(
                &arms[0].pattern,
                &ResolvedType::Tuple(vec![int.clone(), int.clone()]),
                MatchMode::Owned,
                cx,
            )
            .unwrap()
        });
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        let left = source.find('x').unwrap();
        let right = source.rfind('x').unwrap();
        let declaration = Span::new(left, left + 1);
        assert_eq!(
            arm.bindings,
            [ResolvedBinding {
                declaration,
                ty: int
            }]
        );
        let ResolvedPattern::Or(alternatives) = arm.pattern else {
            panic!("expected an or-pattern");
        };
        for (alternative, index) in alternatives.iter().zip([1, 0]) {
            let ResolvedPattern::Tuple(elements) = &alternative.pattern else {
                panic!("expected a tuple pattern");
            };
            assert_eq!(elements[index], ResolvedPattern::Binding { declaration });
        }
        assert!(declarations.type_at(Span::new(right, right + 1)).is_none());
    }

    #[test]
    fn iterator_binding_accepts_an_irrefutable_tuple_with_a_resolved_payload_type() {
        let source = "fn f() { for (value, _) in source {} }";
        let mut parser = Parser::new(Lexer::new(source.to_owned()));
        let (program, _) = parser.parse_with_iterator_replay(0, None);
        assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
        let Statement::ForEach {
            header,
            binding: crate::ast::ForEachBinding::Pattern(pattern),
            ..
        } = &program.functions[0].body.statements[0]
        else {
            panic!("expected a provisional tuple pattern");
        };
        let int = super::super::primitive_type("i32").unwrap();
        let payload = ResolvedType::Tuple(vec![int.clone(), ResolvedType::Bool]);
        let (arm, _, diagnostics) = check_pattern_in_context(&program, |cx| {
            check_iterator_binding(*header, pattern, &payload, cx).unwrap()
        });
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let start = source.find("value").unwrap();
        let declaration = Span::new(start, start + "value".len());
        assert_eq!(
            arm.bindings,
            [ResolvedBinding {
                declaration,
                ty: int
            }]
        );
        assert_eq!(
            arm.pattern,
            ResolvedPattern::Tuple(vec![
                ResolvedPattern::Binding { declaration },
                ResolvedPattern::Wildcard,
            ])
        );
    }

    #[test]
    fn observation_can_inspect_move_positions_and_bind_copy_values() {
        for source in [
            "#[move] struct Owner { n: i32 } enum I { V(Owner, i32) } enum E { V(I) } fn f(e: E) -> i32 { return match (&e) { E::V(I::V(_, 1)) => 1, E::V(I::V(_, n)) => n }; }",
            "enum E { V(i32) } fn f(e: E) -> E { return match (&e) { whole => whole }; }",
        ] {
            let diagnostics = diagnostics(source);
            assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
        }
    }

    #[test]
    fn observation_rejects_move_bindings() {
        for source in [
            "#[move] struct Owner { n: i32 } enum E { V(Owner) } fn f(e: E) { match (&e) { E::V(captured) => {} } }",
            "#[move] struct Owner { n: i32 } enum E { V(Owner) } fn f(e: E) { match (&e) { captured => {} } }",
        ] {
            rejects(
                source,
                "captured",
                "cannot bind a move payload in an observed `match`; use `_` to ignore it",
            );
        }
    }

    #[test]
    fn observation_rejects_bindings_without_a_copy_guarantee_in_generic_declarations() {
        for source in [
            "enum E<T> { V(T) } fn f<T>(e: E<T>) { match (&e) { E::V(captured) => {} } }",
            "enum I<T> { V(T) } enum E<T> { V(I<T>) } fn f<T>(e: E<T>) { match (&e) { E::V(captured) => {} } }",
            "enum E<T> { V(T) } fn f<T>(e: E<T>) { match (&e) { captured => {} } }",
        ] {
            assert_rejection(
                source,
                "captured",
                "cannot bind a move payload in an observed `match`; use `_` to ignore it",
                crate::semantic::check_generic_function_declarations(&parse(source), None),
            );
        }
    }

    #[test]
    fn string_coverage_uses_decoded_values_and_reports_an_unlisted_witness() {
        let missing = r#"match (value) { "" => 1, "0" => 2 }"#;
        rejects(
            &format!("fn f(value: str) -> i32 {{ return {missing}; }}"),
            missing,
            r#"non-exhaustive `match`: `"1"` is not covered"#,
        );
        let raw_tab = "\"\t\"";
        let duplicate = format!(
            r#"fn f(value: str) -> i32 {{ return match (value) {{ "\t" | {raw_tab} => 1, _ => 2 }}; }}"#
        );
        rejects(&duplicate, raw_tab, "unreachable pattern");
        let nested = r#"match ((value, b)) { ("a", _) => 1, (_, true) => 2 }"#;
        rejects(
            &format!("fn f(value: str, b: bool) -> i32 {{ return {nested}; }}"),
            nested,
            r#"non-exhaustive `match`: `("", false)` is not covered"#,
        );
    }

    #[test]
    fn string_match_checks_position_types_and_accepts_owned_subjects() {
        let source = r#"fn f() -> str { return match ("text") { s => s }; }"#;
        assert!(diagnostics(source).is_empty());
        rejects(
            r#"fn f() { match (true) { "text" => {}, _ => {} } }"#,
            r#""text""#,
            "a string literal pattern cannot match `bool`",
        );
        let source = r#"fn f(value: str) { match (value) { "text" => {}, _ => {} } }"#;
        assert!(diagnostics(source).is_empty());
    }

    #[test]
    fn owned_float_subjects_support_bindings() {
        for ty in ["f32", "f64"] {
            let source = format!("fn f(x: {ty}) -> {ty} {{ return match (x) {{ y => y }}; }}");
            assert_eq!(diagnostics(&source), []);
        }
    }

    #[test]
    fn float_literal_patterns_are_rejected_once_each_without_derived_diagnostics() {
        for (source, rejected) in [
            ("fn f(x: f32) { match (x) { 0.0 => {} } }", "0.0"),
            (
                "fn f(x: f64) -> i32 { return match (x) { -1.5 => 1, _ => 2 }; }",
                "-1.5",
            ),
            (
                "fn f(x: f32) { match (x) { 1.0f64 => {}, _ => {} } }",
                "1.0f64",
            ),
            ("fn f(x: i32) { match (x) { 1.0 => {}, _ => {} } }", "1.0"),
            (
                "fn f(x: f64, b: bool) { match ((x, b)) { (0.5, _) => {}, (_, true) => {} } }",
                "0.5",
            ),
            (
                "fn f(t: (f64, i32)) -> i32 { let (0.5, y) = t; return y; }",
                "0.5",
            ),
            (
                "fn f(t: (f64, i32)) -> i32 { let (0.5, y) = t else { return 0; }; return y; }",
                "0.5",
            ),
            ("fn f((0.5, y): (f64, i32)) -> i32 { return y; }", "0.5"),
            (
                "fn f(x: f32) { match (x) { 3.5e38 => {}, _ => {} } }",
                "3.5e38",
            ),
        ] {
            rejects(source, rejected, FLOAT_PATTERN_REJECTED);
        }
        let source = "fn f(x: f64) { match (x) { 0.0 | -0.0 => {}, _ => {} } }";
        let diagnostics = diagnostics(source);
        let spans: Vec<_> = diagnostics
            .iter()
            .map(|d| (d.message.as_str(), d.span))
            .collect();
        assert_eq!(
            spans,
            [
                (FLOAT_PATTERN_REJECTED, Span::new(27, 30)),
                (FLOAT_PATTERN_REJECTED, Span::new(33, 37)),
            ],
        );
    }

    #[test]
    fn float_literals_are_rejected_inside_patterns_skipped_by_recovery() {
        for (source, other) in [
            (
                "struct S { x: f64 } fn f(S { x: 0.5 }: &S) {}",
                "patterns are not supported in reference parameters",
            ),
            (
                "struct S { x: f64 } fn f(s: S) { match (s) { S { x: _, x: 0.5 } => {}, _ => {} } }",
                "duplicate field declaration `x`",
            ),
        ] {
            let mut messages: Vec<_> = diagnostics(source)
                .into_iter()
                .map(|d| (d.message, &source[d.span.start..d.span.end]))
                .collect();
            messages.sort();
            assert!(
                messages.contains(&(FLOAT_PATTERN_REJECTED.to_string(), "0.5")),
                "{source}: {messages:?}"
            );
            assert_eq!(messages.len(), 2, "{source}: {messages:?}");
            assert!(
                messages.iter().any(|(m, _)| m == other),
                "{source}: {messages:?}"
            );
        }
    }

    #[test]
    fn a_float_pattern_on_an_unknown_subject_keeps_independent_errors() {
        let source = "fn f() { match (missing) { (0.5, _) => {} } undefined_call(); }\nfn g() -> i32 { return other; }";
        let found: Vec<_> = diagnostics(source)
            .into_iter()
            .map(|d| (d.message, &source[d.span.start..d.span.end]))
            .collect();
        assert_eq!(
            found,
            [
                ("undefined variable `missing`".to_string(), "missing"),
                (FLOAT_PATTERN_REJECTED.to_string(), "0.5"),
                (
                    "undefined function `undefined_call`".to_string(),
                    "undefined_call"
                ),
                ("undefined variable `other`".to_string(), "other"),
            ],
        );
    }

    #[test]
    fn float_subjects_without_literal_patterns_stay_exhaustive() {
        rejects(
            "fn f(x: f32, b: bool) { match (x) { v if b => {} } }",
            "match (x) { v if b => {} }",
            "non-exhaustive `match`: `_` is not covered",
        );
        let source = "fn f(x: f64, b: bool) -> i32 { return match (x) { v if b => 1, _ => 2 }; }";
        assert_eq!(diagnostics(source), []);
    }

    #[test]
    fn typed_array_values_are_owned_match_subjects() {
        assert_eq!(
            diagnostics("fn f(v: [i32; 2]) -> i32 { return match (v) { x => x[0] }; }"),
            [],
        );
        rejects(
            "fn f(v: [i32; 2]) { match (&v) { _ => {} } }",
            "&v",
            "an observed `match` subject must be an enum, found `[i32; 2]`",
        );
    }

    #[test]
    fn array_coverage_uses_position_and_bounds_the_witness() {
        rejects(
            "fn f(v: [bool; 2]) { match (v) { [true, _] => {} } }",
            "match (v) { [true, _] => {} }",
            "non-exhaustive `match`: `[false, _]` is not covered",
        );
        rejects(
            "struct S { v: [bool; 2] } fn f(v: S) { match (v) { S { v: [true, _] } => {} } }",
            "match (v) { S { v: [true, _] } => {} }",
            "non-exhaustive `match`: `S { v: [false, _] }` is not covered",
        );
        rejects(
            "fn f(v: [bool; 2]) { match (v) { [true, _] | [true, true] => {}, _ => {} } }",
            "[true, true]",
            "unreachable pattern",
        );
        let rest = ", _".repeat(63);
        let source = format!(
            "fn f(v: [bool; 64]) {{ match (v) {{ [true{rest}] => {{}}, [false{rest}] => {{}} }} }}"
        );
        assert_eq!(diagnostics(&source), []);
        assert_eq!(
            diagnostics(
                "fn f(v: [u8; 9223372036854775807]) -> i32 { return match (v) { _ => 42 }; }"
            ),
            [],
        );
    }

    #[test]
    fn array_pattern_length_precedes_child_type_checking() {
        for (pattern, message) in [
            ("[1]", "expected an array pattern with 2 elements, found 1"),
            (
                "[1, _, _]",
                "expected an array pattern with 2 elements, found 3",
            ),
        ] {
            rejects(
                &format!("fn f(v: [bool; 2]) {{ match (v) {{ {pattern} => {{}}, _ => {{}} }} }}"),
                pattern,
                message,
            );
        }
        rejects(
            "fn f(v: [bool; 2]) { match (v) { [true, 1] => {}, _ => {} } }",
            "1",
            "an integer literal pattern cannot match `bool`",
        );
        rejects(
            "fn f(v: [bool; 2]) { match (v) { [x, x] => {}, _ => {} } }",
            "x",
            "duplicate variable declaration `x`",
        );
    }

    #[test]
    fn owned_struct_subjects_support_binding_the_whole_value() {
        let source = "struct S { n: i32 } fn f(x: S) -> i32 { return match (x) { y => y.n }; }";
        assert_eq!(diagnostics(source), []);
        rejects(
            "struct S { n: i32 } fn f(x: S) { match (&x) { _ => {} } }",
            "&x",
            "an observed `match` subject must be an enum, found `S`",
        );
    }

    #[test]
    fn struct_coverage_tracks_field_identity_and_names_uncovered_fields() {
        rejects(
            "struct S { n: i32, b: bool } fn f(v: S) { match (v) { S { b: true, n: _ } => {} } }",
            "match (v) { S { b: true, n: _ } => {} }",
            "non-exhaustive `match`: `S { n: _, b: false }` is not covered",
        );
        rejects(
            "struct Empty {} fn f(x: Empty, b: bool) { match (x) { Empty {} if b => {} } }",
            "match (x) { Empty {} if b => {} }",
            "non-exhaustive `match`: `Empty {}` is not covered",
        );
        rejects(
            "struct S { n: i32, b: bool } fn f(v: S) { match (v) { S { b: true, n: _ } | S { n: _, b: true } => {}, _ => {} } }",
            "S { n: _, b: true }",
            "unreachable pattern",
        );
    }

    #[test]
    fn tuple_rest_maps_the_end_to_the_remaining_suffix() {
        assert_eq!(
            diagnostics(
                "fn f(v: (bool, i32, str)) -> str { return match (v) { (.., text) => text }; }"
            ),
            [],
        );
        assert_eq!(
            diagnostics("fn f(v: (bool, i32)) { match (v) { (_, .., _) => {} } }"),
            [],
        );
        rejects(
            "fn f(v: (bool, i32)) { match (v) { (_, _, .., _) => {} } }",
            "(_, _, .., _)",
            "a tuple pattern with `..` can name at most 2 elements, found 3",
        );
        rejects(
            "fn f(v: (bool, i32, str)) { match (v) { (.., 7) => {}, _ => {} } }",
            "7",
            "an integer literal pattern cannot match `str`",
        );
        rejects(
            "fn f(v: bool) { match (v) { (..) => {} } }",
            "(..)",
            "a tuple pattern cannot match `bool`",
        );
    }

    #[test]
    fn struct_rest_keeps_field_checks_and_wildcard_coverage() {
        assert_eq!(
            diagnostics("struct Empty {} fn f(v: Empty) { match (v) { Empty { .., } => {} } }"),
            [],
        );
        rejects(
            "struct S { n: i32, b: bool } fn f(v: S) { match (v) { S { n: 0, .. } | S { b: _, n: 0 } => {}, _ => {} } }",
            "S { b: _, n: 0 }",
            "unreachable pattern",
        );
        rejects(
            "struct S { n: i32, b: bool } fn f(v: S) { match (v) { S { b: true, .. } => {} } }",
            "match (v) { S { b: true, .. } => {} }",
            "non-exhaustive `match`: `S { n: _, b: false }` is not covered",
        );
        rejects(
            "struct S { n: i32, b: bool } fn f(v: S) { match (v) { S { extra: _, .. } => {} } }",
            "extra",
            "`S` has no field `extra`",
        );
    }

    #[test]
    fn struct_patterns_type_check_at_named_fields() {
        for (fields, rejected, message) in [
            (
                "n: x, b: true, n: x",
                "n",
                "duplicate field declaration `n`",
            ),
            ("n: 0, b: true, x: _", "x", "`S` has no field `x`"),
            ("b: true", "S", "`S` pattern is missing field(s) `n`"),
            (
                "b: 0, n: 1",
                "0",
                "an integer literal pattern cannot match `bool`",
            ),
        ] {
            rejects(
                &format!(
                    "struct S {{ n: i32, b: bool }} fn f(v: S) {{ match (v) {{ S {{ {fields} }} => {{}}, _ => {{}} }} }}"
                ),
                rejected,
                message,
            );
        }
        rejects(
            "struct A {} struct B {} fn f(v: A) { match (v) { B {} => {}, _ => {} } }",
            "B",
            "expected struct `A`, found `B`",
        );
        rejects(
            "struct Box<T> { data: T } fn f(v: Box<bool>) { match (v) { Box { data: 1 } => {}, _ => {} } }",
            "1",
            "an integer literal pattern cannot match `bool`",
        );
    }

    #[test]
    fn subject_diagnostics_distinguish_owned_and_observed_matches() {
        rejects(
            "fn unit() {} fn f() { match (unit()) { _ => {} } }",
            "unit()",
            "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `char`, `bool`, `str`, `f32`, or `f64`, found `Unit`",
        );

        for ty in ["(i32, bool)", "i32", "bool", "str", "f32", "f64"] {
            rejects(
                &format!("fn f(x: {ty}) {{ match (&x) {{ _ => {{}} }} }}"),
                "&x",
                &format!("an observed `match` subject must be an enum, found `{ty}`"),
            );
        }
        for ty in ["i32", "bool", "str", "f32", "f64"] {
            rejects(
                &format!("fn f(x: &{ty}) {{ match (x) {{ _ => {{}} }} }}"),
                "x",
                &format!("an observed `match` subject must be an enum, found `{ty}`"),
            );
        }
    }

    #[test]
    fn an_invalid_subject_does_not_publish_a_match_expression_type() {
        rejects(
            "fn unit() {} fn f() { let y = match (unit()) { x => true } + 1; }",
            "unit()",
            "`match` scrutinee must be an enum, a struct, a tuple, an array, an integer, `char`, `bool`, `str`, `f32`, or `f64`, found `Unit`",
        );
    }

    #[test]
    fn valid_pattern_let_is_recorded_in_match_table() {
        let source =
            "struct Point { x: i32, y: i32 } fn f(p: Point) { let Point { x: x, .. } = p; }";
        let program = parse(source);
        let mut diagnostics = Vec::new();
        let raw = crate::semantic::collect_globals(&program, &mut diagnostics);
        let mut declarations = crate::semantic::DeclarationTypes::default();
        let (globals, kinds) =
            crate::semantic::resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        let bodies = crate::semantic::analyze_bodies(
            &program,
            &globals,
            &kinds,
            &mut declarations,
            &mut crate::semantic::references::ReferenceTable::default(),
            &mut diagnostics,
        );
        assert_eq!(bodies.matches.let_patterns.len(), 1);
        let (site, arm) = &bodies.matches.let_patterns[0];
        assert_eq!(bodies.matches.let_pattern_at(*site).unwrap(), arm);
        assert_eq!(bodies.matches.let_pattern_at(arm.span).unwrap(), arm);
        assert_eq!(arm.bindings.len(), 1);
    }

    #[test]
    fn valid_param_pattern_is_recorded_in_match_table() {
        let source = "fn f((a, b): (i32, i32)) {}";
        let program = parse(source);
        let mut diagnostics = Vec::new();
        let raw = crate::semantic::collect_globals(&program, &mut diagnostics);
        let mut declarations = crate::semantic::DeclarationTypes::default();
        let (globals, kinds) =
            crate::semantic::resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        let bodies = crate::semantic::analyze_bodies(
            &program,
            &globals,
            &kinds,
            &mut declarations,
            &mut crate::semantic::references::ReferenceTable::default(),
            &mut diagnostics,
        );
        assert_eq!(bodies.matches.let_patterns.len(), 1);
        let (site, arm) = &bodies.matches.let_patterns[0];
        assert_eq!(bodies.matches.let_pattern_at(*site).unwrap(), arm);
        assert_eq!(arm.bindings.len(), 2);
    }

    #[test]
    fn refutable_pattern_let_is_not_recorded_in_match_table() {
        let source = "enum Option { Some(i32), None } fn f(o: Option) { let Option::Some(x) = o; }";
        let program = parse(source);
        let mut diagnostics = Vec::new();
        let raw = crate::semantic::collect_globals(&program, &mut diagnostics);
        let mut declarations = crate::semantic::DeclarationTypes::default();
        let (globals, kinds) =
            crate::semantic::resolve_globals(&program, &raw, &mut declarations, &mut diagnostics);
        let bodies = crate::semantic::analyze_bodies(
            &program,
            &globals,
            &kinds,
            &mut declarations,
            &mut crate::semantic::references::ReferenceTable::default(),
            &mut diagnostics,
        );
        assert_eq!(bodies.matches.let_patterns.len(), 0);
        assert_eq!(bodies.matches.coverage_diagnostics.len(), 1);
        assert!(
            bodies.matches.coverage_diagnostics[0]
                .message
                .contains("refutable pattern in `let` binding")
        );
    }
}
