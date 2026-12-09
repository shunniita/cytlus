//! 名前付き型の値包含関係を表すグラフ、その循環検査、安定した出力順の決定です。

use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::{
    EnumId, EnumSchema, NamedTypeId, ResolvedType, StructId, StructSchema, TypeDefinition,
};
use std::collections::BTreeSet;

const INFINITE_SIZE_CYCLE_MESSAGE: &str =
    "recursive value containment gives this structure an infinite size";

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct DependencyEdge {
    container: usize,
    origin_span: Span,
}

/// 値として含まれる側から、包含する側へ向かう依存グラフです。
///
/// この表現から循環を診断し、循環がなければソース出現順でtie-breakした安定した
/// topological orderを決めます。
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StructGraph {
    edges: Vec<Vec<DependencyEdge>>,
    nodes: Vec<NamedTypeId>,
    source_order: Vec<usize>,
}

/// structとenumの値包含関係を検査し、C定義を出力できる安定順序を返します。
///
/// 循環があれば位置付き診断だけを返し、途中までの順序は公開しません。
pub(crate) fn build(
    schemas: &[StructSchema],
    enums: &[EnumSchema],
) -> Result<Vec<NamedTypeId>, Vec<Diagnostic>> {
    build_with_cycles(schemas, enums).map_err(|cycles| {
        cycles
            .into_iter()
            .map(|(_, diagnostic)| diagnostic)
            .collect()
    })
}

pub(crate) fn build_with_cycles(
    schemas: &[StructSchema],
    enums: &[EnumSchema],
) -> Result<Vec<NamedTypeId>, Vec<(NamedTypeId, Diagnostic)>> {
    let graph = StructGraph::from_schemas(schemas, enums);
    let diagnostics = graph.cycles();
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }

    Ok(graph.stable_topological_order())
}

/// struct・enumと集約型wrapperを、Cが完全型を要求する順に並べます。
///
/// `type_order`は[`build`]が返した順序、`local_types`は呼出し側が宣言span順に
/// 整列した型でなければなりません。fieldとpayloadの集約型wrapperは包含する型の直前へ、
/// localだけが要求するwrapperは全宣言型の後へ置きます。
pub(crate) fn definition_order<'t>(
    schemas: &[StructSchema],
    enums: &[EnumSchema],
    type_order: &[NamedTypeId],
    local_types: impl IntoIterator<Item = &'t ResolvedType>,
) -> Vec<TypeDefinition> {
    let mut definitions = Vec::new();

    for &id in type_order {
        match id {
            NamedTypeId::Struct(id) => {
                for field in &schemas[id.0].fields {
                    append_aggregate_definitions(&field.ty, &mut definitions);
                }
                definitions.push(TypeDefinition::Struct(id));
            }
            NamedTypeId::Enum(id) => {
                for variant in &enums[id.0].variants {
                    for payload in &variant.payload {
                        append_aggregate_definitions(&payload.ty, &mut definitions);
                    }
                }
                definitions.push(TypeDefinition::Enum(id));
            }
        }
    }

    for ty in local_types {
        append_aggregate_definitions(ty, &mut definitions);
    }

    definitions
}

pub(crate) fn append_aggregate_definitions(
    ty: &ResolvedType,
    definitions: &mut Vec<TypeDefinition>,
) {
    if let ResolvedType::Function {
        parameters,
        return_type,
    } = ty
    {
        for parameter in parameters {
            append_aggregate_definitions(parameter, definitions);
        }
        append_aggregate_definitions(return_type, definitions);
        return;
    }
    if let ResolvedType::Slice { element, .. } = ty {
        append_aggregate_definitions(element, definitions);
        let definition = TypeDefinition::Slice(ty.clone());
        if !definitions.contains(&definition) {
            definitions.push(definition);
        }
        return;
    }
    if let ResolvedType::Tuple(elements) = ty {
        for element in elements {
            append_aggregate_definitions(element, definitions);
        }
        let definition = TypeDefinition::Tuple(ty.clone());
        if !definitions.contains(&definition) {
            definitions.push(definition);
        }
        return;
    }
    let ResolvedType::Array { element, .. } = ty else {
        return;
    };

    append_aggregate_definitions(element, definitions);
    if definitions
        .iter()
        .any(|definition| matches!(definition, TypeDefinition::Array(existing) if existing == ty))
    {
        return;
    }

    definitions.push(TypeDefinition::Array(ty.clone()));
}

