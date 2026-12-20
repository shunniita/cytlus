use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::diagnostic::Span;
use crate::types::{
    EnumId, EnumSchema, IntegerInterval, MatchSite, NamedTypeId, ResolvedMatchArm, ResolvedPattern,
    ResolvedType, StructId, StructSchema, VariantId,
};

use self::diagnostics::{WitnessScope, coverage_diagnostics, render_witness};
use super::super::NamedTypeResolver;
use super::super::typing::TypingContext;

mod diagnostics;

pub(in crate::semantic) fn check_coverage(
    match_span: Span,
    subject_type: &ResolvedType,
    arms: &[ResolvedMatchArm],
    cx: &mut TypingContext<'_>,
) {
    let globals = cx.globals;
    let scope = WitnessScope {
        module: cx.current_module,
        imports: &globals.imports,
        structs: &globals.structs,
        struct_declaration: &|id| {
            let id = NamedTypeId::Struct(id);
            (globals.type_module(id), globals.is_type_public(id))
        },
        enum_declaration: &|id| {
            let id = NamedTypeId::Enum(id);
            (globals.type_module(id), globals.is_type_public(id))
        },
    };
    cx.matches.coverage_diagnostics.extend(coverage_diagnostics(
        subject_type,
        arms,
        &globals.enums,
        &scope,
        match_span,
    ));
}

pub(crate) fn check_irrefutable_coverage(
    match_span: Span,
    subject_type: &ResolvedType,
    arm: &ResolvedMatchArm,
    context_name: &str,
    cx: &mut TypingContext<'_>,
) -> bool {
    if subject_type.contains_unknown() {
        return false;
    }
    let globals = cx.globals;
    let scope = WitnessScope {
        module: cx.current_module,
        imports: &globals.imports,
        structs: &globals.structs,
        struct_declaration: &|id| {
            let id = NamedTypeId::Struct(id);
            (globals.type_module(id), globals.is_type_public(id))
        },
        enum_declaration: &|id| {
            let id = NamedTypeId::Enum(id);
            (globals.type_module(id), globals.is_type_public(id))
        },
    };
    let coverage = analyze_coverage(
        subject_type,
        std::slice::from_ref(arm),
        &globals.enums,
        scope.structs,
    );
    if let Some(missing) = coverage.missing {
        let witness = render_witness(&missing.witness, &globals.enums, &scope);
        let message = format!("refutable pattern in {context_name}: `{witness}` is not covered");
        cx.matches
            .coverage_diagnostics
            .push(crate::diagnostic::SemanticDiagnostic::new(
                message, match_span,
            ));
        false
    } else {
        true
    }
}

pub(crate) fn pattern_is_irrefutable(
    subject_type: &ResolvedType,
    arm: &ResolvedMatchArm,
    cx: &TypingContext<'_>,
) -> bool {
    if subject_type.contains_unknown() {
        return false;
    }
    let globals = cx.globals;
    let coverage = analyze_coverage(
        subject_type,
        std::slice::from_ref(arm),
        &globals.enums,
        &globals.structs,
    );
    coverage.missing.is_none()
}

#[derive(Debug, PartialEq, Eq)]
struct Coverage {
    missing: Option<Missing>,
    unreachable: Vec<Unreachable>,
}

#[derive(Debug, PartialEq, Eq)]
struct Missing {
    witness: WitnessPattern,
    legacy_variants: Vec<VariantId>,
}

#[derive(Debug, PartialEq, Eq)]
enum Unreachable {
    Arm(usize),
    Alternative(Span),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Constructor {
    Bool(bool),
    Variant(EnumId, VariantId),
    Tuple,
    Struct(StructId),
    Integer(i128),
    // Witness-only: matching and specialization of a char column use `Integer`.
    Char(u32),
    String(Arc<str>),
}

#[derive(Debug, PartialEq, Eq)]
enum WitnessPattern {
    Wild,
    Ctor(Constructor, Vec<WitnessPattern>),
    Array {
        length: u64,
        elements: Vec<(u64, WitnessPattern)>,
    },
}

// 特殊化を戻すたびに先頭列を末尾へ積むと、残りの列を詰め直さずに済む
type Witness = Vec<WitnessPattern>;
type ArrayFields = BTreeMap<u64, Pattern>;

#[derive(Clone)]
enum Pattern {
    Wild,
    Ctor(Constructor, Vec<Pattern>),
    Array(ArrayFields),
    IntegerRange(IntegerInterval),
    Or(Vec<(Span, Pattern)>),
}

impl From<&ResolvedPattern> for Pattern {
    fn from(pattern: &ResolvedPattern) -> Self {
        match pattern {
            ResolvedPattern::Wildcard | ResolvedPattern::Binding { .. } => Self::Wild,
            ResolvedPattern::Variant {
                enum_id,
                variant,
                payload,
            } => Self::Ctor(
                Constructor::Variant(*enum_id, *variant),
                payload.iter().map(Self::from).collect(),
            ),
            ResolvedPattern::Tuple(elements) => Self::Ctor(
                Constructor::Tuple,
                elements.iter().map(Self::from).collect(),
            ),
            ResolvedPattern::Array(elements) => Self::Array(
                elements
                    .iter()
                    .map(|(index, element)| (*index, Self::from(element)))
                    .collect(),
            ),
            ResolvedPattern::Struct { id, fields } => Self::Ctor(
                Constructor::Struct(*id),
                fields.iter().map(Self::from).collect(),
            ),
            ResolvedPattern::Integer { value, .. } => {
                Self::Ctor(Constructor::Integer(*value), Vec::new())
            }
            ResolvedPattern::IntegerRange { interval, .. } => Self::IntegerRange(*interval),
            ResolvedPattern::Bool(value) => Self::Ctor(Constructor::Bool(*value), Vec::new()),
            ResolvedPattern::String(value) => {
                Self::Ctor(Constructor::String(Arc::clone(value)), Vec::new())
            }
            ResolvedPattern::Or(alternatives) => Self::Or(
                alternatives
                    .iter()
                    .map(|alternative| (alternative.span, Self::from(&alternative.pattern)))
                    .collect(),
            ),
        }
    }
}

type Row<'p> = Vec<&'p Pattern>;

#[derive(Default)]
struct Column<'p> {
    by_constructor: BTreeMap<Constructor, Vec<Row<'p>>>,
    default: Vec<Row<'p>>,
    ranges: Vec<(IntegerInterval, Row<'p>)>,
    arrays: Vec<(&'p ArrayFields, Row<'p>)>,
}

impl<'p> Column<'p> {
    fn from_rows(rows: &[Row<'p>]) -> Self {
        let mut column = Self::default();
        for row in rows {
            column.add(row[0], &row[1..]);
        }
        column
    }

    fn add(&mut self, head: &'p Pattern, tail: &[&'p Pattern]) {
        match head {
            Pattern::Wild => self.default.push(tail.to_vec()),
            Pattern::IntegerRange(interval) => self.ranges.push((*interval, tail.to_vec())),
            Pattern::Array(fields) => self.arrays.push((fields, tail.to_vec())),
            Pattern::Ctor(constructor, fields) => {
                let mut row: Row<'_> = fields.iter().collect();
                row.extend_from_slice(tail);
                self.by_constructor
                    .entry(constructor.clone())
                    .or_default()
                    .push(row);
            }
            Pattern::Or(alternatives) => {
                for (_, pattern) in alternatives {
                    self.add(pattern, tail);
                }
            }
        }
    }

