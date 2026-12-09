use super::{NamedTypeDeclId, SymbolicType, TypeDeclarations};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy)]
struct Edge {
    target: usize,
    growing: bool,
}

#[derive(Debug, Default)]
pub(super) struct ExpansionGrowth {
    growing: HashSet<NamedTypeDeclId>,
}

impl ExpansionGrowth {
    pub(super) fn build(declarations: &TypeDeclarations<'_>) -> Self {
        let mut offsets = HashMap::new();
        let mut owners = Vec::new();
        for declaration in &declarations.declarations {
            offsets.insert(declaration.id, owners.len());
            owners.extend(std::iter::repeat_n(
                declaration.id,
                declaration.parameters.len(),
            ));
        }
        let mut edges = vec![Vec::new(); owners.len()];
        for declaration in &declarations.declarations {
            if let Some(types) = &declaration.types {
                for ty in types {
                    collect_applications(ty, offsets[&declaration.id], &offsets, &mut edges);
                }
            }
        }
        let components = strongly_connected_components(&edges);
        let mut growing_components = HashSet::new();
        for (source, targets) in edges.iter().enumerate() {
            for edge in targets {
                if edge.growing && components[source] == components[edge.target] {
                    growing_components.insert(components[source]);
                }
            }
        }
        Self {
            growing: owners
                .into_iter()
                .enumerate()
                .filter_map(|(node, owner)| {
                    growing_components
                        .contains(&components[node])
                        .then_some(owner)
                })
                .collect(),
        }
    }

    pub(super) fn rejects(&self, declaration: NamedTypeDeclId) -> bool {
        self.growing.contains(&declaration)
    }
}

fn collect_applications(
    ty: &SymbolicType,
    source_offset: usize,
    offsets: &HashMap<NamedTypeDeclId, usize>,
    edges: &mut [Vec<Edge>],
) {
    match ty {
        SymbolicType::Apply {
            declaration,
            arguments,
            ..
        } => {
            for (index, argument) in arguments.iter().enumerate() {
                collect_parameters(
                    argument,
                    source_offset,
                    offsets[declaration] + index,
                    false,
                    edges,
                );
                collect_applications(argument, source_offset, offsets, edges);
            }
        }
        SymbolicType::Tuple { elements, .. } => {
            for element in elements {
                collect_applications(element, source_offset, offsets, edges);
            }
        }
        SymbolicType::Array { element, .. } | SymbolicType::Slice { element, .. } => {
            collect_applications(element, source_offset, offsets, edges)
        }
        SymbolicType::Function { .. } | SymbolicType::Parameter(_) | SymbolicType::Primitive(_) => {
        }
    }
}

fn collect_parameters(
    ty: &SymbolicType,
    source_offset: usize,
    target: usize,
    growing: bool,
    edges: &mut [Vec<Edge>],
) {
    match ty {
        SymbolicType::Parameter(index) => {
            edges[source_offset + index].push(Edge { target, growing })
        }
        SymbolicType::Apply { arguments, .. } => {
            for argument in arguments {
                collect_parameters(argument, source_offset, target, true, edges);
            }
        }
        SymbolicType::Tuple { elements, .. } => {
            for element in elements {
                collect_parameters(element, source_offset, target, true, edges);
            }
        }
        SymbolicType::Array { element, .. } | SymbolicType::Slice { element, .. } => {
            collect_parameters(element, source_offset, target, true, edges)
        }
        SymbolicType::Function { .. } | SymbolicType::Primitive(_) => {}
    }
}

