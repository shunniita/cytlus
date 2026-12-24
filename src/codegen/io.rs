mod input;
#[cfg(test)]
mod utf8_tests;
use super::CodeGenerator;
use crate::ast::{ModuleId, Parameter};
use crate::io_format::spec::{Conversion, FormatKind, FormatPlan, Piece};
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
            ("read_byte", &io.read_byte),
            ("peek_byte", &io.peek_byte),
            ("read", &io.read),
            ("read_line", &io.read_line),
            ("parse_digits", &io.parse_digits),
            ("parse_signed", &io.parse_signed),
            ("parse_unsigned", &io.parse_unsigned),
            ("parse_float", &io.parse_float),
            ("parse_f32", &io.parse_f32),
            ("parse_f64", &io.parse_f64),
            ("flush", &io.flush),
            ("write_unsigned", &io.write_unsigned),
            ("write_signed", &io.write_signed),
            ("write_bool", &io.write_bool),
            ("write_newline", &io.write_newline),
            ("validate_utf8", &io.validate_utf8),
            ("float_digits", &io.float_digits),
            ("write_f32", &io.write_f32),
            ("write_f64", &io.write_f64),
            ("encode_utf8", &io.encode_utf8),
            ("write_char", &io.write_char),
        ];
        let formats = [
            ("format_core", "cytlus_io_fmt_sink", &io.fmt_sink),
            ("format_put", "cytlus_io_fmt_put", &io.fmt_put),
            ("format_pad", "cytlus_io_fmt_pad", &io.fmt_pad),
            ("format_stream", "cytlus_io_fmt_drain", &io.fmt_drain),
            ("format_int", "cytlus_io_fmt_int", &io.fmt_int),
            ("format_text", "cytlus_io_fmt_text", &io.fmt_text),
            ("format_char", "cytlus_io_fmt_char", &io.fmt_char),
            ("format_float", "cytlus_io_fmt_float", &io.fmt_float),
        ];
        let replacements: Vec<_> = helpers
            .iter()
            .filter_map(|(base, allocated)| {
                Some((format!("cytlus_io_{base}"), allocated.as_deref()?))
            })
            .chain(formats.iter().filter_map(|(_, base, allocated)| {
                Some(((*base).to_owned(), allocated.as_deref()?))
            }))
            .chain(io.stdin_aux.iter().map(|(suffix, allocated)| {
                (format!("cytlus_io_stdin_{suffix}"), allocated.as_str())
            }))
            .chain(io.fmt_float_aux.iter().map(|(suffix, allocated)| {
                (format!("cytlus_io_fmt_float_{suffix}"), allocated.as_str())
            }))
            .chain(io.parse_float_aux.iter().map(|(suffix, allocated)| {
                (
                    format!("cytlus_io_parse_float_{suffix}"),
                    allocated.as_str(),
                )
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
            .map(|(name, _)| {
                let code = rename_runtime_identifiers(section(name), &replacements);
                if name == "validate_utf8" && self.profile == crate::TargetProfile::Freestanding {
                    rename_runtime_identifiers(&code, &[("size_t".to_owned(), "u64")])
                } else {
                    code
                }
            })
            .collect()
    }

    pub(super) fn std_result(&self, id: FunctionId, value: Result<&str, &str>) -> Option<String> {
        let ResolvedType::Enum(result) = self.validated.function_signature(id).return_type else {
            return None;
        };
        let schema = self.validated.enum_schema(result);
        let (variant, payload) = match value {
            Ok(value) => (schema.variant("Ok")?, value.to_owned()),
            Err(name) => {
                let err = schema.variant("Err")?;
                let [field] = err.payload.as_slice() else {
                    return None;
                };
                let ResolvedType::Enum(error) = field.ty else {
                    return None;
                };
                let variant = self.validated.enum_schema(error).variant(name)?;
                (err, self.render_enum_value(error, variant.id, &[]))
            }
        };
        Some(self.render_enum_value(result, variant.id, &[payload]))
    }

    fn io_leaf_body(
        &self,
        id: FunctionId,
        params: &[Parameter],
        leaf: IoLeaf,
    ) -> Option<Vec<String>> {
        let signature = self.validated.function_signature(id);
        let variant = |enum_id: EnumId, name: &str| -> Option<VariantId> {
            Some(self.validated.enum_schema(enum_id).variant(name)?.id)
        };
        let ok = self.std_result(id, Ok("0"))?;
        let invalid_utf8 = self.std_result(id, Err("InvalidUtf8"))?;
        let write = self.std_result(id, Err("Write"))?;
        let flush = self.std_result(id, Err("Flush"))?;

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
            IoLeaf::Char => format!("{}({stream}, {})", io.write_char.as_ref()?, input?),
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
            IoLeaf::Read
            | IoLeaf::ReadLine
            | IoLeaf::ParseSigned { .. }
            | IoLeaf::ParseUnsigned { .. }
            | IoLeaf::ParseF32
            | IoLeaf::ParseF64 => return None,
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

    fn format_piece(&self, piece: &Piece, args: &[Parameter]) -> Option<String> {
        use Conversion::*;
        let io = &self.names.io;
        let (argument, spec) = match piece {
            Piece::Literal(bytes) => {
                let put = io.fmt_put.as_ref()?;
                let text = super::strings::escaped_bytes(bytes);
                return Some(format!(
                    "{put}(&sink, (const unsigned char *)\"{text}\", {});",
                    bytes.len()
                ));
            }
            Piece::Convert { argument, spec } => (self.parameter_name(args.get(*argument)?), spec),
        };
        let flags = spec.flags.bits();
        let width = spec.width.unwrap_or_default();
        let precision = spec.precision.map_or(-1, i32::from);
        let options = format!("{flags}, {width}, {precision}");
        let symbol = spec.conversion.symbol();
        match spec.conversion {
            Decimal | Integer => Some(format!(
                "{}(&sink, {argument}, 0, '{symbol}', {options});",
                io.fmt_int.as_ref()?
            )),
            Unsigned | Hex | UpperHex | Octal => Some(format!(
                "{}(&sink, 0, {argument}, '{symbol}', {options});",
                io.fmt_int.as_ref()?
            )),
            Str => {
                let names = self.names.strings()?;
                Some(format!(
                    "{}(&sink, (const unsigned char *){argument}.{}, (size_t){argument}.{}, {options});",
                    io.fmt_text.as_ref()?,
                    names.bytes,
                    names.len
                ))
            }
            Char => Some(format!(
                "{}(&sink, {argument}, {flags}, {width});",
                io.fmt_char.as_ref()?
            )),
            Fixed | UpperFixed | Exponent | UpperExponent | General | UpperGeneral => {
                Some(format!(
                    "{}(&sink, {argument}, '{symbol}', {options});",
                    io.fmt_float.as_ref()?
                ))
            }
        }
    }

    fn format_body(
        &self,
        id: FunctionId,
        params: &[Parameter],
        plan: &FormatPlan,
    ) -> Option<Vec<String>> {
        let (buffer, params) = match plan.kind {
            FormatKind::Print => (None, params),
            FormatKind::Buffer => {
                let (buffer, rest) = params.split_first()?;
                (Some(self.parameter_name(buffer)), rest)
            }
        };
        let (format, args) = params.split_first()?;
        let sink = self.names.io.fmt_sink.as_ref()?;
        let mut lines = vec![format!("(void){};", self.parameter_name(format))];
        let pieces = plan
            .pieces
            .iter()
            .map(|piece| self.format_piece(piece, args))
            .collect::<Option<Vec<_>>>()?;
        if let Some(buffer) = buffer {
            let (data, len) = self.names.slice_members();
            let error = self.std_result(id, Err("BufferTooSmall"))?;
            let ok = self.std_result(id, Ok("(int64_t)sink.len"))?;
            lines.push(format!("{sink} sink = {{0}};"));
            lines.extend_from_slice(&pieces);
            lines.push(format!(
                "if (sink.status != 0 || (uintmax_t)sink.len > (uintmax_t){buffer}.{len}) {{ return {error}; }}"
            ));
            lines.push(format!("sink.buf = (unsigned char *){buffer}.{data};"));
            lines.push("sink.len = 0;".to_owned());
            lines.extend(pieces);
            lines.push(format!("return {ok};"));
            return Some(lines);
        }
        let drain = self.names.io.fmt_drain.as_ref()?;
        lines.push(format!("{sink} sink = {{ .drain = {drain} }};"));
        lines.extend(pieces);
        let ok = self.std_result(id, Ok("0"))?;
        let write = self.std_result(id, Err("Write"))?;
        let flush = self.std_result(id, Err("Flush"))?;
        lines.extend([
            "switch (sink.drain(&sink)) {".to_owned(),
            format!("case 0: return {ok};"),
            format!("case 2: return {write};"),
            format!("default: return {flush};"),
            "}".to_owned(),
        ]);
        Some(lines)
    }

    fn io_body(&self, id: FunctionId, params: &[Parameter]) -> Option<Vec<String>> {
        if let Some(plan) = self.validated.format_plan(id) {
            self.format_body(id, params, plan)
        } else {
            let leaf = self.validated.io_leaf(id)?;
            match leaf {
                IoLeaf::Read
                | IoLeaf::ReadLine
                | IoLeaf::ParseSigned { .. }
                | IoLeaf::ParseUnsigned { .. }
                | IoLeaf::ParseF32
                | IoLeaf::ParseF64 => self.input_leaf_body(id, params, leaf),
                _ => self.io_leaf_body(id, params, leaf),
            }
        }
    }

    pub(super) fn generate_io_body(&mut self, id: FunctionId, params: &[Parameter]) {
        let lines = self
            .io_body(id, params)
            .expect("io leaves are checked for lowering before generation");
        self.emit_replaced_body(id, params, &lines);
    }

    /// 同梱の宣言が持つ仮の本体の代わりに、`lines` を本体にします。
    pub(super) fn emit_replaced_body(
        &mut self,
        id: FunctionId,
        params: &[Parameter],
        lines: &[String],
    ) {
        let signature = self.format_signature(id, params);
        self.emit(&format!("{signature} {{"));
        self.indent_level += 1;
        for line in lines {
            self.emit(line);
        }
        self.indent_level -= 1;
        self.emit("}");
    }

    /// Even unreachable synthetic helpers must have a validated plan.
    pub(crate) fn unlowered_io_leaf(&self, format_module: Option<ModuleId>) -> Option<FunctionId> {
        self.validated
            .defined_functions()
            .find_map(|(id, function)| {
                if Some(function.module) == format_module {
                    if self.validated.format_plan(id).is_none() {
                        return Some(id);
                    }
                } else {
                    self.validated.io_leaf(id)?;
                }
                (self.keep_set.keeps_function(id) && self.io_body(id, &function.params).is_none())
                    .then_some(id)
            })
    }
}

#[cfg(test)]
mod tests {
    use crate::TargetProfile::Hosted;

    #[test]
    fn buffer_formatting_keeps_only_its_two_pass_runtime() {
        let mut files = crate::modules::InMemoryModuleSource::new();
        files.add_file(
            "main.cyt",
            r#"import io; import other;
            #[export] fn show() {
                let mut b: [u8; 1] = [0];
                io.sprintf(&mut b[0..1], "%d", 1);
            }"#,
        );
        files.add_file(
            "other.cyt",
            r#"import io; pub fn unused() { io.printf("%s", "x"); }"#,
        );
        let output = crate::compile_program_with_header("main.cyt", &files, Hosted).unwrap();
        assert_eq!(output.c.matches("cytlus_io_fmt_int(&sink,").count(), 2);
        for unused in [
            "cytlus_io_fmt_drain",
            "cytlus_io_write_bytes",
            "cytlus_io_fmt_text",
        ] {
            assert!(!output.c.contains(unused), "{unused}");
        }
        assert!(output.header.contains("show("));
        for private in ["cytlus_io", "print_", "buffer_"] {
            assert!(!output.header.contains(private), "{}", output.header);
        }
    }

    #[test]
    fn float_buffer_formatting_uses_only_the_float_section_and_sink() {
        let mut files = crate::modules::InMemoryModuleSource::new();
        files.add_file(
            "main.cyt",
            r#"import io;
            fn main() {
                let mut b: [u8; 1] = [0];
                io.sprintf(&mut b[0..1], "%G", 1.0f32);
            }"#,
        );
        let c = crate::compile_program("main.cyt", &files, Hosted).unwrap();
        assert_eq!(c.matches("cytlus_io_fmt_float(&sink,").count(), 2);
        for required in ["cytlus_io_fmt_put", "cytlus_io_fmt_pad", "double"] {
            assert!(c.contains(required), "{required}");
        }
        for unused in [
            "cytlus_io_fmt_drain",
            "cytlus_io_write_bytes",
            "cytlus_io_fmt_int",
            "cytlus_io_fmt_text",
            "cytlus_io_float_digits",
        ] {
            assert!(!c.contains(unused), "{unused}");
        }
    }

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
