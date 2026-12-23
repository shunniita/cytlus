use std::collections::{HashMap, VecDeque};

use crate::ast::Program;
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};

use super::index::ConstIndex;
use super::ir::{ConstOp, ConstRoot, TypedConstBody};

pub(super) fn root_span(root: ConstRoot, program: &Program, index: &ConstIndex) -> Span {
    match root {
        ConstRoot::Constant(id) => index.constants[id.0].span,
        ConstRoot::Function(id) => program.functions[id.0].name.token.span,
        ConstRoot::ArrayLength(span) | ConstRoot::Capacity(span) => span,
    }
}

fn root_name<'a>(root: ConstRoot, program: &'a Program, index: &'a ConstIndex) -> &'a str {
    match root {
        ConstRoot::Constant(id) => &index.constants[id.0].name,
        ConstRoot::Function(id) => &program.functions[id.0].name.value,
        ConstRoot::ArrayLength(_) | ConstRoot::Capacity(_) => {
            unreachable!("a length cannot participate in a cycle")
        }
    }
}

pub(super) fn validate(
    program: &Program,
    index: &ConstIndex,
    bodies: &[TypedConstBody],
    mut failures: HashMap<ConstRoot, Span>,
    diagnostics: &mut Vec<Diagnostic>,
) -> HashMap<ConstRoot, Span> {
    let owners: HashMap<_, _> = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| (b.owner, i))
        .collect();
    let mut edges = vec![Vec::new(); bodies.len()];
    let mut reverse = edges.clone();
    let mut invalid: Vec<_> = bodies
        .iter()
        .map(|body| failures.get(&body.owner).copied())
        .collect();
    for (i, body) in bodies.iter().enumerate() {
        let mut references: Vec<_> = body
            .nodes
            .iter()
            .filter_map(|node| {
                let target = match node.op {
                    ConstOp::Constant(id) => ConstRoot::Constant(id),
                    ConstOp::Call { function, .. } => ConstRoot::Function(function),
                    _ => return None,
                };
                Some((node.span, target))
            })
            .collect();
        references.sort_by_key(|(span, _)| (span.start, span.end));
        for (_, target) in references {
            if let Some(&j) = owners.get(&target) {
                edges[i].push(j);
                reverse[j].push(i);
            } else {
                invalid[i].get_or_insert(
                    *failures
                        .get(&target)
                        .expect("missing typed body retains its diagnostic cause"),
                );
            }
        }
    }
    let mut visited = vec![false; bodies.len()];
    let mut finished = Vec::new();
    for start in 0..bodies.len() {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![(start, 0)];
        while let Some((node, next)) = stack.last_mut() {
            if let Some(&child) = edges[*node].get(*next) {
                *next += 1;
                if !visited[child] {
                    visited[child] = true;
                    stack.push((child, 0));
                }
            } else {
                finished.push(*node);
                stack.pop();
            }
        }
    }
    let mut component_ids = vec![usize::MAX; bodies.len()];
    for start in finished.into_iter().rev() {
        if component_ids[start] != usize::MAX {
            continue;
        }
        let mut component = Vec::new();
        let mut stack = vec![start];
        component_ids[start] = start;
        while let Some(node) = stack.pop() {
            component.push(node);
            for &parent in &reverse[node] {
                if component_ids[parent] == usize::MAX {
                    component_ids[parent] = start;
                    stack.push(parent);
                }
            }
        }
        if component.len() == 1 && !edges[start].contains(&start) {
            continue;
        }
        component.sort_unstable();
        let route = cycle_route(&component, start, &component_ids, &edges);
        // 全宣言への経路複製が循環の長さや識別子長に対して二乗のメモリを使わないよう表示を制限する
        let omitted = route.len().saturating_sub(17);
        let mut route = route
            .iter()
            .take(17)
            .map(|&i| root_name(bodies[i].owner, program, index))
            .collect::<Vec<_>>()
            .join(" -> ");
        if let Some((offset, _)) = route.char_indices().nth(2_048) {
            route.truncate(offset);
            route.push_str("...");
        }
        if omitted != 0 {
            route.push_str(&format!(" -> ... ({omitted} more dependency edges)"));
        }
        for i in component {
            let cause = root_span(bodies[i].owner, program, index);
            invalid[i] = Some(cause);
            diagnostics.push(Diagnostic::new(
                format!("cyclic constant dependency: {route}"),
                cause,
            ));
        }
    }
    let mut pending: VecDeque<_> = invalid
        .iter()
        .enumerate()
        .filter_map(|(i, cause)| cause.map(|_| i))
        .collect();
    while let Some(node) = pending.pop_front() {
        for &parent in &reverse[node] {
            if invalid[parent].is_none() {
                invalid[parent] = invalid[node];
                pending.push_back(parent);
            }
        }
    }
    for (body, cause) in bodies.iter().zip(invalid) {
        if let Some(cause) = cause {
            failures.insert(body.owner, cause);
        }
    }
    failures
}

fn cycle_route(component: &[usize], id: usize, ids: &[usize], edges: &[Vec<usize>]) -> Vec<usize> {
    let mut positions = HashMap::new();
    let mut route = Vec::new();
    let mut current = component[0];
    loop {
        if let Some(&offset) = positions.get(&current) {
            let mut cycle = route.split_off(offset);
            cycle.push(current);
            return cycle;
        }
        positions.insert(current, route.len());
        route.push(current);
        current = *edges[current]
            .iter()
            .find(|&&next| ids[next] == id)
            .expect("strongly connected component has an internal edge");
    }
}
