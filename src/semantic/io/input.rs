use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct InputBindings {
    leaves: Vec<(FunctionId, IoLeaf)>,
}

impl InputBindings {
    pub(super) fn leaf(&self, id: FunctionId) -> Option<IoLeaf> {
        self.leaves
            .iter()
            .find_map(|&(f, leaf)| (f == id).then_some(leaf))
    }

    pub(super) fn has_float(program: &Program, module: ModuleId) -> bool {
        let names = crate::io_input::FLOAT_NAMES;
        program
            .enums
            .iter()
            .any(|e| e.module == module && names.contains(&e.name.value.as_str()))
            || program
                .functions
                .iter()
                .any(|f| f.module == module && names.contains(&f.name.value.as_str()))
    }

    pub(super) fn resolve(
        program: &Program,
        globals: &ResolvedGlobals,
        module: ModuleId,
        enumeration: impl Fn(&str, &[&str]) -> Option<EnumId>,
    ) -> Option<Self> {
        let read_error = enumeration("ReadError", &["EmptyBuffer", "Read", "LineTooLong"])?;
        let parse_error = enumeration("ParseIntError", &["Invalid", "OutOfRange"])?;
        let std = Import::resolve(&program.imports, module, "std")?;
        let mut leaves = Vec::new();
        let float_error = if Self::has_float(program, module) {
            Some(enumeration("ParseFloatError", &["Invalid", "OutOfRange"])?)
        } else {
            None
        };
        for name in crate::io_input::INPUT_NAMES[2..].iter().chain(
            crate::io_input::FLOAT_NAMES[1..]
                .iter()
                .filter(|_| float_error.is_some()),
        ) {
            let (index, function) =
                unique(program.functions.iter().enumerate().filter(|(_, f)| {
                    f.module == module
                        && f.owner == FunctionOwner::TopLevel
                        && f.name.value == *name
                }))?;
            let id = FunctionId(index);
            let signature = globals.signatures.get(index)?;
            if function.public.is_none()
                || function.export.is_some()
                || function.callback.is_some()
                || !function.type_parameters.is_empty()
                || !globals
                    .function_names
                    .iter()
                    .any(|(_, registered)| *registered == id)
            {
                return None;
            }
            let reading = matches!(*name, "read" | "read_line");
            let mut parameter = format_buffer();
            if !reading {
                parameter.passing = ParameterPassing::Reference(ReferenceAccess::Shared);
                let ResolvedType::Slice { access, .. } = &mut parameter.ty else {
                    return None;
                };
                *access = ReferenceAccess::Shared;
            }
            if signature.params != [parameter] {
                return None;
            }
            let result = globals.standard_result(&signature.return_type, std)?;
            let [ok, err] = globals
                .enum_origins
                .get(result.enum_id.0)?
                .arguments
                .as_slice()
            else {
                return None;
            };
            let float = matches!(*name, "parse_f32" | "parse_f64");
            let error = if reading {
                read_error
            } else if float {
                float_error?
            } else {
                parse_error
            };
            if *err != ResolvedType::Enum(error) {
                return None;
            }
            let leaf = if reading {
                if globals.standard_integer_option(ok, std)? != primitive_type("i64")? {
                    return None;
                }
                if *name == "read" {
                    IoLeaf::Read
                } else {
                    IoLeaf::ReadLine
                }
            } else {
                parse_leaf(name, ok)?
            };
            leaves.push((id, leaf));
        }
        Some(Self { leaves })
    }
}

fn parse_leaf(name: &str, ok: &ResolvedType) -> Option<IoLeaf> {
    let ty = primitive_type(name.strip_prefix("parse_")?)?;
    if *ok != ty {
        return None;
    }
    match ty {
        ResolvedType::Float(FloatWidth::F32) => Some(IoLeaf::ParseF32),
        ResolvedType::Float(FloatWidth::F64) => Some(IoLeaf::ParseF64),
        ResolvedType::Int { width, signed } => {
            let bits = match width {
                IntWidth::W8 => 8,
                IntWidth::W16 => 16,
                IntWidth::W32 => 32,
                IntWidth::W64 => 64,
            };
            Some(if signed {
                let max = (u64::MAX >> (65 - bits)) as i64;
                IoLeaf::ParseSigned { min: -max - 1, max }
            } else {
                IoLeaf::ParseUnsigned {
                    max: u64::MAX >> (64 - bits),
                }
            })
        }
        _ => None,
    }
}
