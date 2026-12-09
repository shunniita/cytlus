use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub(crate) nodes: usize,
    pub(crate) root_steps: usize,
    pub(crate) compile_steps: usize,
    pub(crate) frames: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            nodes: 1_000_000,
            root_steps: 1_000_000,
            compile_steps: 10_000_000,
            frames: 4_096,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Budget {
    pub(crate) limits: Limits,
    pub(super) nodes: usize,
    pub(super) steps: usize,
}

impl Budget {
    pub(crate) fn node(&mut self) -> bool {
        if self.nodes >= self.limits.nodes {
            return false;
        }
        self.nodes += 1;
        true
    }

    pub(crate) fn step(&mut self, root_steps: &mut usize) -> bool {
        if self.steps >= self.limits.compile_steps || *root_steps >= self.limits.root_steps {
            return false;
        }
        self.steps += 1;
        *root_steps += 1;
        true
    }
}

pub(super) fn report_limit(
    diagnostics: &mut Vec<Diagnostic>,
    kind: &str,
    current: Span,
    root: Span,
) {
    diagnostics.push(Diagnostic::new(
        format!("constant evaluation {kind} limit exceeded"),
        current,
    ));
    if root != current {
        diagnostics.push(Diagnostic::new("constant evaluation requested here", root));
    }
}
