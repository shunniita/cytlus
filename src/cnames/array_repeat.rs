use super::{NamePosition, NameRegistry, integer_name};
use crate::semantic::SemanticModel;
use crate::types::{FloatWidth, RepeatFill, ResolvedType};
use crate::validated::ValidatedProgram;

/// 配列の要素を1つの値で埋める補助関数の名前です。使うプログラムでだけ割り当てます。
#[derive(Debug)]
pub(crate) struct RepeatNames {
    /// 要素型ごとの関数名
    functions: Vec<(ResolvedType, String)>,
    pub(crate) items: String,
    pub(crate) count: String,
    pub(crate) value: String,
    pub(crate) index: String,
}

impl RepeatNames {
    pub(super) fn allocate(
        validated: &ValidatedProgram<'_>,
        registry: &mut NameRegistry,
    ) -> Option<Self> {
        let mut functions: Vec<(ResolvedType, String)> = Vec::new();
        let mut unnamed = 0;
        for (_, plan) in validated
            .emission_body_models()
            .flat_map(SemanticModel::repeat_literal_sites)
        {
            let element = plan.element();
            if plan.fill == RepeatFill::Zero || functions.iter().any(|(ty, _)| ty == element) {
                continue;
            }
            let base = fixed_name(element).unwrap_or_else(|| {
                unnamed += 1;
                (unnamed - 1).to_string()
            });
            let name = registry.allocate(&format!("cytlus_fill_{base}"), NamePosition::FileScope);
            functions.push((element.clone(), name));
        }
        if functions.is_empty() {
            return None;
        }
        let mut local = |name: &str| {
            registry.allocate(&format!("cytlus_fill_{name}"), NamePosition::BlockScope)
        };
        Some(Self {
            items: local("items"),
            count: local("count"),
            value: local("value"),
            index: local("index"),
            functions,
        })
    }

    pub(crate) fn function(&self, element: &ResolvedType) -> &str {
        self.functions
            .iter()
            .find(|(ty, _)| ty == element)
            .map(|(_, name)| name.as_str())
            .expect("every filled element type has a helper")
    }

    pub(crate) fn functions(&self) -> impl Iterator<Item = (&ResolvedType, &str)> {
        self.functions.iter().map(|(ty, name)| (ty, name.as_str()))
    }
}

/// 利用者が名前を決めない要素型の名前。
fn fixed_name(element: &ResolvedType) -> Option<String> {
    Some(match element {
        ResolvedType::Int { .. } => integer_name(element),
        ResolvedType::CInt(kind) => kind.cytlus_name().to_owned(),
        ResolvedType::Float(FloatWidth::F32) => "f32".to_owned(),
        ResolvedType::Float(FloatWidth::F64) => "f64".to_owned(),
        ResolvedType::Bool => "bool".to_owned(),
        ResolvedType::Char => "char".to_owned(),
        ResolvedType::Str => "str".to_owned(),
        ResolvedType::Unit => "unit".to_owned(),
        _ => return None,
    })
}