impl StructGraph {
    pub(crate) fn from_schemas(schemas: &[StructSchema], enums: &[EnumSchema]) -> Self {
        let nodes: Vec<_> = (0..schemas.len())
            .map(|i| NamedTypeId::Struct(StructId(i)))
            .chain((0..enums.len()).map(|i| NamedTypeId::Enum(EnumId(i))))
            .collect();
        let mut source_order: Vec<_> = (0..nodes.len()).collect();
        if !enums.is_empty() {
            source_order.sort_by_key(|&i| match nodes[i] {
                NamedTypeId::Struct(id) => schemas[id.0].name_span.start,
                NamedTypeId::Enum(id) => enums[id.0].name_span.start,
            });
        }
        let mut edges = vec![Vec::new(); nodes.len()];
        let mut add = |container, ty: &ResolvedType, origin_span| {
            let Some(contained) = contained_type_id(ty) else {
                return;
            };
            let index = match contained {
                NamedTypeId::Struct(id) => id.0,
                NamedTypeId::Enum(id) => schemas.len() + id.0,
            };
            edges[index].push(DependencyEdge {
                container,
                origin_span,
            });
        };
        for (index, schema) in schemas.iter().enumerate() {
            for field in &schema.fields {
                add(index, &field.ty, field.name_span);
            }
        }
        for (index, schema) in enums.iter().enumerate() {
            for variant in &schema.variants {
                for payload in &variant.payload {
                    add(schemas.len() + index, &payload.ty, payload.span);
                }
            }
        }
        Self {
            edges,
            nodes,
            source_order,
        }
    }

    #[cfg(test)]
    fn detect_cycles(&self) -> Vec<Diagnostic> {
        self.cycles()
            .into_iter()
            .map(|(_, diagnostic)| diagnostic)
            .collect()
    }

    fn cycles(&self) -> Vec<(NamedTypeId, Diagnostic)> {
        let mut states = vec![VisitState::Unvisited; self.edges.len()];
        let mut diagnostics = Vec::new();

        for &node in &self.source_order {
            if states[node] == VisitState::Unvisited {
                self.visit(node, &mut states, &mut diagnostics, &mut Vec::new());
            }
        }

        diagnostics
    }

    fn stable_topological_order(&self) -> Vec<NamedTypeId> {
        let mut indegrees = vec![0usize; self.edges.len()];
        for outgoing in &self.edges {
            for edge in outgoing {
                indegrees[edge.container] += 1;
            }
        }

        let mut ranks = vec![0; self.nodes.len()];
        for (rank, &node) in self.source_order.iter().enumerate() {
            ranks[node] = rank;
        }
        let mut ready: BTreeSet<_> = self
            .source_order
            .iter()
            .enumerate()
            .filter_map(|(rank, &node)| (indegrees[node] == 0).then_some((rank, node)))
            .collect();
        let mut order = Vec::with_capacity(self.edges.len());

        while let Some((_, node)) = ready.pop_first() {
            order.push(self.nodes[node]);
            for edge in &self.edges[node] {
                let indegree = &mut indegrees[edge.container];
                debug_assert!(*indegree > 0, "dependency indegree must not underflow");
                *indegree -= 1;
                if *indegree == 0 {
                    ready.insert((ranks[edge.container], edge.container));
                }
            }
        }

        debug_assert_eq!(
            order.len(),
            self.edges.len(),
            "cycle detection must reject every graph without a complete order"
        );
        order
    }

