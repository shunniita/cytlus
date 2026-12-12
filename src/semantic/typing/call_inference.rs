use crate::semantic::ResolvedGlobals;
use crate::semantic::generic_types::ConcreteOrigin;
use crate::types::{FloatWidth, FunctionId, IntWidth, ResolvedType};

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Bound,
    Literal,
    ShapeMismatch,
}

enum Literal {
    Integer,
    Float,
}

#[derive(Debug, PartialEq, Eq)]
struct Binding {
    ty: ResolvedType,
    position: usize,
}

#[derive(Debug, PartialEq, Eq)]
enum Decision {
    Undetermined,
    Inferred(ResolvedType),
    Conflict { first: Binding, second: Binding },
}

#[derive(Default)]
struct Bindings {
    first: Option<Binding>,
    conflict: Option<Binding>,
}

impl Bindings {
    fn record(&mut self, ty: &ResolvedType, position: usize) {
        let binding = || Binding {
            ty: ty.clone(),
            position,
        };
        match &self.first {
            None => self.first = Some(binding()),
            Some(first) if first.ty != *ty && self.conflict.is_none() => {
                self.conflict = Some(binding());
            }
            _ => {}
        }
    }

    fn decide(self) -> Decision {
        let Some(first) = self.first else {
            return Decision::Undetermined;
        };
        match self.conflict {
            Some(second) => Decision::Conflict { first, second },
            None => Decision::Inferred(first.ty),
        }
    }
}

#[derive(Default)]
struct ParameterBindings {
    known: Bindings,
    literals: Bindings,
}

struct Inference<'a> {
    callee: FunctionId,
    globals: &'a ResolvedGlobals,
    parameters: Vec<ParameterBindings>,
}

impl<'a> Inference<'a> {
    fn new(callee: FunctionId, globals: &'a ResolvedGlobals) -> Self {
        let parameters = globals
            .function_type_parameters(callee)
            .iter()
            .map(|_| ParameterBindings::default())
            .collect();
        Self {
            callee,
            globals,
            parameters,
        }
    }

    fn parameter_index(&self, ty: &ResolvedType) -> Option<usize> {
        match ty {
            ResolvedType::OpaqueParameter { declaration, index } if *declaration == self.callee => {
                Some(*index)
            }
            _ => None,
        }
    }

    fn unify(
        &mut self,
        parameter: &ResolvedType,
        argument: &ResolvedType,
        position: usize,
    ) -> Outcome {
        // 後続の具体型が合わなければ、先に見つけた結び付きも矛盾も残せない。
        let mut pending = Vec::new();
        if !self.match_types(parameter, argument, &mut pending) {
            return Outcome::ShapeMismatch;
        }
        for (index, ty) in pending {
            self.parameters[index].known.record(ty, position);
        }
        Outcome::Bound
    }

    fn match_types<'b>(
        &self,
        parameter: &ResolvedType,
        argument: &'b ResolvedType,
        pending: &mut Vec<(usize, &'b ResolvedType)>,
    ) -> bool
    where
        'a: 'b,
    {
        if let Some(index) = self.parameter_index(parameter) {
            pending.push((index, argument));
            return true;
        }
        if let (ResolvedType::Array { element: p, .. }, ResolvedType::Array { element: a, .. }) =
            (parameter, argument)
        {
            // 配列の長さを本番の検査に委ねるのは、要素から型引数を推論するときだけ。
            let before = pending.len();
            return self.match_types(p, a, pending)
                && (pending.len() > before || parameter == argument);
        }
        let (Some(p), Some(a)) = (self.origin(parameter), self.origin(argument)) else {
            return parameter == argument;
        };
        p.declaration == a.declaration
            && p.arguments.len() == a.arguments.len()
            && p.arguments
                .iter()
                .zip(&a.arguments)
                .all(|(p, a)| self.match_types(p, a, pending))
    }

    fn origin(&self, ty: &ResolvedType) -> Option<&'a ConcreteOrigin> {
        match ty {
            ResolvedType::Struct(id) => self.globals.struct_origins.get(id.0),
            ResolvedType::Enum(id) => self.globals.enum_origins.get(id.0),
            _ => None,
        }
    }

    fn literal(&mut self, parameter: &ResolvedType, literal: Literal, position: usize) -> Outcome {
        let Some(index) = self.parameter_index(parameter) else {
            return Outcome::ShapeMismatch;
        };
        let default = match literal {
            Literal::Integer => ResolvedType::Int {
                width: IntWidth::W32,
                signed: true,
            },
            Literal::Float => ResolvedType::Float(FloatWidth::F64),
        };
        self.parameters[index].literals.record(&default, position);
        Outcome::Literal
    }

    fn decide(self) -> Vec<Decision> {
        self.parameters
            .into_iter()
            .map(|parameter| match parameter.known.decide() {
                Decision::Undetermined => parameter.literals.decide(),
                known => known,
            })
            .collect()
    }
}