    fn specialize(&self, constructor: &Constructor, arity: usize) -> Vec<Row<'p>> {
        let mut rows = self
            .by_constructor
            .get(constructor)
            .cloned()
            .unwrap_or_default();
        if let Constructor::Integer(value) = constructor {
            rows.extend(
                self.ranges
                    .iter()
                    .filter(|(interval, _)| interval.contains(*value))
                    .map(|(_, row)| row.clone()),
            );
        }
        rows.extend(self.default.iter().map(|tail| {
            let mut row = vec![&Pattern::Wild; arity];
            row.extend_from_slice(tail);
            row
        }));
        rows
    }

    fn integer_representatives(&self, query: IntegerInterval) -> Vec<i128> {
        let mut endpoints = vec![query.first, query.limit];
        for (interval, _) in &self.ranges {
            if let Some(overlap) = query.intersection(*interval) {
                endpoints.extend([overlap.first, overlap.limit]);
            }
        }
        for constructor in self.by_constructor.keys() {
            if let Constructor::Integer(value) = *constructor
                && query.contains(value)
            {
                endpoints.extend([value, value + 1]);
            }
        }
        endpoints.sort_unstable();
        endpoints.dedup();
        endpoints.pop();
        endpoints
    }
}

fn analyze_coverage(
    subject_type: &ResolvedType,
    arms: &[ResolvedMatchArm],
    enums: &[EnumSchema],
    structs: &[StructSchema],
) -> Coverage {
    let checker = CoverageChecker {
        subject_type,
        enums,
        structs,
    };
    let mut rows = Vec::with_capacity(arms.len());
    let mut unreachable = Vec::new();
    for (index, arm) in arms.iter().enumerate() {
        let pattern = Pattern::from(&arm.pattern);
        let has_alternatives = checker.check_alternatives(
            &pattern,
            &std::convert::identity,
            &mut rows,
            &mut unreachable,
        );
        if !has_alternatives && !checker.is_useful(&rows, &pattern) {
            unreachable.push(Unreachable::Arm(index));
        }
        if arm.guard.is_none() {
            rows.push(pattern);
        }
    }
    Coverage {
        missing: checker.find_missing(&rows),
        unreachable,
    }
}

struct CoverageChecker<'a> {
    subject_type: &'a ResolvedType,
    enums: &'a [EnumSchema],
    structs: &'a [StructSchema],
}

#[derive(Clone)]
pub(in crate::semantic) struct PatternRegion {
    included: Pattern,
    excluded: Vec<usize>,
}

pub(in crate::semantic) struct PatternRegions<'a> {
    checker: CoverageChecker<'a>,
    patterns: Vec<Pattern>,
}

impl<'a> PatternRegions<'a> {
    pub(in crate::semantic) fn new(
        site: &'a MatchSite,
        enums: &'a [EnumSchema],
        structs: &'a [StructSchema],
    ) -> Self {
        Self {
            checker: CoverageChecker {
                subject_type: &site.subject_type,
                enums,
                structs,
            },
            patterns: site
                .arms
                .iter()
                .map(|arm| Pattern::from(&arm.pattern))
                .collect(),
        }
    }

    pub(in crate::semantic) fn whole(&self) -> PatternRegion {
        PatternRegion {
            included: Pattern::Wild,
            excluded: Vec::new(),
        }
    }

    pub(in crate::semantic) fn split(
        &self,
        region: &PatternRegion,
        arm: usize,
    ) -> (Option<PatternRegion>, Option<PatternRegion>) {
        let pattern = &self.patterns[arm];
        let mut excluded: Vec<_> = region
            .excluded
            .iter()
            .map(|&index| vec![&self.patterns[index]])
            .collect();
        let types = &[self.checker.subject_type];
        let matched = intersect_patterns(&region.included, pattern).filter(|intersection| {
            self.checker
                .useful(&excluded, &[intersection], types)
                .is_some()
        });
        let Some(included) = matched else {
            return (None, Some(region.clone()));
        };
        excluded.push(vec![pattern]);
        let missed = self
            .checker
            .useful(&excluded, &[&region.included], types)
            .is_some()
            .then(|| {
                let mut missed = region.clone();
                missed.excluded.push(arm);
                missed
            });
        (
            Some(PatternRegion {
                included,
                excluded: region.excluded.clone(),
            }),
            missed,
        )
    }
}

