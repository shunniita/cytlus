mod input;
use super::*;
use crate::ast::Import;
use crate::io_format::{
    FormatCalls,
    spec::{FormatKind, FormatPlan, Piece},
};
use input::InputBindings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IoLeaf {
    Signed,
    Unsigned,
    F32,
    F64,
    Bool,
    Char,
    Text,
    Bytes,
    Line,
    Flush,
    Read,
    ReadLine,
    ParseSigned { min: i64, max: i64 },
    ParseUnsigned { max: u64 },
    ParseF32,
    ParseF64,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct IoBindings {
    pub(super) module: ModuleId,
    pub(super) print_trait: traits::TraitId,
    stream_enum: EnumId,
    newline_enum: EnumId,
    error_enum: EnumId,
    sprintf_error: Option<EnumId>,
    pub(super) format_targets: HashMap<String, FunctionId>,
    leaves: [(FunctionId, IoLeaf); 10],
    input: Option<InputBindings>,
    /// 公開関数・非公開の空行転送先・転送する引数個数の組。
    empty_lines: [(FunctionId, FunctionId, usize); 4],
}

pub(super) fn invalid_bindings(program: &Program, module: ModuleId) -> Diagnostic {
    Diagnostic::new(
        "internal error: inconsistent bundled io declarations",
        import_span(program, module),
    )
}

pub(super) fn import_span(program: &Program, module: ModuleId) -> Span {
    program
        .imports
        .iter()
        .find(|import| import.target_module == module)
        .map_or(Span::new(0, 0), |import| import.name.token.span)
}

pub(super) fn unique<T>(mut matches: impl Iterator<Item = T>) -> Option<T> {
    let item = matches.next()?;
    matches.next().is_none().then_some(item)
}

/// 公開された、型引数も値も持たない enum を探します。
pub(super) fn plain_enum(
    program: &Program,
    globals: &ResolvedGlobals,
    module: ModuleId,
    name: &str,
    variants: &[&str],
) -> Option<EnumId> {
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
}

/// 具体化済みの `std.Result<ok, error>` を探します。
pub(super) fn result_of(
    globals: &ResolvedGlobals,
    std: ModuleId,
    ok: ResolvedType,
    error: EnumId,
) -> Option<EnumId> {
    let arguments = [ok, ResolvedType::Enum(error)];
    globals
        .enum_origins
        .iter()
        .enumerate()
        .find_map(|(index, origin)| {
            let id = EnumId(index);
            (origin.arguments == arguments
                && globals
                    .standard_result(&ResolvedType::Enum(id), std)
                    .is_some())
            .then_some(id)
        })
}

impl IoBindings {
    pub(super) fn leaf(&self, id: FunctionId) -> Option<IoLeaf> {
        self.leaves
            .iter()
            .find_map(|&(function, kind)| (function == id).then_some(kind))
            .or_else(|| self.input.as_ref()?.leaf(id))
    }

    pub(super) fn resolve(
        program: &Program,
        globals: &ResolvedGlobals,
        module: ModuleId,
        formats: Option<&FormatCalls>,
    ) -> Option<Self> {
        let enumeration =
            |name: &str, variants: &[&str]| plain_enum(program, globals, module, name, variants);
        let input = if program
            .enums
            .iter()
            .any(|e| e.module == module && e.name.value == "ReadError")
            || InputBindings::has_float(program, module)
        {
            Some(InputBindings::resolve(
                program,
                globals,
                module,
                enumeration,
            )?)
        } else {
            None
        };
        let stream_enum = enumeration("Stream", &["Out", "Err"])?;
        let newline_enum = enumeration("Newline", &["Native", "Lf", "CrLf"])?;
        let error_enum = enumeration("Error", &["InvalidUtf8", "Write", "Flush"])?;
        let std = Import::resolve(&program.imports, module, "std")?;
        let result = result_of(globals, std, ResolvedType::Unit, error_enum)?;
        let sprintf_error = if program
            .enums
            .iter()
            .any(|e| e.module == module && e.name.value == "SprintfError")
        {
            Some(enumeration("SprintfError", &["BufferTooSmall"])?)
        } else {
            None
        };
        let format_targets =
            resolve_formats(program, globals, formats, std, result, sprintf_error)?;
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
        // 汎用関数の署名は具体化の前段で Unknown のまま照合される。型は後段の照合で確かめる。
        let pending = |signature: &FunctionSignature| {
            signature.return_type == ResolvedType::Unknown
                && signature
                    .params
                    .iter()
                    .all(|p| p.ty == ResolvedType::Unknown)
        };
        let function = |name: &str, public: bool, type_parameters: usize| {
            let (index, function) =
                unique(program.functions.iter().enumerate().filter(|(_, f)| {
                    f.module == module && f.owner == FunctionOwner::TopLevel && f.name.value == name
                }))?;
            let id = FunctionId(index);
            let signature = globals.signatures.get(index)?;
            (function.public.is_some() == public
                && function.export.is_none()
                && function.callback.is_none()
                && function.type_parameters.len() == type_parameters
                && globals
                    .function_names
                    .iter()
                    .any(|(_, registered)| *registered == id)
                && (signature.return_type == ResolvedType::Enum(result)
                    || type_parameters != 0 && pending(signature)))
            .then_some((id, signature))
        };
        let value = |ty| ParameterType {
            ty,
            passing: ParameterPassing::Value,
        };
        let leaf = |kind: IoLeaf| {
            let (name, input) = kind.signature(newline_enum);
            let (id, signature) = function(name, false, 0)?;
            let dest = value(ResolvedType::Enum(stream_enum));
            signature
                .params
                .iter()
                .eq(input.iter().chain([&dest]))
                .then_some((id, kind))
        };
        let newline = value(ResolvedType::Enum(newline_enum));
        let empty_line = |name: &str, with_line: bool| {
            let line = with_line.then_some(&newline);
            let (public, signature) = function(name, true, 1)?;
            let [item, rest @ ..] = signature.params.as_slice() else {
                return None;
            };
            let (target, empty) = function(&format!("{name}_empty"), false, 0)?;
            (item.passing == ParameterPassing::Value
                && rest.len() == usize::from(with_line)
                && (pending(signature) || rest.iter().eq(line))
                && empty.params.iter().eq(line))
            .then_some((public, target, rest.len()))
        };
        let empty_lines = [
            empty_line("println", false)?,
            empty_line("eprintln", false)?,
            empty_line("println_with", true)?,
            empty_line("eprintln_with", true)?,
        ];
        let leaves = [
            leaf(IoLeaf::Signed)?,
            leaf(IoLeaf::Unsigned)?,
            leaf(IoLeaf::F32)?,
            leaf(IoLeaf::F64)?,
            leaf(IoLeaf::Bool)?,
            leaf(IoLeaf::Char)?,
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
            sprintf_error,
            format_targets,
            leaves,
            empty_lines,
            input,
        })
    }

    /// 値を省いた改行付き出力の呼び出しだけを、非汎用の空行関数へ振り分けます。
    pub(super) fn empty_line_target(
        &self,
        public: FunctionId,
        argument_count: usize,
    ) -> Option<FunctionId> {
        self.empty_lines
            .iter()
            .find(|&&(id, _, arity)| id == public && arity == argument_count)
            .map(|&(_, target, _)| target)
    }
}

