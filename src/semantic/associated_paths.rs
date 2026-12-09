use crate::ast::{ImplId, Import, SourceDeclarationId};
use crate::diagnostic::Diagnostic as ParseDiagnostic;
use crate::parser::associated_paths::{AssociatedPathRecovery, ImplRecoveryHeader};
use crate::trait_paths;

use super::generic_types::NamedTypeDeclId;
use super::type_names::{NameRules, TypeNames};
use super::*;

pub(crate) type SelfPathMatches = HashMap<Span, SourceDeclarationId>;

fn type_names(program: &Program) -> (const_eval::ConstIndex, TypeNames) {
    let constants = const_eval::ConstIndex::collect_name_conflicts(program, &mut Vec::new());
    let rules = if crate::validated::requires_function_instances(program)
        || generic_types::requires_instantiation(program)
    {
        NameRules::Generic
    } else {
        NameRules::Concrete
    };
    let names = TypeNames::collect(program, &constants, rules);
    (constants, names)
}

pub(crate) fn recover_self_paths<'a>(
    program: &Program,
    recovery: impl IntoIterator<Item = (ModuleId, usize, &'a AssociatedPathRecovery)>,
    direct_imports: &HashMap<(ModuleId, Span), ModuleId>,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> SelfPathMatches {
    let recovery: Vec<_> = recovery.into_iter().collect();
    if recovery
        .iter()
        .all(|(_, _, paths)| paths.self_calls.is_empty() && paths.self_trait_diagnostics.is_empty())
    {
        return SelfPathMatches::new();
    }
    let (constants, names) = type_names(program);
    let imports: HashMap<_, _> = program
        .imports
        .iter()
        .filter_map(|import| {
            let span = import.name.token.span;
            direct_imports
                .get(&(import.module, span))
                .map(|&target| ((import.module, import.name.value.as_str()), target))
        })
        .collect();
    let resolve_target = |module, header: &ImplRecoveryHeader| {
        let TypeSyntax::Named {
            module: qualifier,
            name,
            arguments,
            span,
        } = &header.target
        else {
            return None;
        };
        if !arguments.is_empty() || constants.type_impl_headers.ignores(*span) {
            return None;
        }
        let target_module = match qualifier {
            Some(qualifier) if !header.type_impl => *imports.get(&(module, qualifier.as_str()))?,
            Some(_) => return None,
            None => module,
        };
        let &target = names.names.get(&(target_module, name.clone()))?;
        target.type_parameters(program).is_empty().then_some(target)
    };
    let mut targets = HashMap::<(ModuleId, ImplId), NamedTypeDeclId>::new();
    let mut members = HashSet::new();
    for &(module, _, paths) in &recovery {
        for header in &paths.impl_headers {
            if let Some(target) = resolve_target(module, header) {
                targets.insert((module, header.id), target);
            }
        }
        for function in &paths.function_headers {
            if let Some(&target) = targets.get(&(module, function.owner)) {
                members.insert((target, function.name.value.as_str()));
            }
        }
    }
    let mut matches = SelfPathMatches::new();
    let mut matched_diagnostics = HashSet::new();
    let self_traits: HashSet<_> = program
        .traits
        .iter()
        .filter(|definition| definition.name.value == "Self")
        .map(|definition| definition.module)
        .collect();
    for (module, offset, paths) in recovery {
        if self_traits.contains(&module) {
            matched_diagnostics.extend(
                paths
                    .self_trait_diagnostics
                    .iter()
                    .map(|&index| offset + index),
            );
        }
        for call in &paths.self_calls {
            if let Some(&target) = targets.get(&(module, call.owner))
                && members.contains(&(target, call.member.value.as_str()))
            {
                matches.insert(call.close, target.source_id(program));
                matched_diagnostics.insert(offset + call.diagnostic_index);
            }
        }
    }
    let mut index = 0;
    diagnostics.retain(|_| {
        let keep = !matched_diagnostics.contains(&index);
        index += 1;
        keep
    });
    matches
}

pub(crate) fn classify(program: &mut Program, self_paths: &SelfPathMatches) {
    if program
        .impls
        .iter()
        .all(|implementation| implementation.trait_ref.is_some())
    {
        trait_paths::rewrite(program);
        return;
    }
    let (constants, names) = type_names(program);
    let registrations =
        traits::TypeImplFunctions::collect(program, &constants.type_impl_headers, &names.names);
    let paths = TypePaths::collect(program, names, &registrations, self_paths);
    let lengths = const_eval::uses::collect(program, &constants.type_impl_headers);
    trait_paths::rewrite_paths(
        program,
        |expression, module, parameters, imports, claimed| {
            paths.rewrite(expression, module, parameters, imports, claimed);
        },
    );
    if let Some(syntax) = &mut program.const_syntax {
        for (key, site) in lengths {
            let expression = syntax.array_length_expressions.get_mut(&key).unwrap();
            // 配列長はトレイトパス書き換えの対象外なので、型の関数の照合だけを適用する
            trait_paths::ConstructorWalker(|expression: &mut Expression| {
                paths.rewrite(
                    expression,
                    site.module,
                    &site.type_parameters,
                    &program.imports,
                    false,
                );
            })
            .expression(expression);
        }
    }
}

struct Member {
    source: SourceDeclarationId,
    is_variant: bool,
}

struct TypePaths<'a> {
    names: HashMap<(ModuleId, String), SourceDeclarationId>,
    members: HashMap<SourceDeclarationId, HashMap<String, Member>>,
    self_paths: &'a SelfPathMatches,
}