fn intersect_patterns(left: &Pattern, right: &Pattern) -> Option<Pattern> {
    match (left, right) {
        (Pattern::Wild, other) | (other, Pattern::Wild) => Some(other.clone()),
        (Pattern::Or(alternatives), other) | (other, Pattern::Or(alternatives)) => {
            let intersections: Vec<_> = alternatives
                .iter()
                .filter_map(|(span, candidate)| {
                    intersect_patterns(candidate, other).map(|intersection| (*span, intersection))
                })
                .collect();
            (!intersections.is_empty()).then_some(Pattern::Or(intersections))
        }
        (Pattern::Ctor(left, lhs), Pattern::Ctor(right, rhs)) => {
            if left != right {
                return None;
            }
            debug_assert_eq!(lhs.len(), rhs.len());
            let fields = lhs
                .iter()
                .zip(rhs)
                .map(|(l, r)| intersect_patterns(l, r))
                .collect::<Option<_>>()?;
            Some(Pattern::Ctor(left.clone(), fields))
        }
        (Pattern::Array(lhs), Pattern::Array(rhs)) => {
            let mut fields = lhs.clone();
            for (index, right) in rhs {
                let intersection = match fields.get(index) {
                    Some(left) => intersect_patterns(left, right)?,
                    None => right.clone(),
                };
                fields.insert(*index, intersection);
            }
            Some(Pattern::Array(fields))
        }
        (Pattern::IntegerRange(left), Pattern::IntegerRange(right)) => {
            left.intersection(*right).map(Pattern::IntegerRange)
        }
        (
            Pattern::IntegerRange(interval),
            point @ Pattern::Ctor(Constructor::Integer(value), _),
        )
        | (
            point @ Pattern::Ctor(Constructor::Integer(value), _),
            Pattern::IntegerRange(interval),
        ) => interval.contains(*value).then(|| point.clone()),
        _ => None,
    }
}