    fn visit(
        &self,
        node: usize,
        states: &mut [VisitState],
        diagnostics: &mut Vec<(NamedTypeId, Diagnostic)>,
        active_edges: &mut Vec<DependencyEdge>,
    ) {
        states[node] = VisitState::Visiting;

        for edge in &self.edges[node] {
            match states[edge.container] {
                VisitState::Unvisited => {
                    active_edges.push(*edge);
                    self.visit(edge.container, states, diagnostics, active_edges);
                    active_edges.pop();
                }
                VisitState::Visiting => {
                    // 純struct循環の既存位置を保ち、enumを含む閉路だけpayload型を指す。
                    let payload = std::iter::once(edge)
                        .chain(
                            active_edges
                                .iter()
                                .rev()
                                .take_while(|active| active.container != edge.container),
                        )
                        .find(|active| {
                            matches!(self.nodes[active.container], NamedTypeId::Enum(_))
                        });
                    let cause = payload.unwrap_or(edge);
                    diagnostics.push((
                        self.nodes[cause.container],
                        Diagnostic::new(INFINITE_SIZE_CYCLE_MESSAGE, cause.origin_span),
                    ));
                }
                VisitState::Visited => {}
            }
        }

        states[node] = VisitState::Visited;
    }

    #[cfg(test)]
    fn containers_of(&self, contained: StructId) -> Vec<StructId> {
        self.edges[contained.0]
            .iter()
            .map(|edge| match self.nodes[edge.container] {
                NamedTypeId::Struct(id) => id,
                NamedTypeId::Enum(_) => panic!("expected struct"),
            })
            .collect()
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum VisitState {
    Unvisited,
    Visiting,
    Visited,
}

fn contained_type_id(ty: &ResolvedType) -> Option<NamedTypeId> {
    match ty {
        ResolvedType::Struct(id) => Some(NamedTypeId::Struct(*id)),
        ResolvedType::Enum(id) => Some(NamedTypeId::Enum(*id)),
        ResolvedType::Array { element, .. } => contained_type_id(element),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_elements_require_complete_aggregate_definitions() {
        let element = ResolvedType::Array {
            element: Box::new(ResolvedType::Tuple(vec![
                ResolvedType::Str,
                ResolvedType::Bool,
            ])),
            length: 2,
        };
        let slice = ResolvedType::Slice {
            element: Box::new(element.clone()),
            access: crate::types::ReferenceAccess::Shared,
        };
        let mut definitions = Vec::new();
        append_aggregate_definitions(&slice, &mut definitions);
        assert!(definitions.contains(&TypeDefinition::Array(element)));
        assert!(matches!(
            definitions.first(),
            Some(TypeDefinition::Tuple(_))
        ));
    }

    fn build_structs(schemas: &[StructSchema]) -> Result<Vec<StructId>, Vec<Diagnostic>> {
        build(schemas, &[]).map(|order| {
            order
                .into_iter()
                .map(|id| match id {
                    NamedTypeId::Struct(id) => id,
                    NamedTypeId::Enum(_) => panic!("unexpected enum"),
                })
                .collect()
        })
    }

    fn struct_definition_order<'a>(
        schemas: &[StructSchema],
        order: &[StructId],
        local: impl IntoIterator<Item = &'a ResolvedType>,
    ) -> Vec<TypeDefinition> {
        definition_order(
            schemas,
            &[],
            &order
                .iter()
                .copied()
                .map(NamedTypeId::Struct)
                .collect::<Vec<_>>(),
            local,
        )
    }
    use crate::diagnostic::Span;
    use crate::types::{ResolvedStructField, ResolvedType, StructId, StructSchema, TypeDefinition};

    fn span(start: usize, end: usize) -> Span {
        Span::new(start, end)
    }

    fn field(name: &str, name_span: Span, ty: ResolvedType) -> ResolvedStructField {
        ResolvedStructField {
            name: name.to_string(),
            name_span,
            ty,
        }
    }

    fn schema(name: &str, name_span: Span, fields: Vec<ResolvedStructField>) -> StructSchema {
        StructSchema {
            name: name.to_string(),
            name_span,
            fields,
        }
    }

    fn array(element: ResolvedType) -> ResolvedType {
        ResolvedType::Array {
            element: Box::new(element),
            length: 2,
        }
    }

    fn sized_array(element: ResolvedType, length: u64) -> ResolvedType {
        ResolvedType::Array {
            element: Box::new(element),
            length,
        }
    }

    #[test]
    fn dependency_edges_run_from_contained_to_container() {
        let schemas = vec![
            schema(
                "Container",
                span(0, 9),
                vec![field(
                    "value",
                    span(12, 17),
                    ResolvedType::Struct(StructId(1)),
                )],
            ),
            schema("Contained", span(20, 29), vec![]),
        ];

        let graph = StructGraph::from_schemas(&schemas, &[]);

        assert_eq!(graph.containers_of(StructId(1)), &[StructId(0)]);
        assert!(graph.containers_of(StructId(0)).is_empty());
    }

    #[test]
    fn direct_value_cycle_reports_the_recursive_field_span() {
        let recursive_span = span(12, 16);
        let schemas = vec![schema(
            "Node",
            span(0, 4),
            vec![field(
                "next",
                recursive_span,
                ResolvedType::Struct(StructId(0)),
            )],
        )];

        let diagnostics = StructGraph::from_schemas(&schemas, &[]).detect_cycles();

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, recursive_span);
        assert!(diagnostics[0].message.contains("infinite size"));
    }

    #[test]
    fn indirect_value_cycle_reports_the_field_that_closes_the_cycle() {
        let closing_span = span(12, 13);
        let schemas = vec![
            schema(
                "A",
                span(0, 1),
                vec![field("b", closing_span, ResolvedType::Struct(StructId(1)))],
            ),
            schema(
                "B",
                span(20, 21),
                vec![field("a", span(32, 33), ResolvedType::Struct(StructId(0)))],
            ),
        ];

        let diagnostics = StructGraph::from_schemas(&schemas, &[]).detect_cycles();

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, closing_span);
    }

