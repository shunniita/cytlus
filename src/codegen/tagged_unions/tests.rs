use super::*;
use crate::lexer::Lexer;
use crate::parser::Parser;
use crate::types::{
    IntWidth, MatchBindingCapture, ReferenceAccess, ResolvedAlternative, ResolvedBinding,
    ResolvedType, StructId, TempKey, TempRole, VariantId,
};
use crate::validated::validate_program;

const BINDING: Span = Span { start: 1, end: 2 };

fn with_generator(test: impl FnOnce(&CodeGenerator<'_>)) {
    let mut parser = Parser::new(Lexer::new(
        concat!(
            "#[move] enum Inner { Left(i32, bool), Right(i32, bool), Middle(bool, i32) } ",
            "#[move] enum Outer { Wrapped(Inner, i32, bool), Empty, Raw(i32) } ",
            "enum Plain { Item(i32), Empty } ",
            "enum Single { Wrap(i32) } ",
            "struct Point { x: i32, y: i32 } ",
            "fn tuple_names() { let sample: (i32, i32, i32) = (0, 1, 2); } ",
            "fn compare_text(left: str, right: str) -> bool { return left == right; }"
        )
        .to_string(),
    ));
    let program = parser.parse_program();
    assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
    let validated = validate_program(&program).unwrap();
    test(&CodeGenerator::new(&validated));
}

fn key(owner: Span, role: TempRole) -> TempKey {
    TempKey {
        owner,
        role,
        ordinal: 0,
    }
}

fn subject(ty: ResolvedType) -> MatchSubjectCapture {
    MatchSubjectCapture::OwnedValue {
        ty,
        key: key(Span::new(0, 1), TempRole::MatchSubject),
    }
}

fn observed(enum_id: usize) -> MatchSubjectCapture {
    MatchSubjectCapture::ObservedPlace {
        enum_id: EnumId(enum_id),
        access: ReferenceAccess::Shared,
        anchors: Vec::new(),
        key: key(Span::new(0, 1), TempRole::MatchSubject),
    }
}

fn variant(enum_id: usize, variant: usize, payload: Vec<ResolvedPattern>) -> ResolvedPattern {
    ResolvedPattern::Variant {
        enum_id: EnumId(enum_id),
        variant: VariantId(variant),
        payload,
    }
}

fn int_type(width: IntWidth, signed: bool) -> ResolvedType {
    ResolvedType::Int { width, signed }
}

fn integer(value: impl Into<i128>, width: IntWidth, signed: bool) -> ResolvedPattern {
    ResolvedPattern::Integer {
        value: value.into(),
        ty: int_type(width, signed),
    }
}

fn or(patterns: Vec<ResolvedPattern>) -> ResolvedPattern {
    ResolvedPattern::Or(
        patterns
            .into_iter()
            .enumerate()
            .map(|(index, pattern)| ResolvedAlternative {
                span: Span::new(index, index + 1),
                pattern,
            })
            .collect(),
    )
}

fn arm(pattern: ResolvedPattern, binding_type: Option<ResolvedType>) -> MatchArmPlan {
    MatchArmPlan {
        pattern,
        guard: None,
        bindings: binding_type
            .into_iter()
            .map(|ty| MatchBindingCapture {
                declaration: BINDING,
                ty,
                key: key(BINDING, TempRole::MatchBinding),
            })
            .collect(),
    }
}

// 各事実集合は短絡評価で到達し得る1経路を表す。別の候補で確定したtagを持ち越さない
type Facts<'a> = Vec<(&'a str, PatternCheck, bool)>;

fn guarded(path: &str, facts: &Facts<'_>) {
    let mut rest = path;
    while let Some(index) = rest.find("cytlus_payload.cytlus_variant_") {
        let prefix_len = path.len() - rest.len() + index;
        let tag = format!("{}cytlus_tag", &path[..prefix_len]);
        let variant = &rest[index + "cytlus_payload.cytlus_variant_".len()..];
        let (ordinal, tail) = variant.split_once('.').unwrap();
        let check = PatternCheck::Tag(VariantId(ordinal.parse().unwrap()));
        assert!(
            facts
                .iter()
                .any(|&(test_path, test, passed)| test_path == tag && test == check && passed),
            "unguarded payload {path}: {facts:?}"
        );
        rest = tail;
    }
}