impl CoverageChecker<'_> {
    fn find_missing(&self, rows: &[Pattern]) -> Option<Missing> {
        let matrix: Vec<_> = rows.iter().map(|row| vec![row]).collect();
        let column = Column::from_rows(&matrix);
        let mut witness = self.useful_head(&column, &Pattern::Wild, &[], &[self.subject_type])?;
        let mut witness = witness.pop().expect("the subject has one witness pattern");
        if let (WitnessPattern::Wild, ResolvedType::Struct(id)) = (&witness, self.subject_type) {
            let fields = (0..self.structs[id.0].fields.len())
                .map(|_| WitnessPattern::Wild)
                .collect();
            witness = WitnessPattern::Ctor(Constructor::Struct(*id), fields);
        }
        Some(Missing {
            witness,
            legacy_variants: self.legacy_missing_variants(&column),
        })
    }

    fn legacy_missing_variants(&self, column: &Column<'_>) -> Vec<VariantId> {
        let ResolvedType::Enum(id) = *self.subject_type else {
            return Vec::new();
        };
        let variants = &self.enums[id.0].variants;
        if !column.default.is_empty() || column.by_constructor.len() == variants.len() {
            return Vec::new();
        }
        let types = &[self.subject_type];
        let mut missing = Vec::new();
        for variant in variants {
            let constructor = Constructor::Variant(id, variant.id);
            if !column.by_constructor.contains_key(&constructor) {
                missing.push(variant.id);
            } else if self
                .useful_constructor(column, &constructor, None, &[], types)
                .is_some()
            {
                return Vec::new();
            }
        }
        missing
    }

    fn check_alternatives(
        &self,
        pattern: &Pattern,
        wrap: &dyn Fn(Pattern) -> Pattern,
        rows: &mut Vec<Pattern>,
        unreachable: &mut Vec<Unreachable>,
    ) -> bool {
        match pattern {
            Pattern::Wild | Pattern::IntegerRange(_) => false,
            Pattern::Array(fields) => {
                let mut has_alternatives = false;
                for (&index, field) in fields {
                    let wrap_field = |selected| {
                        let mut fields = fields.clone();
                        fields.insert(index, selected);
                        wrap(Pattern::Array(fields))
                    };
                    has_alternatives |=
                        self.check_alternatives(field, &wrap_field, rows, unreachable);
                }
                has_alternatives
            }
            Pattern::Ctor(constructor, fields) => {
                let mut has_alternatives = false;
                for (index, field) in fields.iter().enumerate() {
                    let wrap_field = |selected| {
                        let mut fields = fields.clone();
                        fields[index] = selected;
                        wrap(Pattern::Ctor(constructor.clone(), fields))
                    };
                    has_alternatives |=
                        self.check_alternatives(field, &wrap_field, rows, unreachable);
                }
                has_alternatives
            }
            Pattern::Or(alternatives) => {
                let previous_rows = rows.len();
                for (span, alternative) in alternatives {
                    let selected = wrap(alternative.clone());
                    if !self.is_useful(rows, &selected) {
                        unreachable.push(Unreachable::Alternative(*span));
                    }
                    // 内側の判定で使える除外行は、この経路で先行する候補に限られる
                    self.check_alternatives(alternative, wrap, rows, unreachable);
                    rows.push(selected);
                }
                rows.truncate(previous_rows);
                true
            }
        }
    }

    fn is_useful(&self, rows: &[Pattern], pattern: &Pattern) -> bool {
        let matrix: Vec<_> = rows.iter().map(|row| vec![row]).collect();
        self.useful(&matrix, &[pattern], &[self.subject_type])
            .is_some()
    }

    fn useful(
        &self,
        rows: &[Row<'_>],
        query: &[&Pattern],
        types: &[&ResolvedType],
    ) -> Option<Witness> {
        let Some((head, tail)) = query.split_first() else {
            return rows.is_empty().then(Vec::new);
        };
        self.useful_head(&Column::from_rows(rows), head, tail, types)
    }

    fn useful_head(
        &self,
        column: &Column<'_>,
        head: &Pattern,
        tail: &[&Pattern],
        types: &[&ResolvedType],
    ) -> Option<Witness> {
        match head {
            Pattern::Or(alternatives) => alternatives
                .iter()
                .find_map(|(_, pattern)| self.useful_head(column, pattern, tail, types)),
            Pattern::Ctor(constructor, fields) => {
                self.useful_constructor(column, constructor, Some(fields), tail, types)
            }
            Pattern::Array(fields) => self.useful_array(column, Some(fields), tail, types),
            Pattern::Wild if !column.arrays.is_empty() => {
                self.useful_array(column, None, tail, types)
            }
            Pattern::IntegerRange(interval) => scalar_domain(types[0])
                .into_iter()
                .filter_map(|piece| piece.intersection(*interval))
                .find_map(|piece| self.useful_integer_interval(column, piece, tail, types)),
            Pattern::Wild if !column.ranges.is_empty() => scalar_domain(types[0])
                .into_iter()
                .find_map(|piece| self.useful_integer_interval(column, piece, tail, types)),
            Pattern::Wild
                if self.constructor_count(types[0])
                    == Some(column.by_constructor.len() as u128) =>
            {
                column.by_constructor.keys().find_map(|constructor| {
                    self.useful_constructor(column, constructor, None, tail, types)
                })
            }
            Pattern::Wild => {
                let mut witness = self.useful(&column.default, tail, &types[1..])?;
                let pattern = if column.by_constructor.is_empty() {
                    WitnessPattern::Wild
                } else {
                    let constructor = self.missing_constructor(column, types[0]);
                    let arity = self.field_types(&constructor, types[0]).len();
                    WitnessPattern::Ctor(
                        constructor,
                        (0..arity).map(|_| WitnessPattern::Wild).collect(),
                    )
                };
                witness.push(pattern);
                Some(witness)
            }
        }
    }

    fn useful_integer_interval(
        &self,
        column: &Column<'_>,
        interval: IntegerInterval,
        tail: &[&Pattern],
        types: &[&ResolvedType],
    ) -> Option<Witness> {
        column
            .integer_representatives(interval)
            .into_iter()
            .find_map(|value| {
                self.useful_constructor(column, &Constructor::Integer(value), None, tail, types)
            })
    }

    fn useful_array(
        &self,
        column: &Column<'_>,
        fields: Option<&ArrayFields>,
        tail: &[&Pattern],
        types: &[&ResolvedType],
    ) -> Option<Witness> {
        let ResolvedType::Array { element, length } = types[0] else {
            unreachable!("an array pattern must be in an array column");
        };
        let positions: BTreeSet<_> = column
            .arrays
            .iter()
            .flat_map(|(fields, _)| fields.keys().copied())
            .chain(fields.into_iter().flat_map(|fields| fields.keys().copied()))
            .collect();
        let arity = positions.len();
        let query = project_array(&positions, fields, tail);
        let rows: Vec<_> = column
            .arrays
            .iter()
            .map(|(fields, tail)| project_array(&positions, Some(fields), tail))
            .chain(
                column
                    .default
                    .iter()
                    .map(|tail| project_array(&positions, None, tail)),
            )
            .collect();
        let mut field_types = vec![element.as_ref(); arity];
        field_types.extend_from_slice(&types[1..]);
        let mut witness = self.useful(&rows, &query, &field_types)?;
        let fields = witness.split_off(witness.len() - arity);
        witness.push(WitnessPattern::Array {
            length: *length,
            elements: positions
                .into_iter()
                .zip(fields.into_iter().rev())
                .collect(),
        });
        Some(witness)
    }

    fn useful_constructor(
        &self,
        column: &Column<'_>,
        constructor: &Constructor,
        fields: Option<&[Pattern]>,
        tail: &[&Pattern],
        types: &[&ResolvedType],
    ) -> Option<Witness> {
        let mut field_types = self.field_types(constructor, types[0]);
        let arity = field_types.len();
        let mut query = match fields {
            Some(fields) => fields.iter().collect::<Row<'_>>(),
            None => vec![&Pattern::Wild; arity],
        };
        query.extend_from_slice(tail);
        field_types.extend_from_slice(&types[1..]);
        let mut witness =
            self.useful(&column.specialize(constructor, arity), &query, &field_types)?;
        let mut fields = witness.split_off(witness.len() - arity);
        fields.reverse();
        let constructor = match (constructor, types[0]) {
            (Constructor::Integer(value), ResolvedType::Char) => {
                Constructor::Char(u32::try_from(*value).expect("a char value is a scalar value"))
            }
            _ => constructor.clone(),
        };
        witness.push(WitnessPattern::Ctor(constructor, fields));
        Some(witness)
    }

    fn missing_constructor(&self, column: &Column<'_>, ty: &ResolvedType) -> Constructor {
        let absent = |constructor: &Constructor| !column.by_constructor.contains_key(constructor);
        match *ty {
            ResolvedType::Bool => [false, true]
                .into_iter()
                .map(Constructor::Bool)
                .find(absent),
            ResolvedType::Enum(id) => self.enums[id.0]
                .variants
                .iter()
                .map(|variant| Constructor::Variant(id, variant.id))
                .find(absent),
            ResolvedType::Int { .. } => Some(Constructor::Integer(missing_integer(column, ty))),
            ResolvedType::Char => Some(Constructor::Char(
                u32::try_from(missing_integer(column, ty)).expect("a char value is a scalar value"),
            )),
            ResolvedType::Str => std::iter::once(String::new())
                .chain((0..=column.by_constructor.len()).map(|n| n.to_string()))
                .map(|value| Constructor::String(Arc::from(value)))
                .find(absent),
            _ => unreachable!("an incomplete, tested column must be bool, enum or integer"),
        }
        .expect("an incomplete column has a missing constructor")
    }

    fn field_types<'a>(
        &'a self,
        constructor: &Constructor,
        ty: &'a ResolvedType,
    ) -> Vec<&'a ResolvedType> {
        match (constructor, ty) {
            (Constructor::Variant(id, variant), ResolvedType::Enum(_)) => self.enums[id.0].variants
                [variant.0]
                .payload
                .iter()
                .map(|field| &field.ty)
                .collect(),
            (Constructor::Tuple, ResolvedType::Tuple(fields)) => fields.iter().collect(),
            (Constructor::Struct(id), ResolvedType::Struct(_)) => self.structs[id.0]
                .fields
                .iter()
                .map(|field| &field.ty)
                .collect(),
            (
                Constructor::Bool(_)
                | Constructor::Integer(_)
                | Constructor::Char(_)
                | Constructor::String(_),
                _,
            ) => Vec::new(),
            _ => unreachable!("constructor must agree with its resolved type"),
        }
    }

    fn constructor_count(&self, ty: &ResolvedType) -> Option<u128> {
        match ty {
            ResolvedType::Bool => Some(2),
            ResolvedType::Enum(id) => Some(self.enums[id.0].variants.len() as u128),
            ResolvedType::Tuple(_) | ResolvedType::Struct(_) => Some(1),
            _ => ty.scalar_domain().map(|domain| {
                domain
                    .iter()
                    .map(|piece| (piece.limit - piece.first) as u128)
                    .sum()
            }),
        }
    }
}

fn project_array<'p>(
    positions: &BTreeSet<u64>,
    fields: Option<&'p ArrayFields>,
    tail: &[&'p Pattern],
) -> Row<'p> {
    positions
        .iter()
        .map(|index| {
            fields
                .and_then(|fields| fields.get(index))
                .unwrap_or(&Pattern::Wild)
        })
        .chain(tail.iter().copied())
        .collect()
}