fn strongly_connected_components(edges: &[Vec<Edge>]) -> Vec<usize> {
    let mut seen = vec![false; edges.len()];
    let mut order = Vec::with_capacity(edges.len());
    for root in 0..edges.len() {
        let mut pending = vec![(root, false)];
        while let Some((node, finished)) = pending.pop() {
            if finished {
                order.push(node);
            } else if !seen[node] {
                seen[node] = true;
                pending.push((node, true));
                for edge in edges[node].iter().rev() {
                    if !seen[edge.target] {
                        pending.push((edge.target, false));
                    }
                }
            }
        }
    }
    let mut reverse = vec![Vec::new(); edges.len()];
    for (source, targets) in edges.iter().enumerate() {
        for edge in targets {
            reverse[edge.target].push(source);
        }
    }
    let mut components = vec![usize::MAX; edges.len()];
    let mut component = 0;
    for root in order.into_iter().rev() {
        if components[root] != usize::MAX {
            continue;
        }
        components[root] = component;
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            for &source in &reverse[node] {
                if components[source] == usize::MAX {
                    components[source] = component;
                    pending.push(source);
                }
            }
        }
        component += 1;
    }
    components
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Span;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    #[test]
    fn requested_growth_and_finite_parameter_flows_are_distinct() {
        let cases = [
            ("struct H<T> { value: T }", "H", false),
            (
                "struct A<T> { value: B<A<i32>> } struct B<U> { value: i32 }",
                "A",
                false,
            ),
            (
                "struct A<T> { value: B<A<T>> } struct B<U> { value: i32 }",
                "A",
                false,
            ),
            (
                "struct P<T, U> { value: Ph<P<U, T>> } struct Ph<V> { value: i32 }",
                "P",
                false,
            ),
            ("struct P<T, U> { value: P<U, i32> }", "P", false),
            ("struct G<T> { value: G<[T; 1]> }", "G", true),
            (
                "struct A<T> { value: B<[T; 1]> } struct B<U> { value: A<U> }",
                "A",
                true,
            ),
            (
                "struct P<T, U> { value: Ph<P<U, [T; 1]>> } struct Ph<V> { value: i32 }",
                "P",
                true,
            ),
            ("struct A<T> { value: A<T> }", "A", false),
            (
                "struct H<T> { value: T } struct G<U> { value: G<[U; 1]> }",
                "H",
                false,
            ),
            (
                "struct A<T> { value: B<[T; 1]> } struct B<U> { value: A<i32> }",
                "A",
                false,
            ),
            (
                "enum A<T> { Item(B<[T; 1]>) } struct B<U> { value: A<U> }",
                "A",
                true,
            ),
        ];
        for (source, request, rejected) in cases {
            let mut parser = Parser::new(Lexer::new(source.into()));
            let program = parser.parse_program();
            assert!(parser.diagnostics.is_empty(), "{:?}", parser.diagnostics);
            let mut diagnostics = Vec::new();
            let declarations = super::super::collect(&program, &mut diagnostics);
            assert!(diagnostics.is_empty(), "{source}: {diagnostics:?}");
            let id = declarations
                .declarations
                .iter()
                .find(|d| d.name.value == request)
                .unwrap()
                .id;
            let allowed =
                declarations.check_expansion_request(id, Span::new(1000, 1001), &mut diagnostics);
            assert_eq!(allowed, !rejected, "{source}");
            assert_eq!(diagnostics.len(), usize::from(rejected));
            if rejected {
                assert_eq!(diagnostics[0].span, Span::new(1000, 1001));
            }
        }
    }

    #[test]
    fn scc_matches_independent_reachability_for_all_three_node_graphs() {
        for mask in 0..512 {
            let mut edges = vec![Vec::new(); 3];
            let mut reachable = [[false; 3]; 3];
            for source in 0..3 {
                reachable[source][source] = true;
                for (target, cell) in reachable[source].iter_mut().enumerate() {
                    if mask & (1 << (source * 3 + target)) != 0 {
                        edges[source].push(Edge {
                            target,
                            growing: false,
                        });
                        *cell = true;
                    }
                }
            }
            for middle in 0..3 {
                for source in 0..3 {
                    for target in 0..3 {
                        reachable[source][target] |=
                            reachable[source][middle] && reachable[middle][target];
                    }
                }
            }
            let components = strongly_connected_components(&edges);
            for source in 0..3 {
                for target in 0..3 {
                    assert_eq!(
                        components[source] == components[target],
                        reachable[source][target] && reachable[target][source],
                        "mask={mask}, {source}->{target}"
                    );
                }
            }
        }
    }

    #[test]
    fn scc_handles_a_long_flat_cycle_without_call_stack_recursion() {
        let count = 10_000;
        let edges: Vec<_> = (0..count)
            .map(|node| {
                vec![Edge {
                    target: (node + 1) % count,
                    growing: node == 0,
                }]
            })
            .collect();
        let components = strongly_connected_components(&edges);
        assert_eq!(components.len(), count);
        assert!(
            components
                .iter()
                .all(|component| *component == components[0])
        );
    }
}
