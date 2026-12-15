use super::*;
use crate::ast::Import;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IoLeaf {
    Signed,
    Unsigned,
    Bool,
    Text,
    Bytes,
    Line,
    Flush,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct IoBindings {
    pub(super) module: ModuleId,
    pub(super) print_trait: traits::TraitId,
    stream_enum: EnumId,
    newline_enum: EnumId,
    error_enum: EnumId,
    leaves: [(FunctionId, IoLeaf); 7],
}

pub(super) fn invalid_bindings(program: &Program, module: ModuleId) -> Diagnostic {
    let span = program
        .imports
        .iter()
        .find(|import| import.target_module == module)
        .map_or(Span::new(0, 0), |import| import.name.token.span);
    Diagnostic::new("internal error: inconsistent bundled io declarations", span)
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> Option<T> {
    let item = matches.next()?;
    matches.next().is_none().then_some(item)
}

impl IoBindings {
    pub(super) fn resolve(
        program: &Program,
        globals: &ResolvedGlobals,
        module: ModuleId,
    ) -> Option<Self> {
        let enumeration = |name: &str, variants: &[&str]| {
            let definition = unique(
                program
                    .enums
                    .iter()
                    .filter(|e| e.module == module && e.name.value == name),
            )?;
            let id = unique(
                globals
                    .enum_names
                    .iter()
                    .filter(|((m, n), _)| *m == module && n == name)
                    .map(|(_, id)| *id),
            )?;
            let schema = &globals.enums[id.0];
            (definition.type_parameters.is_empty()
                && definition.move_span.is_none()
                && globals.enum_public[id.0]
                && schema.variants.iter().all(|v| v.payload.is_empty())
                && schema
                    .variants
                    .iter()
                    .map(|v| v.name.as_str())
                    .eq(variants.iter().copied()))
            .then_some(id)
        };
        let stream_enum = enumeration("Stream", &["Out", "Err"])?;
        let newline_enum = enumeration("Newline", &["Native", "Lf", "CrLf"])?;
        let error_enum = enumeration("Error", &["InvalidUtf8", "Write", "Flush"])?;
        let std = Import::resolve(&program.imports, module, "std")?;
        let result = globals
            .enum_origins
            .iter()
            .enumerate()
            .find_map(|(index, origin)| {
                let id = EnumId(index);
                (origin.arguments == [ResolvedType::Unit, ResolvedType::Enum(error_enum)]
                    && globals
                        .standard_result(&ResolvedType::Enum(id), std)
                        .is_some())
                .then_some(id)
            })?;
        let print = unique(
            program
                .traits
                .iter()
                .filter(|t| t.module == module && t.name.value == "Print"),
        )?;
        if print.signatures.len() != 1 {
            return None;
        }
        let print_trait = globals.traits.print_trait(module, stream_enum, result)?;
        let leaf = |kind: IoLeaf| {
            let (name, input) = kind.signature(newline_enum);
            let (index, function) =
                unique(program.functions.iter().enumerate().filter(|(_, f)| {
                    f.module == module && f.owner == FunctionOwner::TopLevel && f.name.value == name
                }))?;
            let id = FunctionId(index);
            let signature = globals.signatures.get(index)?;
            let dest = ParameterType {
                ty: ResolvedType::Enum(stream_enum),
                passing: ParameterPassing::Value,
            };
            (function.public.is_none()
                && function.export.is_none()
                && function.callback.is_none()
                && function.type_parameters.is_empty()
                && globals
                    .function_names
                    .iter()
                    .any(|(_, registered)| *registered == id)
                && signature.params.iter().eq(input.iter().chain([&dest]))
                && signature.return_type == ResolvedType::Enum(result))
            .then_some((id, kind))
        };
        let leaves = [
            leaf(IoLeaf::Signed)?,
            leaf(IoLeaf::Unsigned)?,
            leaf(IoLeaf::Bool)?,
            leaf(IoLeaf::Text)?,
            leaf(IoLeaf::Bytes)?,
            leaf(IoLeaf::Line)?,
            leaf(IoLeaf::Flush)?,
        ];
        Some(Self {
            module,
            print_trait,
            stream_enum,
            newline_enum,
            error_enum,
            leaves,
        })
    }
}

impl IoLeaf {
    fn signature(self, newline: EnumId) -> (&'static str, Option<ParameterType>) {
        let value = |ty| {
            Some(ParameterType {
                ty,
                passing: ParameterPassing::Value,
            })
        };
        match self {
            Self::Signed => (
                "leaf_signed",
                value(ResolvedType::Int {
                    width: IntWidth::W64,
                    signed: true,
                }),
            ),
            Self::Unsigned => (
                "leaf_unsigned",
                value(ResolvedType::Int {
                    width: IntWidth::W64,
                    signed: false,
                }),
            ),
            Self::Bool => ("leaf_bool", value(ResolvedType::Bool)),
            Self::Text => ("leaf_text", value(ResolvedType::Str)),
            Self::Bytes => (
                "leaf_bytes",
                Some(ParameterType {
                    ty: ResolvedType::Slice {
                        element: Box::new(ResolvedType::Int {
                            width: IntWidth::W8,
                            signed: false,
                        }),
                        access: ReferenceAccess::Shared,
                    },
                    passing: ParameterPassing::Reference(ReferenceAccess::Shared),
                }),
            ),
            Self::Line => ("leaf_line", value(ResolvedType::Enum(newline))),
            Self::Flush => ("leaf_flush", None),
        }
    }
}