fn scalar_domain(ty: &ResolvedType) -> Vec<IntegerInterval> {
    ty.scalar_domain()
        .expect("an integer range must be in an integer or char column")
}

fn missing_integer(column: &Column<'_>, ty: &ResolvedType) -> i128 {
    // Non-negative values first, then negatives, to keep integer witnesses stable.
    scalar_domain(ty)
        .into_iter()
        .flat_map(|piece| {
            (piece.first.max(0)..piece.limit).chain((piece.first..piece.limit.min(0)).rev())
        })
        .find(|&value| {
            !column
                .by_constructor
                .contains_key(&Constructor::Integer(value))
        })
        .expect("an incomplete integer column has a missing value")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Identifier, Import, ModuleId};
    use crate::diagnostic::SemanticDiagnostic as Diagnostic;
    use crate::token::{Token, TokenType};
    use crate::types::{IntWidth, ResolvedAlternative, ResolvedPayload, ResolvedVariant};

    fn analyze_coverage(
        subject: &ResolvedType,
        arms: &[ResolvedMatchArm],
        enums: &[EnumSchema],
    ) -> Coverage {
        super::analyze_coverage(subject, arms, enums, &[])
    }

    const WILD: ResolvedPattern = ResolvedPattern::Wildcard;
    const FALSE: ResolvedPattern = ResolvedPattern::Bool(false);
    const TRUE: ResolvedPattern = ResolvedPattern::Bool(true);
    const I32: ResolvedType = ResolvedType::Int {
        width: IntWidth::W32,
        signed: true,
    };
    const MATCH_SPAN: Span = Span {
        start: 0,
        end: 2000,
    };
    const LOCAL_SCOPE: WitnessScope<'static> = WitnessScope {
        module: ModuleId(0),
        imports: &[],
        enum_declaration: &|_| (ModuleId(0), false),
        structs: &[],
        struct_declaration: &|_| (ModuleId(0), false),
    };

    fn span(start: usize) -> Span {
        Span::new(start, start + 1)
    }

    fn arms(patterns: impl IntoIterator<Item = ResolvedPattern>) -> Vec<ResolvedMatchArm> {
        patterns
            .into_iter()
            .enumerate()
            .map(|(index, pattern)| ResolvedMatchArm {
                span: span(index),
                legacy_variant: None,
                pattern,
                bindings: Vec::new(),
                guard: None,
            })
            .collect()
    }

    fn pair(left: ResolvedPattern, right: ResolvedPattern) -> ResolvedPattern {
        ResolvedPattern::Tuple(vec![left, right])
    }

    #[test]
    fn sparse_array_witnesses_cover_gaps_without_expanding_the_array() {
        let limit = i64::MAX as u64;
        let cases = [
            (limit, vec![vec![(0, TRUE)]], "[false, ..]"),
            (limit, vec![vec![(limit - 1, TRUE)]], "[.., false]"),
            (
                limit,
                vec![vec![(0, TRUE)], vec![(limit - 1, TRUE)]],
                "[false, .., false]",
            ),
            (2, vec![vec![(0, TRUE)], vec![(1, TRUE)]], "[false, false]"),
            (5, vec![vec![(0, WILD), (1, TRUE)]], "[_, false, ..]"),
        ];
        for (length, patterns, witness) in cases {
            let ty = ResolvedType::Array {
                element: Box::new(ResolvedType::Bool),
                length,
            };
            let arms = arms(patterns.into_iter().map(ResolvedPattern::Array));
            assert_eq!(
                coverage_diagnostics(&ty, &arms, &[], &LOCAL_SCOPE, MATCH_SPAN),
                [Diagnostic::new(
                    format!("non-exhaustive `match`: `{witness}` is not covered"),
                    MATCH_SPAN,
                )],
            );
        }
    }

    #[test]
    fn sparse_array_intersection_combines_overlapping_absolute_positions() {
        let array = |values: &[(u64, i128)]| {
            Pattern::from(&ResolvedPattern::Array(
                values
                    .iter()
                    .map(|&(index, value)| (index, integer(value, &I32)))
                    .collect(),
            ))
        };
        let prefix = array(&[(0, 1), (1, 2)]);
        assert!(intersect_patterns(&prefix, &array(&[(1, 9), (2, 3)])).is_none());
        let Some(Pattern::Array(fields)) = intersect_patterns(&prefix, &array(&[(1, 2), (2, 3)]))
        else {
            panic!("expected an intersecting array");
        };
        assert_eq!(fields.keys().copied().collect::<Vec<_>>(), [0, 1, 2]);
        for (&index, pattern) in &fields {
            assert!(
                matches!(pattern, Pattern::Ctor(Constructor::Integer(value), _) if *value == i128::from(index + 1))
            );
        }
    }

    fn integer(value: i128, ty: &ResolvedType) -> ResolvedPattern {
        ResolvedPattern::Integer {
            value,
            ty: ty.clone(),
        }
    }

    fn either(alternatives: impl IntoIterator<Item = (usize, ResolvedPattern)>) -> ResolvedPattern {
        ResolvedPattern::Or(
            alternatives
                .into_iter()
                .map(|(start, pattern)| ResolvedAlternative {
                    span: span(start),
                    pattern,
                })
                .collect(),
        )
    }

    fn enum_schema(name: &str, variants: &[(&str, &[ResolvedType])]) -> EnumSchema {
        EnumSchema {
            name: name.to_string(),
            name_span: span(0),
            variants: variants
                .iter()
                .enumerate()
                .map(|(index, (name, payload))| ResolvedVariant {
                    id: VariantId(index),
                    name: name.to_string(),
                    name_span: span(index),
                    payload: payload
                        .iter()
                        .map(|ty| ResolvedPayload {
                            ty: ty.clone(),
                            span: span(index),
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn variant(enum_id: usize, id: usize, payload: Vec<ResolvedPattern>) -> ResolvedPattern {
        ResolvedPattern::Variant {
            enum_id: EnumId(enum_id),
            variant: VariantId(id),
            payload,
        }
    }

    fn tuple_coverage(patterns: impl IntoIterator<Item = ResolvedPattern>) -> Coverage {
        analyze_coverage(
            &ResolvedType::Tuple(vec![I32, ResolvedType::Bool]),
            &arms(patterns),
            &[],
        )
    }

    #[test]
    fn bool_requires_both_values() {
        let arms = arms([FALSE, TRUE, FALSE]);
        assert!(
            analyze_coverage(&ResolvedType::Bool, &arms[..1], &[])
                .missing
                .is_some()
        );
        assert_eq!(
            analyze_coverage(&ResolvedType::Bool, &arms, &[]),
            Coverage {
                missing: None,
                unreachable: vec![Unreachable::Arm(2)],
            }
        );
    }

    #[test]
    fn guarded_arms_do_not_cover_later_arms() {
        let mut arms = arms([TRUE, TRUE, FALSE]);
        arms[0].guard = Some(crate::types::ResolvedMatchGuard {
            span: span(10),
            captures: Vec::new(),
        });
        let incomplete = analyze_coverage(&ResolvedType::Bool, &arms[..1], &[]);
        assert_eq!(incomplete.missing.unwrap().witness, WitnessPattern::Wild);
        assert!(incomplete.unreachable.is_empty());

        let with_fallback = analyze_coverage(&ResolvedType::Bool, &arms, &[]);
        assert_eq!(
            with_fallback,
            Coverage {
                missing: None,
                unreachable: Vec::new()
            }
        );

        arms.swap(0, 1);
        assert_eq!(
            analyze_coverage(&ResolvedType::Bool, &arms, &[]).unreachable,
            [Unreachable::Arm(1)],
        );
    }

    #[test]
    fn guarded_alternatives_still_exclude_later_candidates_of_the_same_arm() {
        let mut arms = arms([either([(10, TRUE), (11, TRUE)]), TRUE, FALSE]);
        arms[0].guard = Some(crate::types::ResolvedMatchGuard {
            span: span(12),
            captures: Vec::new(),
        });
        assert_eq!(
            analyze_coverage(&ResolvedType::Bool, &arms, &[]),
            Coverage {
                missing: None,
                unreachable: vec![Unreachable::Alternative(span(11))]
            },
        );
    }

    #[test]
    fn pattern_regions_keep_nested_values_and_subtract_excluded_values() {
        let enums = [enum_schema("Choice", &[("Value", &[I32]), ("Empty", &[])])];
        let value = |n| variant(0, 0, vec![integer(n, &I32)]);
        let subject_type =
            ResolvedType::Tuple(vec![ResolvedType::Bool, ResolvedType::Enum(EnumId(0))]);
        let site = MatchSite {
            mode: crate::types::MatchMode::Owned,
            result_type: ResolvedType::Unit,
            subject_type,
            arms: arms([
                pair(TRUE, either([(10, value(1)), (11, value(2))])),
                pair(TRUE, value(2)),
                pair(FALSE, value(2)),
                pair(TRUE, value(1)),
            ]),
        };
        let regions = PatternRegions::new(&site, &enums, &[]);
        let (first, missed) = regions.split(&regions.whole(), 0);
        assert!(regions.split(&missed.unwrap(), 1).0.is_none());
        let first = first.unwrap();
        assert!(regions.split(&first, 2).0.is_none());
        let (two, one) = regions.split(&first, 1);
        let two = two.unwrap();
        assert!(regions.split(&two, 3).0.is_none());
        let (only_one, remainder) = regions.split(&one.unwrap(), 3);
        assert!(only_one.is_some());
        assert!(remainder.is_none());
    }

    #[test]
    fn enum_requires_all_variants() {
        let ty = ResolvedType::Enum(EnumId(0));
        let enums = [enum_schema("Direction", &[("Left", &[]), ("Right", &[])])];
        let arms = arms([variant(0, 0, vec![]), variant(0, 1, vec![])]);
        assert!(analyze_coverage(&ty, &arms[..1], &enums).missing.is_some());
        assert!(analyze_coverage(&ty, &arms, &enums).missing.is_none());
    }

    #[test]
    fn tuple_requires_all_combinations() {
        let ty = ResolvedType::Tuple(vec![ResolvedType::Bool, ResolvedType::Bool]);
        let arms = arms([pair(WILD, FALSE), pair(FALSE, TRUE), pair(TRUE, TRUE)]);
        assert_eq!(
            coverage_diagnostics(&ty, &arms[..2], &[], &LOCAL_SCOPE, MATCH_SPAN),
            [Diagnostic::new(
                "non-exhaustive `match`: `(true, true)` is not covered",
                MATCH_SPAN
            )],
        );
        assert_eq!(
            analyze_coverage(&ty, &arms, &[]),
            Coverage {
                missing: None,
                unreachable: vec![],
            }
        );
    }

    #[test]
    fn nested_option_result_requires_all_payloads() {
        let ty = ResolvedType::Enum(EnumId(1));
        let enums = [
            enum_schema(
                "Result",
                &[("Ok", &[ResolvedType::Bool]), ("Err", &[ResolvedType::Str])],
            ),
            enum_schema(
                "Option",
                &[("None", &[]), ("Some", &[ResolvedType::Enum(EnumId(0))])],
            ),
        ];
        let some = |result| variant(1, 1, vec![result]);
        let arms = arms([
            variant(1, 0, vec![]),
            some(variant(0, 1, vec![WILD])),
            some(variant(0, 0, vec![FALSE])),
            some(variant(0, 0, vec![TRUE])),
        ]);
        assert_eq!(
            coverage_diagnostics(&ty, &arms[..3], &enums, &LOCAL_SCOPE, MATCH_SPAN),
            [Diagnostic::new(
                "non-exhaustive `match`: `Option::Some(Result::Ok(true))` is not covered",
                MATCH_SPAN,
            )],
        );
        assert_eq!(
            analyze_coverage(&ty, &arms, &enums),
            Coverage {
                missing: None,
                unreachable: vec![],
            }
        );
    }

    #[test]
    fn binding_covers_a_type_without_constructors() {
        let ty = ResolvedType::Str;
        assert!(analyze_coverage(&ty, &[], &[]).missing.is_some());
        let arms = arms([
            ResolvedPattern::Binding {
                declaration: span(0),
            },
            WILD,
        ]);
        assert_eq!(
            analyze_coverage(&ty, &arms, &[]),
            Coverage {
                missing: None,
                unreachable: vec![Unreachable::Arm(1)],
            }
        );
    }

    #[test]
    fn u8_enumeration_requires_256_distinct_values() {
        let ty = ResolvedType::Int {
            width: IntWidth::W8,
            signed: false,
        };
        let mut arms = arms((0..=255).map(|value| integer(value, &ty)));
        let start = std::time::Instant::now();
        let coverage = analyze_coverage(&ty, &arms, &[]);
        eprintln!(
            "u8 256-value coverage (including arm reachability): {:?}",
            start.elapsed()
        );
        assert_eq!(
            coverage,
            Coverage {
                missing: None,
                unreachable: vec![]
            }
        );
        arms[255].pattern = integer(0, &ty);
        assert_eq!(
            analyze_coverage(&ty, &arms, &[]),
            Coverage {
                missing: Some(Missing {
                    witness: WitnessPattern::Ctor(Constructor::Integer(255), vec![]),
                    legacy_variants: vec![],
                }),
                unreachable: vec![Unreachable::Arm(255)],
            }
        );
    }

    #[test]
    fn signed_and_unsigned_64_bit_counts_fit() {
        for (signed, low, high, missing) in [
            (false, 0, i128::from(u64::MAX), 1),
            (true, i128::from(i64::MIN), i128::from(i64::MAX), 0),
        ] {
            let ty = ResolvedType::Int {
                width: IntWidth::W64,
                signed,
            };
            let checker = CoverageChecker {
                subject_type: &ty,
                enums: &[],
                structs: &[],
            };
            assert_eq!(
                checker.constructor_count(&ty),
                Some(18_446_744_073_709_551_616)
            );
            let arms = arms([integer(low, &ty), integer(high, &ty), WILD]);
            assert_eq!(
                analyze_coverage(&ty, &arms[..2], &[]),
                Coverage {
                    missing: Some(Missing {
                        witness: WitnessPattern::Ctor(Constructor::Integer(missing), vec![]),
                        legacy_variants: vec![],
                    }),
                    unreachable: vec![],
                }
            );
            assert_eq!(
                analyze_coverage(&ty, &arms, &[]),
                Coverage {
                    missing: None,
                    unreachable: vec![],
                }
            );
        }
    }

    #[test]
    fn alternatives_in_sibling_fields_stay_available() {
        let zero = integer(0, &I32);
        let one = integer(1, &I32);
        let coverage = tuple_coverage([
            pair(zero.clone(), FALSE),
            pair(
                either([(10, zero), (11, one)]),
                either([(12, FALSE), (13, TRUE)]),
            ),
        ]);
        assert!(coverage.unreachable.is_empty());
    }

    #[test]
    fn preceding_arm_can_cover_one_alternative() {
        let zero = integer(0, &I32);
        let coverage = tuple_coverage([
            pair(zero.clone(), WILD),
            pair(either([(10, zero), (11, integer(1, &I32))]), FALSE),
        ]);
        assert_eq!(coverage.unreachable, [Unreachable::Alternative(span(10))]);
    }

    #[test]
    fn preceding_outer_alternative_can_cover_one_inner_alternative() {
        let zero = integer(0, &I32);
        let coverage = tuple_coverage([either([
            (10, pair(zero.clone(), FALSE)),
            (
                11,
                pair(either([(12, zero), (13, integer(1, &I32))]), FALSE),
            ),
        ])]);
        assert_eq!(coverage.unreachable, [Unreachable::Alternative(span(12))]);
    }

    #[test]
    fn later_outer_alternative_does_not_cover_inner_alternatives() {
        let coverage = tuple_coverage([either([
            (
                10,
                pair(
                    either([(11, integer(0, &I32)), (12, integer(1, &I32))]),
                    FALSE,
                ),
            ),
            (13, pair(WILD, WILD)),
        ])]);
        assert!(coverage.missing.is_none());
        assert!(coverage.unreachable.is_empty());
    }

    #[test]
    fn unreachable_outer_alternative_still_checks_inner_alternatives() {
        let zero = integer(0, &I32);
        let coverage = tuple_coverage([either([
            (10, pair(zero.clone(), WILD)),
            (11, pair(zero, either([(12, FALSE), (13, TRUE)]))),
            (14, pair(WILD, WILD)),
        ])]);
        assert!(coverage.missing.is_none());
        assert_eq!(
            coverage.unreachable,
            [11, 12, 13].map(|start| Unreachable::Alternative(span(start)))
        );
    }

    #[test]
    fn non_exhaustive_bool_names_missing_value() {
        assert_eq!(
            coverage_diagnostics(
                &ResolvedType::Bool,
                &arms([TRUE]),
                &[],
                &LOCAL_SCOPE,
                MATCH_SPAN
            ),
            [Diagnostic::new(
                "non-exhaustive `match`: `false` is not covered",
                MATCH_SPAN
            )],
        );
    }

    #[test]
    fn non_exhaustive_integers_choose_missing_values_in_range() {
        for (signed, values, expected) in [
            (
                false,
                (0..=255).filter(|&value| value != 17).collect::<Vec<_>>(),
                "17",
            ),
            (true, (0..=127).collect(), "-1"),
        ] {
            let ty = ResolvedType::Int {
                width: IntWidth::W8,
                signed,
            };
            let arms = arms(values.into_iter().map(|value| integer(value, &ty)));
            assert_eq!(
                coverage_diagnostics(&ty, &arms, &[], &LOCAL_SCOPE, MATCH_SPAN),
                [Diagnostic::new(
                    format!("non-exhaustive `match`: `{expected}` is not covered"),
                    MATCH_SPAN
                )],
            );
        }
    }

    #[test]
    fn missing_variants_use_legacy_wording_only_with_exhaustive_present_payloads() {
        let ty = ResolvedType::Enum(EnumId(0));
        let enums = [enum_schema(
            "E",
            &[
                ("Z", &[I32, ResolvedType::Bool]),
                ("A", &[]),
                ("Present", &[ResolvedType::Bool]),
            ],
        )];
        let present = |value| variant(0, 2, vec![value]);
        let covered = arms([either([(10, present(TRUE)), (20, present(FALSE))])]);
        assert_eq!(
            coverage_diagnostics(&ty, &covered, &enums, &LOCAL_SCOPE, MATCH_SPAN),
            [Diagnostic::new(
                "non-exhaustive `match` on enum `E`: missing variant(s): Z, A; `E::Z(_, _)` is not covered",
                MATCH_SPAN,
            )],
        );
        assert_eq!(
            coverage_diagnostics(
                &ty,
                &arms([present(TRUE)]),
                &enums,
                &LOCAL_SCOPE,
                MATCH_SPAN
            ),
            [Diagnostic::new(
                "non-exhaustive `match`: `E::Z(_, _)` is not covered",
                MATCH_SPAN
            )],
        );
    }

    #[test]
    fn imported_enum_witness_uses_only_names_visible_in_the_match_module() {
        fn import(name: &str, from: usize, to: usize) -> Import {
            Import {
                name: Identifier {
                    token: Token {
                        token_type: TokenType::Ident(name.to_string()),
                        literal: name.to_string(),
                        span: span(0),
                    },
                    value: name.to_string(),
                },
                module: ModuleId(from),
                target_module: ModuleId(to),
            }
        }
        let enums = [
            enum_schema(
                "E",
                &[("A", &[ResolvedType::Enum(EnumId(1)), ResolvedType::Bool])],
            ),
            enum_schema("Inner", &[("Value", &[])]),
        ];
        let imports = [import("outer", 0, 1), import("inner", 1, 2)];
        let scope = WitnessScope {
            module: ModuleId(0),
            imports: &imports,
            enum_declaration: &|id| (ModuleId(id.0 + 1), true),
            structs: &[],
            struct_declaration: &|_| (ModuleId(0), false),
        };
        let covered = arms([variant(0, 0, vec![WILD, TRUE])]);
        assert_eq!(
            coverage_diagnostics(
                &ResolvedType::Enum(EnumId(0)),
                &covered,
                &enums,
                &scope,
                MATCH_SPAN
            ),
            [Diagnostic::new(
                "non-exhaustive `match`: `outer.E::A(_, false)` is not covered",
                MATCH_SPAN
            )],
        );
    }

    #[test]
    fn reachability_diagnostics_use_alternative_variant_and_pattern_spans() {
        let ty = ResolvedType::Enum(EnumId(0));
        let enums = [enum_schema(
            "E",
            &[("A", &[ResolvedType::Bool]), ("B", &[ResolvedType::Bool])],
        )];
        let binding = ResolvedPattern::Binding {
            declaration: span(20),
        };
        let a = |payload| variant(0, 0, vec![payload]);
        let b = |payload| variant(0, 1, vec![payload]);
        let mut arms = arms([
            a(WILD),
            a(binding.clone()),
            a(TRUE),
            either([(40, b(TRUE)), (41, a(TRUE)), (42, b(FALSE))]),
            binding,
            b(WILD),
        ]);
        arms[1].span = Span::new(10, 22);
        arms[1].legacy_variant = Some(span(13));
        arms[2].span = Span::new(25, 36);
        arms[2].legacy_variant = Some(span(28));
        arms[3].span = Span::new(40, 55);
        arms[4].span = Span::new(60, 65);
        arms[5].span = Span::new(70, 77);
        arms[5].legacy_variant = Some(span(73));
        assert_eq!(
            coverage_diagnostics(&ty, &arms, &enums, &LOCAL_SCOPE, MATCH_SPAN),
            [
                Diagnostic::new(
                    "unreachable pattern: variant `E::A` is already covered",
                    span(13)
                ),
                Diagnostic::new("unreachable `match` arm", Span::new(25, 36)),
                Diagnostic::new("unreachable pattern", span(41)),
                Diagnostic::new("unreachable `match` arm", Span::new(60, 65)),
                Diagnostic::new("unreachable `match` arm", Span::new(70, 77)),
            ],
        );
    }

    fn char_range(first: i128, limit: i128) -> ResolvedPattern {
        ResolvedPattern::IntegerRange {
            interval: IntegerInterval { first, limit },
            ty: ResolvedType::Char,
        }
    }

    fn char_missing(arms: &[ResolvedMatchArm]) -> Option<i128> {
        match analyze_coverage(&ResolvedType::Char, arms, &[])
            .missing?
            .witness
        {
            WitnessPattern::Ctor(Constructor::Char(value), _) => Some(i128::from(value)),
            other => panic!("unexpected witness {other:?}"),
        }
    }

    #[test]
    fn char_domain_has_two_intervals_and_1112064_values() {
        assert_eq!(
            ResolvedType::Char.scalar_domain(),
            Some(vec![
                IntegerInterval {
                    first: 0,
                    limit: 0xD800
                },
                IntegerInterval {
                    first: 0xE000,
                    limit: 0x11_0000
                },
            ])
        );
        let checker = CoverageChecker {
            subject_type: &ResolvedType::Char,
            enums: &[],
            structs: &[],
        };
        assert_eq!(
            checker.constructor_count(&ResolvedType::Char),
            Some(1_112_064)
        );
    }

    #[test]
    fn char_ranges_on_both_sides_of_the_surrogate_gap_are_exhaustive() {
        let arms = arms([char_range(0, 0xD800), char_range(0xE000, 0x11_0000)]);
        assert_eq!(
            analyze_coverage(&ResolvedType::Char, &arms, &[]),
            Coverage {
                missing: None,
                unreachable: vec![]
            }
        );
    }

    #[test]
    fn char_missing_values_skip_the_surrogate_gap() {
        assert_eq!(char_missing(&arms([char_range(0, 0xD800)])), Some(0xE000));
        assert_eq!(
            char_missing(&arms([char_range(0, 0x41), char_range(0x42, 0x11_0000)])),
            Some(0x41)
        );
        assert_eq!(char_missing(&arms([char_range(0, 0xE000)])), Some(0xE000));
    }

    #[test]
    fn char_range_spanning_the_gap_after_two_covering_ranges_is_unreachable() {
        let arms = arms([
            char_range(0, 0xD800),
            char_range(0xE000, 0x11_0000),
            char_range(0x41, 0xE100),
        ]);
        assert_eq!(
            analyze_coverage(&ResolvedType::Char, &arms, &[]),
            Coverage {
                missing: None,
                unreachable: vec![Unreachable::Arm(2)]
            }
        );
    }

    #[test]
    fn char_range_over_one_covered_side_and_the_gap_is_still_useful_when_other_side_is_open() {
        let arms = arms([char_range(0, 0xD800), char_range(0x41, 0xE100)]);
        assert_eq!(
            analyze_coverage(&ResolvedType::Char, &arms, &[]).unreachable,
            vec![]
        );
    }
}
