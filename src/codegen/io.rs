use super::CodeGenerator;
use crate::ast::Parameter;
use crate::types::{EnumId, FunctionId, ResolvedType, VariantId};
use crate::validated::IoLeaf;

const RUNTIME: &str = include_str!("io_runtime.c");

fn section(name: &str) -> &'static str {
    let begin = format!("/* cytlus-io:begin {name} */\n");
    let end = format!("/* cytlus-io:end {name} */");
    let start = RUNTIME.find(&begin).expect("io runtime section begins") + begin.len();
    let stop = start
        + RUNTIME[start..]
            .find(&end)
            .expect("io runtime section ends");
    &RUNTIME[start..stop]
}

// Replace whole identifiers, including typedef uses, without changing names that share a prefix.
fn rename_runtime_identifiers(text: &str, replacements: &[(String, &str)]) -> String {
    let separator = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    text.split_inclusive(separator)
        .map(|token| {
            let end = token.find(separator).unwrap_or(token.len());
            let (identifier, rest) = token.split_at(end);
            let renamed = replacements
                .iter()
                .find(|(base, _)| base == identifier)
                .map_or(identifier, |(_, allocated)| *allocated);
            format!("{renamed}{rest}")
        })
        .collect()
}

impl CodeGenerator<'_> {
    /// Runtime sections in file order, so each helper follows the writer it calls.
    pub(super) fn io_runtime(&self) -> Vec<String> {
        let io = &self.names.io;
        let helpers = [
            ("write_bytes", &io.write_bytes),
            ("flush", &io.flush),
            ("write_unsigned", &io.write_unsigned),
            ("write_signed", &io.write_signed),
            ("write_bool", &io.write_bool),
            ("write_newline", &io.write_newline),
            ("validate_utf8", &io.validate_utf8),
            ("float_digits", &io.float_digits),
            ("write_f32", &io.write_f32),
            ("write_f64", &io.write_f64),
        ];
        let formats = [
            ("format_core", "cytlus_io_fmt_sink", &io.fmt_sink),
            ("format_put", "cytlus_io_fmt_put", &io.fmt_put),
            ("format_pad", "cytlus_io_fmt_pad", &io.fmt_pad),
            ("format_stream", "cytlus_io_fmt_drain", &io.fmt_drain),
            ("format_int", "cytlus_io_fmt_int", &io.fmt_int),
            ("format_text", "cytlus_io_fmt_text", &io.fmt_text),
        ];
        let replacements: Vec<_> = helpers
            .iter()
            .filter_map(|(base, allocated)| {
                Some((format!("cytlus_io_{base}"), allocated.as_deref()?))
            })
            .chain(formats.iter().filter_map(|(_, base, allocated)| {
                Some(((*base).to_owned(), allocated.as_deref()?))
            }))
            .chain(io.float_digits_aux.iter().map(|(suffix, allocated)| {
                (
                    format!("cytlus_io_float_digits_{suffix}"),
                    allocated.as_str(),
                )
            }))
            .collect();
        helpers
            .iter()
            .copied()
            .chain(
                formats
                    .iter()
                    .map(|&(section, _, allocated)| (section, allocated)),
            )
            .filter(|(_, allocated)| allocated.is_some())
            .map(|(name, _)| rename_runtime_identifiers(section(name), &replacements))
            .collect()
    }

    /// The body that replaces a leaf's stand-in, or `None` when a name or variant it needs is missing.
    pub(super) fn io_leaf_body(
        &self,
        id: FunctionId,
        params: &[Parameter],
        leaf: IoLeaf,
    ) -> Option<Vec<String>> {
        let signature = self.validated.function_signature(id);
        let ResolvedType::Enum(result) = signature.return_type else {
            return None;
        };
        let variant = |enum_id: EnumId, name: &str| -> Option<VariantId> {
            Some(self.validated.enum_schema(enum_id).variant(name)?.id)
        };
        let error_enum = match self
            .validated
            .enum_schema(result)
            .variant("Err")?
            .payload
            .as_slice()
        {
            [payload] => match payload.ty {
                ResolvedType::Enum(error) => error,
                _ => return None,
            },
            _ => return None,
        };
        let ok = self.render_enum_value(result, variant(result, "Ok")?, &["0".to_owned()]);
        let err = |name| -> Option<String> {
            let error = self.render_enum_value(error_enum, variant(error_enum, name)?, &[]);
            Some(self.render_enum_value(result, variant(result, "Err")?, &[error]))
        };
        let [invalid_utf8, write, flush] = [err("InvalidUtf8")?, err("Write")?, err("Flush")?];

        let tag = self.names.enum_tag_member();
        let (dest, input) = params.split_last()?;
        let dest_name = self.parameter_name(dest);
        let ResolvedType::Enum(stream_enum) = signature.params.last()?.ty else {
            return None;
        };
        let stream = format!(
            "{dest_name}.{tag} == UINT64_C({}) ? 0 : 1",
            variant(stream_enum, "Out")?.0
        );
        let input = input.first().map(|p| self.parameter_name(p));
        let io = &self.names.io;
        let span = |data: &str, len: &str| {
            let value = input.unwrap_or_default();
            format!("(const unsigned char *){value}.{data}, (size_t){value}.{len}")
        };
        let mut lines = Vec::new();
        let call = match leaf {
            IoLeaf::Signed => format!("{}({stream}, {})", io.write_signed.as_ref()?, input?),
            IoLeaf::Unsigned => format!("{}({stream}, {})", io.write_unsigned.as_ref()?, input?),
            IoLeaf::F32 => format!("{}({stream}, {})", io.write_f32.as_ref()?, input?),
            IoLeaf::F64 => format!("{}({stream}, {})", io.write_f64.as_ref()?, input?),
            IoLeaf::Bool => format!("{}({stream}, {})", io.write_bool.as_ref()?, input?),
            IoLeaf::Text => {
                let names = self.names.strings()?;
                input?;
                format!(
                    "{}({stream}, {})",
                    io.write_bytes.as_ref()?,
                    span(&names.bytes, &names.len)
                )
            }
            IoLeaf::Bytes => {
                let (data, len) = self.names.slice_members();
                input?;
                let bytes = span(data, len);
                lines.push(format!(
                    "if ({}({bytes}) != 0) {{ return {invalid_utf8}; }}",
                    io.validate_utf8.as_ref()?
                ));
                format!("{}({stream}, {bytes})", io.write_bytes.as_ref()?)
            }
            IoLeaf::Line => {
                let line = input?;
                let ResolvedType::Enum(newline) = signature.params.first()?.ty else {
                    return None;
                };
                format!(
                    "{}({stream}, {line}.{tag} == UINT64_C({}) ? 1 : {line}.{tag} == UINT64_C({}) ? 2 : 0)",
                    io.write_newline.as_ref()?,
                    variant(newline, "Lf")?.0,
                    variant(newline, "CrLf")?.0
                )
            }
            IoLeaf::Flush => format!("{}({stream})", io.flush.as_ref()?),
        };
        lines.extend([
            format!("switch ({call}) {{"),
            format!("case 0: return {ok};"),
            format!("case 1: return {invalid_utf8};"),
            format!("case 2: return {write};"),
            format!("default: return {flush};"),
            "}".to_owned(),
        ]);
        Some(lines)
    }

    pub(super) fn generate_io_leaf(&mut self, id: FunctionId, params: &[Parameter], leaf: IoLeaf) {
        let lines = self
            .io_leaf_body(id, params, leaf)
            .expect("io leaves are checked for lowering before generation");
        let signature = self.format_signature(id, params);
        self.emit(&format!("{signature} {{"));
        self.indent_level += 1;
        for line in &lines {
            self.emit(line);
        }
        self.indent_level -= 1;
        self.emit("}");
    }

    /// A kept leaf this generator cannot lower. Generation must stop before any stand-in body is emitted.
    pub(crate) fn unlowered_io_leaf(&self) -> Option<FunctionId> {
        self.validated
            .defined_functions()
            .filter(|(id, _)| self.keep_set.keeps_function(*id))
            .find_map(|(id, function)| {
                let leaf = self.validated.io_leaf(id)?;
                self.io_leaf_body(id, &function.params, leaf)
                    .is_none()
                    .then_some(id)
            })
    }
}

#[cfg(test)]
mod tests {
    use crate::TargetProfile::Hosted;

    #[test]
    fn export_header_carries_no_io_runtime() {
        let mut files = crate::modules::InMemoryModuleSource::new();
        files.add_file(
            "main.cyt",
            "import io; #[export] fn hello() { io.print(\"hi\"); io.flush(); }",
        );
        let (loaded, std) = crate::modules::resolve_with_test_io(
            "main.cyt",
            &files,
            Hosted,
            include_str!("../stdlib/io.cyt"),
        )
        .unwrap();
        let (header, c) = crate::compile_loaded_with(loaded, std, Hosted, true, |generator| {
            (generator.generate_export_header(), generator.generate())
        })
        .unwrap();
        assert!(c.contains("// IO Runtime"), "{c}");
        for leak in ["cytlus_io", "<io.h>", "<fcntl.h>", "<limits.h>", "leaf_"] {
            assert!(!header.contains(leak), "{header}");
        }
    }
}