fn consistent(facts: &Facts<'_>, path: &str, check: PatternCheck, passed: bool) -> bool {
    facts
        .iter()
        .all(|&(prior_path, prior_check, prior_passed)| {
            if prior_path != path {
                return true;
            }
            match (prior_check, check) {
                (PatternCheck::Bool(a), PatternCheck::Bool(b)) => {
                    (a == prior_passed) == (b == passed)
                }
                (a, b) if a == b => prior_passed == passed,
                _ => !(prior_passed && passed),
            }
        })
}

fn condition_paths<'a>(
    cond: &'a Cond,
    incoming: Vec<Facts<'a>>,
) -> (Vec<Facts<'a>>, Vec<Facts<'a>>) {
    let mut passed = Vec::new();
    let mut failed = Vec::new();
    match cond {
        Cond::Test { path, check } => {
            for facts in incoming {
                guarded(path, &facts);
                if consistent(&facts, path, *check, true) {
                    let mut branch = facts.clone();
                    branch.push((path, *check, true));
                    passed.push(branch);
                }
                if consistent(&facts, path, *check, false) {
                    let mut branch = facts;
                    branch.push((path, *check, false));
                    failed.push(branch);
                }
            }
        }
        Cond::And(terms) => {
            passed = incoming;
            for term in terms {
                let (yes, no) = condition_paths(term, passed);
                passed = yes;
                failed.extend(no);
            }
        }
        Cond::Or(alternatives) => {
            failed = incoming;
            for alternative in alternatives {
                let (yes, no) = condition_paths(alternative, failed);
                failed = no;
                passed.extend(yes);
            }
        }
        _ => panic!("expected a condition: {cond:?}"),
    }
    (passed, failed)
}

fn extraction_paths<'a>(extraction: &'a Cond, incoming: Vec<Facts<'a>>) {
    match extraction {
        Cond::Read { path } => {
            for facts in &incoming {
                guarded(path, facts);
            }
        }
        Cond::Select {
            cond,
            then,
            otherwise,
        } => {
            let (yes, no) = condition_paths(cond, incoming);
            extraction_paths(then, yes);
            extraction_paths(otherwise, no);
        }
        _ => panic!("expected an extraction: {extraction:?}"),
    }
}

fn verify_arm_trees(trees: &[(Option<Cond>, Vec<Cond>)]) {
    let mut fallthrough = vec![Vec::new()];
    for (test, bindings) in trees {
        let (matched, failed) = match test {
            Some(test) => {
                assert_round_trip(test);
                condition_paths(test, fallthrough)
            }
            None => (fallthrough, Vec::new()),
        };
        assert!(!matched.is_empty(), "fixture arm must be reachable");
        for value in bindings {
            assert_round_trip(value);
            extraction_paths(value, matched.clone());
        }
        fallthrough = failed;
    }
}

