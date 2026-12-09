use super::{
    CTempType, NamePosition, NameRegistry, binary_temp_sites, legacy_temp_key,
    planned_body_temp_sites, temp_type_for,
};
use crate::reachability::KeepSet;
use crate::types::{BodyId, BodyOwner, ResolvedType};
use crate::validated::ValidatedProgram;

pub(crate) struct ClosureSignatureNames {
    pub signature: ResolvedType,
    pub ty: String,
    pub call: String,
    pub env: String,
}

pub(crate) struct ClosureEnvironmentNames {
    pub ty: String,
    pub storage: String,
    pub fields: Vec<String>,
}

pub(crate) struct ClosureBodyNames {
    pub body: BodyId,
    pub helper: String,
    pub env_parameter: String,
    pub environment: Option<ClosureEnvironmentNames>,
    pub temps: Vec<(String, CTempType)>,
    pub temp_sites: Vec<(crate::types::TempKey, String)>,
    pub return_name: String,
}

#[derive(Default)]
pub(crate) struct ClosureNames {
    pub signatures: Vec<ClosureSignatureNames>,
    pub bodies: Vec<ClosureBodyNames>,
}

impl ClosureNames {
    pub(super) fn build(
        validated: &ValidatedProgram<'_>,
        keep: &KeepSet,
        registry: &mut NameRegistry,
    ) -> Self {
        let mut names = Self::default();
        for (id, _) in validated.defined_functions() {
            if !keep.keeps_function(id) {
                continue;
            }
            for parameter in &validated.function_signature(id).params {
                names.add_signature(&parameter.ty, registry);
            }
            names.add_body(
                BodyId::Function(BodyOwner::Concrete(id)),
                validated,
                keep,
                registry,
            );
        }
        names
    }

    fn add_signature(&mut self, signature: &ResolvedType, registry: &mut NameRegistry) {
        if !matches!(signature, ResolvedType::Function { .. })
            || self
                .signatures
                .iter()
                .any(|names| names.signature == *signature)
        {
            return;
        }
        self.signatures.push(ClosureSignatureNames {
            signature: signature.clone(),
            ty: registry.allocate(
                &format!("cytlus_callable_{}", self.signatures.len()),
                NamePosition::FileScope,
            ),
            call: registry.allocate("cytlus_call", NamePosition::Member),
            env: registry.allocate("cytlus_env", NamePosition::Member),
        });
    }

    fn add_body(
        &mut self,
        body: BodyId,
        validated: &ValidatedProgram<'_>,
        keep: &KeepSet,
        registry: &mut NameRegistry,
    ) {
        let facts = validated
            .body_analysis(body)
            .expect("validated body exists");
        for &(site, child) in &facts.children {
            if !keep.keeps_body(child) {
                continue;
            }
            let creation = validated
                .closure_creation_at(body, site)
                .expect("kept literal has a creation plan");
            self.add_signature(&creation.signature, registry);
            let index = self.bodies.len();
            let model = validated
                .body_semantics(child)
                .expect("literal has semantics");
            let mut temp_types = Vec::new();
            temp_types.extend(
                binary_temp_sites(model)
                    .map(|(site, ty)| (legacy_temp_key(site), CTempType::Value(ty))),
            );
            temp_types.extend(
                planned_body_temp_sites(model)
                    .into_iter()
                    .map(|(_, (site, ty))| (legacy_temp_key(site), ty)),
            );
            temp_types.extend(
                model
                    .evaluation_temp_requests()
                    .iter()
                    .map(|request| (request.key, temp_type_for(request))),
            );
            let mut temps = Vec::new();
            let mut temp_sites = Vec::new();
            for (key, ty) in temp_types {
                assert!(
                    !temp_sites.iter().any(|(existing, _)| *existing == key),
                    "literal temporary has one writer"
                );
                let name = registry.allocate(
                    &format!("cytlus_closure_temp_{index}_{}", temps.len()),
                    NamePosition::BlockScope,
                );
                temp_sites.push((key, name.clone()));
                temps.push((name, ty));
            }
            let environment = (!creation.captures.is_empty()).then(|| ClosureEnvironmentNames {
                ty: registry.allocate(
                    &format!("cytlus_closure_env_{index}"),
                    NamePosition::FileScope,
                ),
                storage: registry.allocate(
                    &format!("cytlus_closure_storage_{index}"),
                    NamePosition::BlockScope,
                ),
                fields: (0..creation.captures.len())
                    .map(|index| {
                        registry.allocate(&format!("cytlus_capture_{index}"), NamePosition::Member)
                    })
                    .collect(),
            });
            self.bodies.push(ClosureBodyNames {
                body: child,
                helper: registry
                    .allocate(&format!("cytlus_closure_{index}"), NamePosition::FileScope),
                env_parameter: registry.allocate("cytlus_environment", NamePosition::BlockScope),
                environment,
                temps,
                temp_sites,
                return_name: registry.allocate("cytlus_closure_return", NamePosition::BlockScope),
            });
            self.add_body(child, validated, keep, registry);
        }
    }

    pub fn signature(&self, signature: &ResolvedType) -> &ClosureSignatureNames {
        self.signatures
            .iter()
            .find(|names| names.signature == *signature)
            .expect("kept callable signature has C names")
    }

    pub fn body(&self, body: BodyId) -> &ClosureBodyNames {
        self.bodies
            .iter()
            .find(|names| names.body == body)
            .expect("kept literal has C names")
    }
}
