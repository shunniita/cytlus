use crate::ast::{Import, ModuleId};
use crate::diagnostic::{SemanticDiagnostic as Diagnostic, Span};
use crate::types::{
    EnumId, EnumSchema, ResolvedMatchArm, ResolvedPattern, ResolvedType, StructId, StructSchema,
};

use super::{Constructor, Missing, Unreachable, WitnessPattern, analyze_coverage};

pub(super) struct WitnessScope<'a> {
    pub(super) module: ModuleId,
    pub(super) imports: &'a [Import],
    pub(super) enum_declaration: &'a dyn Fn(EnumId) -> (ModuleId, bool),
    pub(super) structs: &'a [StructSchema],
    pub(super) struct_declaration: &'a dyn Fn(StructId) -> (ModuleId, bool),
}

pub(super) fn coverage_diagnostics(
    subject_type: &ResolvedType,
    arms: &[ResolvedMatchArm],
    enums: &[EnumSchema],
    scope: &WitnessScope<'_>,
    match_span: Span,
) -> Vec<Diagnostic> {
    let coverage = analyze_coverage(subject_type, arms, enums, scope.structs);
    let mut diagnostics: Vec<_> = coverage
        .unreachable
        .into_iter()
        .map(|unreachable| match unreachable {
            Unreachable::Arm(index) => unreachable_arm(&arms[index], &arms[..index], enums),
            Unreachable::Alternative(span) => Diagnostic::new("unreachable pattern", span),
        })
        .collect();
    if let Some(missing) = coverage.missing {
        diagnostics.push(non_exhaustive(
            missing,
            subject_type,
            enums,
            scope,
            match_span,
        ));
    }
    diagnostics
}

fn unreachable_arm(
    arm: &ResolvedMatchArm,
    previous: &[ResolvedMatchArm],
    enums: &[EnumSchema],
) -> Diagnostic {
    if let (
        ResolvedPattern::Variant {
            enum_id,
            variant,
            payload,
        },
        Some(variant_span),
    ) = (&arm.pattern, arm.legacy_variant)
        && payload.iter().all(is_wild)
        && !previous
            .iter()
            .any(|arm| arm.guard.is_none() && is_wild(&arm.pattern))
    {
        let schema = &enums[enum_id.0];
        let enum_name = &schema.name;
        let variant_name = &schema.variants[variant.0].name;
        return Diagnostic::new(
            format!(
                "unreachable pattern: variant `{enum_name}::{variant_name}` is already covered"
            ),
            variant_span,
        );
    }
    Diagnostic::new("unreachable `match` arm", arm.span)
}

fn is_wild(pattern: &ResolvedPattern) -> bool {
    matches!(
        pattern,
        ResolvedPattern::Wildcard | ResolvedPattern::Binding { .. }
    )
}

fn non_exhaustive(
    missing: Missing,
    subject_type: &ResolvedType,
    enums: &[EnumSchema],
    scope: &WitnessScope<'_>,
    match_span: Span,
) -> Diagnostic {
    let message = if let (ResolvedType::Enum(id), [first, ..]) =
        (subject_type, missing.legacy_variants.as_slice())
    {
        let schema = &enums[id.0];
        let names: Vec<_> = missing
            .legacy_variants
            .iter()
            .map(|variant| schema.variants[variant.0].name.as_str())
            .collect();
        let fields = (0..schema.variants[first.0].payload.len())
            .map(|_| WitnessPattern::Wild)
            .collect();
        let witness = WitnessPattern::Ctor(Constructor::Variant(*id, *first), fields);
        let witness = render_witness(&witness, enums, scope);
        format!(
            "non-exhaustive `match` on enum `{}`: missing variant(s): {}; `{witness}` is not covered",
            schema.name,
            names.join(", ")
        )
    } else {
        let witness = render_witness(&missing.witness, enums, scope);
        format!("non-exhaustive `match`: `{witness}` is not covered")
    };
    Diagnostic::new(message, match_span)
}

pub(super) fn render_witness(
    witness: &WitnessPattern,
    enums: &[EnumSchema],
    scope: &WitnessScope<'_>,
) -> String {
    let (constructor, fields) = match witness {
        WitnessPattern::Wild => return "_".to_string(),
        WitnessPattern::Array { length, elements } => {
            return render_array(*length, elements, enums, scope);
        }
        WitnessPattern::Ctor(constructor, fields) => (constructor, fields),
    };
    match constructor {
        Constructor::Bool(value) => value.to_string(),
        Constructor::Integer(value) => value.to_string(),
        Constructor::Char(value) => render_char(*value),
        Constructor::String(value) => format!("{value:?}"),
        Constructor::Tuple => format!("({})", render_fields(fields, enums, scope)),
        Constructor::Struct(id) => {
            let schema = &scope.structs[id.0];
            let (module, public) = (scope.struct_declaration)(*id);
            let Some(type_name) = visible_name(&schema.name, module, public, scope) else {
                return "_".to_string();
            };
            if fields.is_empty() {
                return format!("{type_name} {{}}");
            }
            let fields = schema
                .fields
                .iter()
                .zip(fields)
                .map(|(field, witness)| {
                    format!("{}: {}", field.name, render_witness(witness, enums, scope))
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("{type_name} {{ {fields} }}")
        }
        Constructor::Variant(id, variant) => {
            let schema = &enums[id.0];
            let (module, public) = (scope.enum_declaration)(*id);
            let Some(type_name) = visible_name(&schema.name, module, public, scope) else {
                return "_".to_string();
            };
            let variant_name = &schema.variants[variant.0].name;
            let fields = render_fields(fields, enums, scope);
            format!("{type_name}::{variant_name}({fields})")
        }
    }
}

fn render_char(value: u32) -> String {
    match char::from_u32(value) {
        Some('\'') => r"'\''".to_string(),
        Some('\\') => r"'\\'".to_string(),
        Some(c) if c.is_ascii_graphic() || c == ' ' => format!("'{c}'"),
        _ => format!("'\\u{{{value:X}}}'"),
    }
}

fn visible_name(
    name: &str,
    module: ModuleId,
    public: bool,
    scope: &WitnessScope<'_>,
) -> Option<String> {
    if module == scope.module {
        return Some(name.to_owned());
    }
    scope
        .imports
        .iter()
        .find(|import| public && import.module == scope.module && import.target_module == module)
        .map(|import| format!("{}.{name}", import.name.value))
}

fn render_array(
    length: u64,
    elements: &[(u64, WitnessPattern)],
    enums: &[EnumSchema],
    scope: &WitnessScope<'_>,
) -> String {
    let mut fields = Vec::new();
    let mut next = 0;
    for (index, witness) in elements {
        if *index > next {
            fields.push("..".to_string());
        }
        fields.push(render_witness(witness, enums, scope));
        next = index + 1;
    }
    if next < length {
        fields.push("..".to_string());
    }
    format!("[{}]", fields.join(", "))
}

fn render_fields(
    fields: &[WitnessPattern],
    enums: &[EnumSchema],
    scope: &WitnessScope<'_>,
) -> String {
    fields
        .iter()
        .map(|field| render_witness(field, enums, scope))
        .collect::<Vec<_>>()
        .join(", ")
}