#[derive(Debug, PartialEq, Eq)]
enum CTree<'a> {
    Path(&'a str),
    Compare(&'a str, i128),
    AtLeast(&'a str, i128),
    Below(&'a str, i128),
    Not(Box<Self>),
    And(Vec<Self>),
    Or(Vec<Self>),
    Select(Box<Self>, Box<Self>, Box<Self>),
}

fn c_tree(cond: &Cond) -> CTree<'_> {
    match cond {
        Cond::Test { path, check } => match check {
            PatternCheck::Tag(variant) => CTree::Compare(path, variant.0 as i128),
            PatternCheck::Integer(value) => CTree::Compare(path, *value),
            PatternCheck::IntegerAtLeast(value) => CTree::AtLeast(path, *value),
            PatternCheck::IntegerBelow(value) => CTree::Below(path, *value),
            PatternCheck::Bool(true) => CTree::Path(path),
            PatternCheck::Bool(false) => CTree::Not(Box::new(CTree::Path(path))),
        },
        Cond::Read { path } => CTree::Path(path),
        Cond::And(terms) => CTree::And(terms.iter().map(c_tree).collect()),
        Cond::StringEqual { .. } => unreachable!("the scalar C tree has no string comparisons"),
        Cond::Or(alternatives) => CTree::Or(alternatives.iter().map(c_tree).collect()),
        Cond::Select {
            cond,
            then,
            otherwise,
        } => CTree::Select(
            Box::new(c_tree(cond)),
            Box::new(c_tree(then)),
            Box::new(c_tree(otherwise)),
        ),
    }
}

struct CParser<'a> {
    rest: &'a str,
}

impl<'a> CParser<'a> {
    fn parse(text: &'a str) -> CTree<'a> {
        let mut parser = Self { rest: text };
        let tree = parser.select();
        assert!(
            parser.rest.trim().is_empty(),
            "unparsed text: {}",
            parser.rest
        );
        tree
    }

    fn take(&mut self, token: &str) -> bool {
        if let Some(rest) = self.rest.trim_start().strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn require(&mut self, token: &str) {
        assert!(self.take(token), "expected {token:?} in {:?}", self.rest);
    }

    fn select(&mut self) -> CTree<'a> {
        let cond = self.disjunction();
        if !self.take("?") {
            return cond;
        }
        let then = self.select();
        self.require(":");
        CTree::Select(Box::new(cond), Box::new(then), Box::new(self.select()))
    }

    fn disjunction(&mut self) -> CTree<'a> {
        self.chain(Self::conjunction, "||", CTree::Or)
    }

    fn conjunction(&mut self) -> CTree<'a> {
        self.chain(Self::comparison, "&&", CTree::And)
    }

    fn chain(
        &mut self,
        operand: fn(&mut Self) -> CTree<'a>,
        operator: &str,
        combine: fn(Vec<CTree<'a>>) -> CTree<'a>,
    ) -> CTree<'a> {
        let first = operand(self);
        if !self.take(operator) {
            return first;
        }
        let mut terms = vec![first, operand(self)];
        while self.take(operator) {
            terms.push(operand(self));
        }
        combine(terms)
    }

    fn comparison(&mut self) -> CTree<'a> {
        let left = self.unary();
        let compare = if self.take("==") {
            CTree::Compare
        } else if self.take(">=") {
            CTree::AtLeast
        } else if self.take("<") {
            CTree::Below
        } else {
            return left;
        };
        let CTree::Path(path) = left else {
            panic!("invalid comparison operand: {left:?}");
        };
        compare(path, self.constant())
    }

    fn unary(&mut self) -> CTree<'a> {
        if self.take("!") {
            CTree::Not(Box::new(self.unary()))
        } else if self.take("(") {
            let grouped = self.select();
            self.require(")");
            grouped
        } else {
            CTree::Path(self.word())
        }
    }

    fn constant(&mut self) -> i128 {
        if self.take("INT64_MIN") {
            return i128::from(i64::MIN);
        }
        let grouped = self.take("UINT64_C(") || self.take("INT64_C(") || self.take("(");
        let value = self.word().parse().unwrap();
        if grouped {
            self.require(")");
        }
        value
    }

    fn word(&mut self) -> &'a str {
        let rest = self.rest.trim_start();
        let end = rest
            .find(|ch: char| !identifier_char(ch) && !".*->".contains(ch))
            .unwrap_or(rest.len());
        assert_ne!(end, 0, "expected a path or number in {rest:?}");
        self.rest = &rest[end..];
        &rest[..end]
    }
}

fn identifier_char(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphanumeric()
}