    #[test]
    fn nested_array_value_cycle_reports_the_recursive_field_span() {
        let recursive_span = span(12, 17);
        let schemas = vec![schema(
            "Grid",
            span(0, 4),
            vec![field(
                "cells",
                recursive_span,
                array(array(ResolvedType::Struct(StructId(0)))),
            )],
        )];

        let diagnostics = StructGraph::from_schemas(&schemas, &[]).detect_cycles();

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, recursive_span);
    }

    #[test]
    fn independent_cycles_each_report_a_diagnostic() {
        let first_span = span(12, 17);
        let second_span = span(42, 47);
        let schemas = vec![
            schema(
                "First",
                span(0, 5),
                vec![field(
                    "first",
                    first_span,
                    ResolvedType::Struct(StructId(0)),
                )],
            ),
            schema(
                "Second",
                span(30, 36),
                vec![field(
                    "second",
                    second_span,
                    ResolvedType::Struct(StructId(1)),
                )],
            ),
        ];

        let diagnostics = StructGraph::from_schemas(&schemas, &[]).detect_cycles();

        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.span)
                .collect::<Vec<_>>(),
            vec![first_span, second_span]
        );
    }

    #[test]
    fn unknown_field_adds_neither_an_edge_nor_a_diagnostic() {
        let schemas = vec![
            schema(
                "Container",
                span(0, 9),
                vec![field(
                    "unknown",
                    span(12, 19),
                    array(array(ResolvedType::Unknown)),
                )],
            ),
            schema("Other", span(30, 35), vec![]),
        ];

        let graph = StructGraph::from_schemas(&schemas, &[]);

        assert!(graph.containers_of(StructId(0)).is_empty());
        assert!(graph.containers_of(StructId(1)).is_empty());
        assert!(graph.detect_cycles().is_empty());
    }

    #[test]
    fn build_orders_contained_before_container_with_source_order_ties() {
        let schemas = vec![
            schema(
                "Container",
                span(0, 9),
                vec![
                    field("first", span(12, 17), ResolvedType::Struct(StructId(1))),
                    field("second", span(18, 24), ResolvedType::Struct(StructId(1))),
                ],
            ),
            schema("Contained", span(20, 29), vec![]),
            schema("Independent", span(30, 41), vec![]),
        ];

        let order = build_structs(&schemas).expect("the dependency graph is acyclic");

        assert_eq!(order, vec![StructId(1), StructId(0), StructId(2)]);
        assert_eq!(
            order
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>(),
            [StructId(0), StructId(1), StructId(2)]
                .into_iter()
                .collect()
        );
    }

    #[test]
    fn build_keeps_unknown_fields_as_source_order_nodes() {
        let schemas = vec![
            schema(
                "UnknownContainer",
                span(0, 16),
                vec![field("unknown", span(18, 25), array(ResolvedType::Unknown))],
            ),
            schema("Independent", span(30, 41), vec![]),
        ];

        assert_eq!(
            build_structs(&schemas).expect("unknown fields do not make dependency edges"),
            vec![StructId(0), StructId(1)]
        );
    }

    #[test]
    fn build_returns_cycle_diagnostics_instead_of_a_partial_order() {
        let recursive_span = span(12, 16);
        let schemas = vec![schema(
            "Node",
            span(0, 4),
            vec![field(
                "next",
                recursive_span,
                ResolvedType::Struct(StructId(0)),
            )],
        )];

        let diagnostics =
            build_structs(&schemas).expect_err("a cyclic graph has no emission order");

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].span, recursive_span);
    }

    #[test]
    fn definition_order_interleaves_field_wrappers_with_their_struct_dependencies() {
        let leaf = ResolvedType::Struct(StructId(2));
        let leaf_row = sized_array(leaf.clone(), 3);
        let leaf_grid = sized_array(leaf_row.clone(), 4);
        let middle = ResolvedType::Struct(StructId(1));
        let middle_pair = sized_array(middle, 2);
        let schemas = vec![
            schema(
                "Outer",
                span(0, 5),
                vec![field("items", span(8, 13), middle_pair.clone())],
            ),
            schema(
                "Middle",
                span(20, 26),
                vec![field("grid", span(29, 33), leaf_grid.clone())],
            ),
            schema("Leaf", span(40, 44), vec![]),
        ];
        let struct_order = build_structs(&schemas).expect("the dependency graph is acyclic");

        let definitions = struct_definition_order(&schemas, &struct_order, std::iter::empty());

        assert_eq!(
            definitions,
            vec![
                TypeDefinition::Struct(StructId(2)),
                TypeDefinition::Array(leaf_row),
                TypeDefinition::Array(leaf_grid),
                TypeDefinition::Struct(StructId(1)),
                TypeDefinition::Array(middle_pair),
                TypeDefinition::Struct(StructId(0)),
            ]
        );
    }

    #[test]
    fn definition_order_appends_local_wrappers_in_input_order_and_deduplicates_arrays() {
        let shared = sized_array(ResolvedType::Struct(StructId(1)), 2);
        let local_inner = sized_array(ResolvedType::Bool, 3);
        let local_outer = sized_array(local_inner.clone(), 4);
        let later_local = sized_array(
            ResolvedType::Int {
                width: crate::types::IntWidth::W32,
                signed: true,
            },
            5,
        );
        let schemas = vec![
            schema(
                "Container",
                span(0, 9),
                vec![field("points", span(12, 18), shared.clone())],
            ),
            schema("Point", span(30, 35), vec![]),
        ];
        let struct_order = build_structs(&schemas).expect("the dependency graph is acyclic");
        let locals = vec![local_outer.clone(), shared.clone(), later_local.clone()];

        let first = struct_definition_order(&schemas, &struct_order, &locals);
        let second = struct_definition_order(&schemas, &struct_order, &locals);

        assert_eq!(
            first,
            vec![
                TypeDefinition::Struct(StructId(1)),
                TypeDefinition::Array(shared),
                TypeDefinition::Struct(StructId(0)),
                TypeDefinition::Array(local_inner),
                TypeDefinition::Array(local_outer),
                TypeDefinition::Array(later_local),
            ]
        );
        assert_eq!(first, second);
    }
}