impl<'a> TypePaths<'a> {
    fn collect(
        program: &Program,
        names: TypeNames,
        registrations: &traits::TypeImplFunctions,
        self_paths: &'a SelfPathMatches,
    ) -> Self {
        let variants: HashSet<_> = program
            .enums
            .iter()
            .enumerate()
            .flat_map(|(index, definition)| {
                definition
                    .variants
                    .iter()
                    .map(move |variant| (NamedTypeDeclId::Enum(index), variant.name.value.as_str()))
            })
            .collect();
        let mut members = HashMap::<_, HashMap<_, _>>::new();
        for (target, name, source) in registrations.registered_members(program) {
            members
                .entry(target.source_id(program))
                .or_default()
                .insert(
                    name.to_owned(),
                    Member {
                        source,
                        is_variant: variants.contains(&(target, name)),
                    },
                );
        }
        let names = names
            .names
            .into_iter()
            .map(|(key, declaration)| (key, declaration.source_id(program)))
            .collect();
        Self {
            names,
            members,
            self_paths,
        }
    }

    fn rewrite(
        &self,
        expression: &mut Expression,
        module: ModuleId,
        parameters: &[Identifier],
        imports: &[Import],
        trait_claimed: bool,
    ) {
        let Expression::Constructor {
            type_name:
                TypeSyntax::Named {
                    module: qualifier,
                    name,
                    arguments: type_arguments,
                    span,
                },
            name_span,
            type_arguments_span: None,
            variant,
            open,
            arguments,
            close,
        } = expression
        else {
            return;
        };
        if !type_arguments.is_empty() {
            return;
        }
        let contextual = self.self_paths.get(close).copied();
        let target = if let Some(target) = contextual {
            target
        } else {
            if trait_claimed
                || super::type_names::parameter_index(parameters, qualifier.as_deref(), name)
                    .is_some()
            {
                return;
            }
            let target = match qualifier {
                Some(qualifier) => Import::resolve(imports, module, qualifier),
                None => Some(module),
            };
            let Some(&target) = target.and_then(|module| self.names.get(&(module, name.clone())))
            else {
                return;
            };
            target
        };
        let Some(member) = self
            .members
            .get(&target)
            .and_then(|members| members.get(&variant.value))
        else {
            return;
        };
        if contextual.is_none() && member.is_variant {
            return;
        }
        let qualifier = qualifier.take().map(|value| {
            let qualifier_span = Span::new(span.start, span.start + value.len());
            trait_paths::identifier(value, qualifier_span)
        });
        let callee = Expression::AssociatedFunction {
            type_declaration: target,
            function_declaration: member.source,
            module: qualifier,
            type_name: trait_paths::identifier(std::mem::take(name), *name_span),
            name: variant.clone(),
        };
        *expression = trait_paths::path_call(callee, std::mem::take(arguments), *open, *close);
    }
}

#[cfg(test)]
mod tests;