#[test]
fn string_pattern_can_select_a_binding_after_the_arm_test_is_elided() {
    with_generator(|generator| {
        let literal = ResolvedPattern::String("a\0b".into());
        let binding = ResolvedPattern::Binding {
            declaration: BINDING,
        };
        let pattern = or(vec![
            ResolvedPattern::Tuple(vec![literal, binding.clone()]),
            ResolvedPattern::Tuple(vec![binding, ResolvedPattern::Wildcard]),
        ]);
        let path = MatchPath {
            text: "pair".into(),
            pointer: false,
        };
        assert!(generator.pattern_condition(&pattern, &path).is_none());
        assert!(!generator.match_string_eq_used.get());
        let value = generator
            .pattern_binding_value(&pattern, BINDING, &path)
            .unwrap();
        let first = generator.names.tuple_member(0);
        let second = generator.names.tuple_member(1);
        assert_eq!(
            generator.render_match_condition(&value),
            format!(
                r#"cytlus_str_eq(pair.{first}, (cytlus_str){{ (const unsigned char *)"a\000b", 3 }}) ? pair.{second} : pair.{first}"#,
            ),
        );
        assert!(generator.match_string_eq_used.get());
    });
}

#[test]
fn integer_range_comparisons_round_trip() {
    assert_round_trip(&Cond::And(vec![
        Cond::Test {
            path: "subject".to_string(),
            check: PatternCheck::IntegerAtLeast(-1),
        },
        Cond::Test {
            path: "subject".to_string(),
            check: PatternCheck::IntegerBelow(i128::from(u64::MAX)),
        },
    ]));
}

fn assert_round_trip(cond: &Cond) {
    let text = cond.render();
    for (index, _) in text.match_indices('(') {
        let identifier = text[..index]
            .trim_end()
            .rsplit(|ch| !identifier_char(ch))
            .next()
            .unwrap();
        assert!(
            !identifier.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
                || matches!(identifier, "UINT64_C" | "INT64_C"),
            "unexpected call in {text}"
        );
    }
    for identifier in text.split(|ch| !identifier_char(ch)) {
        assert!(
            !identifier.starts_with("cytlus_trap") && !identifier.starts_with("cytlus_checked"),
            "{text}"
        );
    }
    assert_eq!(CParser::parse(&text), c_tree(cond), "{text}");
}

fn payload(prefix: &str, variant: usize, field: usize) -> String {
    format!("{prefix}cytlus_payload.cytlus_variant_{variant}.cytlus_field_{field}")
}