pub(super) fn format_buffer() -> ParameterType {
    ParameterType {
        ty: ResolvedType::Slice {
            element: Box::new(ResolvedType::Int {
                width: IntWidth::W8,
                signed: false,
            }),
            access: ReferenceAccess::Mutable,
        },
        passing: ParameterPassing::Reference(ReferenceAccess::Mutable),
    }
}

fn format_parameters(plan: &FormatPlan) -> Option<Vec<ParameterType>> {
    let mut params = Vec::new();
    if plan.kind == FormatKind::Buffer {
        params.push(format_buffer());
    }
    let value = |ty| ParameterType {
        ty,
        passing: ParameterPassing::Value,
    };
    params.push(value(ResolvedType::Str));
    let first = params.len();
    for piece in &plan.pieces {
        if let Piece::Convert { argument, spec } = piece {
            if *argument != params.len() - first {
                return None;
            }
            params.push(value(primitive_type(crate::io_format::parameter_type(
                spec.conversion,
            ))?));
        }
    }
    Some(params)
}

fn resolve_formats(
    program: &Program,
    globals: &ResolvedGlobals,
    formats: Option<&FormatCalls>,
    std: ModuleId,
    print_result: EnumId,
    sprintf_error: Option<EnumId>,
) -> Option<HashMap<String, FunctionId>> {
    let mut targets = HashMap::new();
    let Some(calls) = formats else {
        return Some(targets);
    };
    if !calls.valid_indices() || calls.helper_module.is_some() == calls.helpers.is_empty() {
        return None;
    }
    for helper in &calls.helpers {
        let (id, signature) = globals.signature_of_in(calls.helper_module?, &helper.name)?;
        let function = program.functions.get(id.0)?;
        if function.public.is_some()
            || function.export.is_some()
            || function.callback.is_some()
            || !function.type_parameters.is_empty()
            || function.owner != FunctionOwner::TopLevel
            || signature.params != format_parameters(&helper.plan)?
            || targets.insert(helper.name.clone(), id).is_some()
        {
            return None;
        }
        let result = globals.standard_result(&signature.return_type, std)?;
        match helper.plan.kind {
            FormatKind::Print if result.enum_id != print_result => return None,
            FormatKind::Buffer => {
                let args = &globals.enum_origins.get(result.enum_id.0)?.arguments;
                if *args != [primitive_type("i64")?, ResolvedType::Enum(sprintf_error?)] {
                    return None;
                }
            }
            FormatKind::Print => {}
        }
    }
    Some(targets)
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
            Self::F32 => ("leaf_f32", value(ResolvedType::Float(FloatWidth::F32))),
            Self::F64 => ("leaf_f64", value(ResolvedType::Float(FloatWidth::F64))),
            Self::Bool => ("leaf_bool", value(ResolvedType::Bool)),
            Self::Char => ("leaf_char", value(ResolvedType::Char)),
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
            Self::Read
            | Self::ReadLine
            | Self::ParseSigned { .. }
            | Self::ParseUnsigned { .. }
            | Self::ParseF32
            | Self::ParseF64 => {
                unreachable!("input signatures are resolved separately")
            }
        }
    }
}
