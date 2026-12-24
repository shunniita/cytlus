use super::*;

impl CodeGenerator<'_> {
    pub(super) fn input_leaf_body(
        &self,
        id: FunctionId,
        params: &[Parameter],
        leaf: IoLeaf,
    ) -> Option<Vec<String>> {
        let signature = self.validated.function_signature(id);
        let ResolvedType::Enum(result) = signature.return_type else {
            return None;
        };
        let [ok_field] = self
            .validated
            .enum_schema(result)
            .variant("Ok")?
            .payload
            .as_slice()
        else {
            return None;
        };
        let parameter = self.parameter_name(params.first()?);
        let (data, len) = self.names.slice_members();
        let span = format!("{parameter}.{data}, (size_t){parameter}.{len}");
        let io = &self.names.io;
        match leaf {
            IoLeaf::Read | IoLeaf::ReadLine => {
                let ResolvedType::Enum(option) = ok_field.ty else {
                    return None;
                };
                let schema = self.validated.enum_schema(option);
                let some =
                    self.render_enum_value(option, schema.variant("Some")?.id, &["n".to_owned()]);
                let none = self.render_enum_value(option, schema.variant("None")?.id, &[]);
                let ok = self.std_result(id, Ok(&some))?;
                let eof = self.std_result(id, Ok(&none))?;
                let empty = self.std_result(id, Err("EmptyBuffer"))?;
                let read = self.std_result(id, Err("Read"))?;
                let long = self.std_result(id, Err("LineTooLong"))?;
                let helper = if leaf == IoLeaf::Read {
                    io.read.as_ref()?
                } else {
                    io.read_line.as_ref()?
                };
                let mut lines = vec![
                    "int64_t n = 0;".into(),
                    format!("switch ({helper}({span}, &n)) {{"),
                    format!("case 0: return {ok};"),
                    format!("case 5: return {eof};"),
                    format!("case 6: return {empty};"),
                ];
                if leaf == IoLeaf::ReadLine {
                    lines.push(format!("case 8: return {long};"));
                }
                lines.extend([format!("default: return {read};"), "}".into()]);
                Some(lines)
            }
            IoLeaf::ParseSigned { .. }
            | IoLeaf::ParseUnsigned { .. }
            | IoLeaf::ParseF32
            | IoLeaf::ParseF64 => {
                let (storage, call) = match leaf {
                    IoLeaf::ParseSigned { min, max } => {
                        let min = if min == i64::MIN {
                            "INT64_MIN".into()
                        } else {
                            format!("(-INT64_C({}))", -min)
                        };
                        (
                            "int64_t",
                            format!(
                                "{}({span}, {min}, INT64_C({max}), &value)",
                                io.parse_signed.as_ref()?
                            ),
                        )
                    }
                    IoLeaf::ParseUnsigned { max } => (
                        "uint64_t",
                        format!(
                            "{}({span}, UINT64_C({max}), &value)",
                            io.parse_unsigned.as_ref()?
                        ),
                    ),
                    IoLeaf::ParseF32 => (
                        "float",
                        format!("{}({span}, &value)", io.parse_f32.as_ref()?),
                    ),
                    IoLeaf::ParseF64 => (
                        "double",
                        format!("{}({span}, &value)", io.parse_f64.as_ref()?),
                    ),
                    _ => unreachable!(),
                };
                let value = format!("({})value", self.c_type(&ok_field.ty));
                let ok = self.std_result(id, Ok(&value))?;
                let invalid = self.std_result(id, Err("Invalid"))?;
                let range = self.std_result(id, Err("OutOfRange"))?;
                Some(vec![
                    format!("{storage} value = 0;"),
                    format!("switch ({call}) {{"),
                    format!("case 0: return {ok};"),
                    format!("case 2: return {range};"),
                    format!("default: return {invalid};"),
                    "}".into(),
                ])
            }
            _ => None,
        }
    }
}