#[test]
fn observed_nested_or_guards_payload_tests_and_extraction() {
    use ResolvedPattern::{Binding, Bool, Wildcard};
    let binding = Binding {
        declaration: BINDING,
    };
    let inner = or(vec![
        variant(0, 0, vec![binding.clone(), Bool(true)]),
        variant(0, 1, vec![binding.clone(), Bool(false)]),
        variant(0, 2, vec![Bool(true), binding.clone()]),
    ]);
    let arms = [
        arm(
            or(vec![
                variant(
                    1,
                    0,
                    vec![inner, integer(-7, IntWidth::W32, true), Bool(true)],
                ),
                variant(1, 2, vec![binding]),
            ]),
            Some(int_type(IntWidth::W32, true)),
        ),
        arm(variant(1, 0, vec![Wildcard, Wildcard, Wildcard]), None),
        arm(variant(1, 1, vec![]), None),
    ];
    with_generator(|generator| {
        let subject = observed(1);
        let path = MatchPath::subject(&subject, "p");
        let trees: Vec<_> = arms
            .iter()
            .map(|arm| {
                (
                    generator.pattern_condition(&arm.pattern, &path),
                    arm.bindings
                        .iter()
                        .map(|capture| {
                            generator
                                .pattern_binding_value(&arm.pattern, capture.declaration, &path)
                                .unwrap()
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        verify_arm_trees(&trees);

        let inner = format!("{}.", payload("p->", 0, 0));
        let left = format!(
            "{inner}cytlus_tag == UINT64_C(0) && {}",
            payload(&inner, 0, 1)
        );
        let right = format!(
            "{inner}cytlus_tag == UINT64_C(1) && !{}",
            payload(&inner, 1, 1)
        );
        let middle = format!(
            "{inner}cytlus_tag == UINT64_C(2) && {}",
            payload(&inner, 2, 0)
        );
        let wrapped = format!(
            "(p->cytlus_tag == UINT64_C(0) && (({left}) || ({right}) || ({middle})) && {} == (-7) && {})",
            payload("p->", 0, 1),
            payload("p->", 0, 2)
        );
        assert_eq!(
            generator.match_arm_condition(&subject, "p", &arms[0], None, &[]),
            format!("{wrapped} || (p->cytlus_tag == UINT64_C(2))")
        );
        assert_eq!(
            trees[0].1[0].render(),
            format!(
                "{wrapped} ? ({left}) ? {} : ({right}) ? {} : {} : {}",
                payload(&inner, 0, 0),
                payload(&inner, 1, 0),
                payload(&inner, 2, 1),
                payload("p->", 2, 0)
            )
        );
    });
}

#[test]
fn overlapping_or_extracts_from_first_match() {
    use ResolvedPattern::{Binding, Tuple, Wildcard};
    let binding = Binding {
        declaration: BINDING,
    };
    let pattern = or(vec![
        Tuple(vec![
            integer(0, IntWidth::W32, true),
            binding.clone(),
            Wildcard,
        ]),
        Tuple(vec![Wildcard, integer(1, IntWidth::W32, true), binding]),
    ]);
    let int = int_type(IntWidth::W32, true);
    with_generator(|generator| {
        let subject = subject(ResolvedType::Tuple(vec![int; 3]));
        let path = MatchPath::subject(&subject, "t");
        let test = generator.pattern_condition(&pattern, &path).unwrap();
        let value = generator
            .pattern_binding_value(&pattern, BINDING, &path)
            .unwrap();
        assert_eq!(
            test.render(),
            "(t.cytlus_element_0 == 0) || (t.cytlus_element_1 == 1)"
        );
        assert_eq!(
            value.render(),
            "t.cytlus_element_0 == 0 ? t.cytlus_element_1 : t.cytlus_element_2"
        );
        verify_arm_trees(&[(Some(test), vec![value])]);
    });
}

#[test]
fn single_terms_and_unconditional_arms_keep_their_c_spelling() {
    use ResolvedPattern::{Binding, Bool, Tuple, Wildcard};
    with_generator(|generator| {
        let owned = subject(ResolvedType::Bool);
        let observed = observed(2);
        for (capture, pattern, expected) in [
            (
                &observed,
                variant(2, 0, vec![Wildcard]),
                "t->cytlus_tag == UINT64_C(0)",
            ),
            (&owned, Bool(true), "t"),
            (&owned, Bool(false), "!t"),
            (
                &subject(int_type(IntWidth::W64, true)),
                integer(i64::MIN, IntWidth::W64, true),
                "t == INT64_MIN",
            ),
            (
                &subject(int_type(IntWidth::W64, false)),
                integer(u64::MAX, IntWidth::W64, false),
                "t == UINT64_C(18446744073709551615)",
            ),
            (
                &subject(int_type(IntWidth::W32, true)),
                integer(-7, IntWidth::W32, true),
                "t == (-7)",
            ),
            (
                &subject(int_type(IntWidth::W8, false)),
                integer(255, IntWidth::W8, false),
                "t == 255",
            ),
            (&owned, or(vec![Bool(false), Wildcard]), "1"),
            (
                &subject(ResolvedType::Tuple(vec![ResolvedType::Bool; 2])),
                Tuple(vec![Wildcard, Bool(true)]),
                "t.cytlus_element_1",
            ),
        ] {
            let arm = arm(pattern, None);
            assert_eq!(
                generator.match_arm_condition(capture, "t", &arm, None, &[]),
                expected
            );
            let root = MatchPath::subject(capture, "t");
            verify_arm_trees(&[(generator.pattern_condition(&arm.pattern, &root), Vec::new())]);
        }
        let pattern = Binding {
            declaration: BINDING,
        };
        for (capture, expected) in [(&owned, "t"), (&observed, "*t")] {
            assert_eq!(
                generator.match_arm_condition(capture, "t", &arm(pattern.clone(), None), None, &[]),
                "1"
            );
            let root = MatchPath::subject(capture, "t");
            let value = generator
                .pattern_binding_value(&pattern, BINDING, &root)
                .unwrap();
            assert_eq!(value.render(), expected);
            verify_arm_trees(&[(None, vec![value])]);
        }
    });
}

#[test]
fn last_arm_binding_uses_the_fallthrough_tag() {
    let read = ResolvedPattern::Binding {
        declaration: BINDING,
    };
    with_generator(|generator| {
        let capture = observed(2);
        let path = MatchPath::subject(&capture, "p");
        let first = variant(2, 1, vec![]);
        let last = variant(2, 0, vec![read]);
        let value = generator
            .pattern_binding_value(&last, BINDING, &path)
            .unwrap();
        assert_eq!(value.render(), payload("p->", 0, 0));
        verify_arm_trees(&[
            (generator.pattern_condition(&first, &path), Vec::new()),
            (generator.pattern_condition(&last, &path), vec![value]),
        ]);
    });
}

#[test]
fn pattern_binding_values_extracts_nested_bindings() {
    with_generator(|generator| {
        use ResolvedPattern::{Array, Binding, Struct, Tuple, Variant, Wildcard};
        let b1 = Span { start: 10, end: 11 };
        let b2 = Span { start: 20, end: 21 };
        let bindings = vec![
            ResolvedBinding {
                declaration: b1,
                ty: int_type(IntWidth::W32, true),
            },
            ResolvedBinding {
                declaration: b2,
                ty: int_type(IntWidth::W32, true),
            },
        ];

        // 1. Nested tuple: (b1, (b2, _))
        let tuple_pat = Tuple(vec![
            Binding { declaration: b1 },
            Tuple(vec![Binding { declaration: b2 }, Wildcard]),
        ]);
        let tuple_assignments = generator.pattern_binding_values(&tuple_pat, &bindings, "root");
        let m0 = generator.names.tuple_member(0);
        let m1 = generator.names.tuple_member(1);
        assert_eq!(tuple_assignments.len(), 2);
        assert_eq!(tuple_assignments[0], format!("root.{m0}"));
        assert_eq!(tuple_assignments[1], format!("root.{m1}.{m0}"));

        // 2. Struct: Point { x: b1, y: b2 } (StructId(0))
        let struct_pat = Struct {
            id: StructId(0),
            fields: vec![Binding { declaration: b1 }, Binding { declaration: b2 }],
        };
        let struct_assignments = generator.pattern_binding_values(&struct_pat, &bindings, "pt");
        assert_eq!(struct_assignments.len(), 2);
        assert_eq!(struct_assignments[0], "pt.x");
        assert_eq!(struct_assignments[1], "pt.y");

        // 3. Array: [b1, .., b2]
        let arr_pat = Array(vec![
            (0, Binding { declaration: b1 }),
            (4, Binding { declaration: b2 }),
        ]);
        let arr_assignments = generator.pattern_binding_values(&arr_pat, &bindings, "arr");
        let items = generator.names.array_items();
        assert_eq!(arr_assignments.len(), 2);
        assert_eq!(arr_assignments[0], format!("arr.{items}[0]"));
        assert_eq!(arr_assignments[1], format!("arr.{items}[4]"));

        // 4. Single-variant enum: Single::Wrap(b1) (EnumId(3), VariantId(0))
        let single_binding = vec![ResolvedBinding {
            declaration: b1,
            ty: int_type(IntWidth::W32, true),
        }];
        let enum_pat = Variant {
            enum_id: EnumId(3),
            variant: VariantId(0),
            payload: vec![Binding { declaration: b1 }],
        };
        let enum_assignments = generator.pattern_binding_values(&enum_pat, &single_binding, "en");
        assert_eq!(enum_assignments.len(), 1);
        assert_eq!(
            enum_assignments[0],
            "en.cytlus_payload.cytlus_variant_0.cytlus_field_0"
        );
    });
}
