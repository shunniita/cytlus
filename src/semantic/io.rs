use super::*;
use crate::ast::Import;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoLeaf {
    Signed,
    Unsigned,
    F32,
    F64,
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
    leaves: [(FunctionId, IoLeaf); 9],
    /// 公開関数・非公開の空行転送先・転送する引数個数の組。
    empty_lines: [(FunctionId, FunctionId, usize); 4],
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
    pub(super) fn leaf(&self, id: FunctionId) -> Option<IoLeaf> {
        self.leaves
            .iter()
            .find_map(|&(function, kind)| (function == id).then_some(kind))
    }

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
            empty_lines,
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
