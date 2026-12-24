use super::*;
use crate::ast::{Statement, TextSource};
use crate::types::StringSubstring;

impl ValidatedProgram<'_> {
    pub(crate) fn string_substring(&self, body: BodyId, site: Span) -> Option<StringSubstring> {
        self.body_analysis(body)?
            .string_substrings
            .iter()
            .find_map(|&(span, plan)| (span == site).then_some(plan))
    }

    pub(super) fn check_string_substrings(&self) {
        let mut recorded = HashMap::new();
        for (body, facts) in self.semantic.concrete_bodies() {
            for &(site, plan) in &facts.string_substrings {
                assert!(
                    recorded.insert((body, site), plan).is_none(),
                    "internal error: duplicate owned string substring plan"
                );
            }
        }
        let Some(owned) = self.owned_string_type().map(ResolvedType::Struct) else {
            assert!(
                recorded.is_empty(),
                "internal error: owned string substring has no bundled type"
            );
            return;
        };
        let mut planned = HashMap::new();
        for (body, facts) in self.semantic.concrete_bodies() {
            for statement in crate::semantic::body_text_borrows(self.body_ast(body).1) {
                let Statement::BorrowText {
                    name,
                    source: TextSource::Substring { place, start, end },
                    ..
                } = statement
                else {
                    continue;
                };
                let types: Vec<_> = facts
                    .expression_types
                    .iter()
                    .filter(|(span, _)| *span == place.span())
                    .map(|(_, ty)| ty)
                    .collect();
                let site = name.token.span;
                if !types.contains(&&owned) && !recorded.contains_key(&(body, site)) {
                    continue;
                }
                assert!(
                    !types.is_empty() && types.iter().all(|ty| **ty == owned),
                    "internal error: inconsistent owned string substring base type"
                );
                for endpoint in [start, end] {
                    let types: Vec<_> = facts
                        .expression_types
                        .iter()
                        .filter(|(span, _)| *span == endpoint.span())
                        .map(|(_, ty)| ty)
                        .collect();
                    assert!(
                        !types.is_empty()
                            && types.iter().all(|ty| **ty
                                == ResolvedType::Int {
                                    width: crate::types::IntWidth::W64,
                                    signed: true
                                }),
                        "internal error: inconsistent owned string substring endpoint type"
                    );
                }
                assert!(
                    facts.takes_substring,
                    "internal error: missing substring runtime plan"
                );
                assert_eq!(
                    self.body_semantics(body).unwrap().resolved_type_at(site),
                    &ResolvedType::StrView,
                    "internal error: inconsistent owned string substring binding type"
                );
                let plan = StringSubstring {
                    base: place.span(),
                    start: start.span(),
                    end: end.span(),
                };
                assert!(
                    planned.insert((body, site), plan).is_none(),
                    "internal error: duplicate owned string substring expression"
                );
            }
        }
        assert_eq!(
            recorded, planned,
            "internal error: inconsistent owned string substring plans"
        );
    }
}
