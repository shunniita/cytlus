use std::collections::BTreeSet;

use super::{CodeGenerator, c_base_type};
use crate::ast::FunctionDef;
use crate::creserved;
use crate::types::{CIntKind, FunctionId, ResolvedType, StructId, TypeDefinition};
use crate::validated::ValidatedProgram;

#[derive(Default)]
struct HeaderTypes {
    structs: BTreeSet<StructId>,
    opaque: BTreeSet<String>,
    stdint: bool,
    stdbool: bool,
    stddef: bool,
}

impl HeaderTypes {
    fn of_exports(exports: &[(FunctionId, &FunctionDef)], validated: &ValidatedProgram) -> Self {
        let mut types = Self::default();
        for (id, _) in exports {
            let signature = validated.function_signature(*id);
            types.collect(&signature.return_type, validated);
            for parameter in &signature.params {
                types.collect(&parameter.ty, validated);
            }
        }
        // 長さは本体の署名に現れないので、`size_t` に必要なヘッダーをここで集める。
        for cast in validated.received_length_casts() {
            types.collect(&cast.source, validated);
        }
        types
    }

    fn collect(&mut self, ty: &ResolvedType, validated: &ValidatedProgram) {
        match ty {
            ResolvedType::Int { .. } => self.stdint = true,
            ResolvedType::Bool => self.stdbool = true,
            ResolvedType::CInt(CIntKind::SizeT) => self.stddef = true,
            ResolvedType::Struct(id) if self.structs.insert(*id) => {
                for field in validated.struct_fields(*id) {
                    self.collect(&field.ty, validated);
                }
            }
            ResolvedType::Slice { element, .. } => self.collect(element, validated),
            ResolvedType::OpaqueHandle(id) => {
                self.opaque.insert(validated.opaque_name(*id).to_owned());
            }
            ResolvedType::Unit
            | ResolvedType::Float(_)
            | ResolvedType::CInt(_)
            | ResolvedType::Struct(_) => {}
            _ => unreachable!("validated exports contain only C ABI types"),
        }
    }
}

impl CodeGenerator<'_> {
    pub(crate) fn generate_export_header(&self) -> String {
        let exports: Vec<_> = self
            .validated
            .defined_functions()
            .filter(|(_, definition)| definition.export.is_some())
            .collect();
        let types = HeaderTypes::of_exports(&exports, self.validated);

        let mut lines = Vec::new();
        for (needed, include) in [
            (types.stdint, "#include <stdint.h>"),
            (types.stdbool, "#include <stdbool.h>"),
            (types.stddef, "#include <stddef.h>"),
        ] {
            if needed {
                lines.push(include.to_owned());
            }
        }
        if !lines.is_empty() {
            lines.push(String::new());
        }
        // C99 では同じ `typedef` を2回書けないので、利用者のヘッダーと併用できるタグだけを宣言する。
        for name in &types.opaque {
            lines.push(format!("struct {name};"));
        }
        if !types.opaque.is_empty() {
            lines.push(String::new());
        }
        for definition in self.validated.type_definitions() {
            if let TypeDefinition::Struct(id) = definition
                && types.structs.contains(id)
            {
                lines.extend(self.format_struct(*id, |ty| self.header_type(ty)));
                lines.push(String::new());
            }
        }
        let parameter_name: fn(&str) -> &str = if types.stdint {
            omit_type_name
        } else {
            |name| name
        };
        for (id, definition) in exports {
            let c_type = |ty: &ResolvedType| self.header_type(ty);
            let signature = if self.names.export_entry(id).is_some() {
                self.format_entry_signature(id, definition, c_type, parameter_name)
            } else {
                self.format_signature_with_type(id, &definition.params, c_type, parameter_name)
            };
            lines.push(format!("{signature};"));
        }
        let body = if lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", lines.join("\n"))
        };
        let hash = body.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
        let guard = unused_guard(&body, &format!("CYTLUS_EH_{hash:016X}"));
        format!("#ifndef {guard}\n#define {guard}\n{body}#endif\n")
    }

    fn header_type(&self, ty: &ResolvedType) -> String {
        let base = c_base_type(ty, self.validated, &self.names);
        if matches!(ty, ResolvedType::Int { .. } | ResolvedType::Float(_)) {
            creserved::TYPEDEFS
                .iter()
                .find(|typedef| typedef.alias == base)
                .expect("a scalar C alias has a prelude typedef")
                .source
                .to_owned()
        } else {
            base
        }
    }
}

/// `<stdint.h>` の型名と同じ仮引数名は、後ろの仮引数の型を隠すので書きません。
fn omit_type_name(name: &str) -> &str {
    if creserved::TYPEDEFS.iter().any(|ty| ty.source == name) {
        ""
    } else {
        name
    }
}

fn unused_guard(body: &str, base: &str) -> String {
    let identifiers: BTreeSet<_> = body
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .collect();
    let mut candidate = base.to_owned();
    let mut suffix = 0_u64;
    while identifiers.contains(candidate.as_str()) {
        suffix += 1;
        candidate = format!("{base}_{suffix}");
    }
    candidate
}

#[cfg(test)]
mod tests {
    use crate::modules::InMemoryModuleSource;
    use crate::{TargetProfile, compile_program, compile_program_with_header};

    const PROFILES: [TargetProfile; 2] = [TargetProfile::Hosted, TargetProfile::Freestanding];

    fn sources(source: &str) -> InMemoryModuleSource {
        let mut sources = InMemoryModuleSource::new();
        sources.add_file("root.cyt", source);
        sources
    }

    fn body(header: &str) -> &str {
        let after_guard = header.splitn(3, '\n').nth(2).unwrap();
        after_guard.strip_suffix("#endif\n").unwrap()
    }

    #[test]
    fn export_header_scalar_types_and_void_preserve_c_in_both_profiles() {
        let types = [
            ("i8", "int8_t"),
            ("i16", "int16_t"),
            ("i32", "int32_t"),
            ("i64", "int64_t"),
            ("u8", "uint8_t"),
            ("u16", "uint16_t"),
            ("u32", "uint32_t"),
            ("u64", "uint64_t"),
            ("bool", "bool"),
            ("f32", "float"),
            ("f64", "double"),
            ("c_char", "char"),
            ("c_schar", "signed char"),
            ("c_uchar", "unsigned char"),
            ("c_short", "short"),
            ("c_ushort", "unsigned short"),
            ("c_int", "int"),
            ("c_uint", "unsigned int"),
            ("c_long", "long"),
            ("c_ulong", "unsigned long"),
            ("c_longlong", "long long"),
            ("c_ulonglong", "unsigned long long"),
            ("size_t", "size_t"),
        ];
        let mut source = "fn main() -> i32 { return 0; } #[export] fn idle() {} #[export] fn explicit() -> Unit {}".to_owned();
        let mut expected = "#include <stdint.h>\n#include <stdbool.h>\n#include <stddef.h>\n\nvoid idle(void);\nvoid explicit(void);\n".to_owned();
        for (index, (cytlus, c)) in types.into_iter().enumerate() {
            source.push_str(&format!(
                "#[export] fn identity{index}(value: {cytlus}) -> {cytlus} {{ return value; }}"
            ));
            expected.push_str(&format!("{c} identity{index}({c} value);\n"));
        }
        let sources = sources(&source);
        for profile in PROFILES {
            let output = compile_program_with_header("root.cyt", &sources, profile).unwrap();
            assert_eq!(body(&output.header), expected);
            assert_eq!(
                output.c,
                compile_program("root.cyt", &sources, profile).unwrap()
            );
            assert_eq!(
                output.header,
                compile_program_with_header("root.cyt", &sources, profile)
                    .unwrap()
                    .header
            );
        }
    }

    #[test]
    fn export_header_parameter_names_do_not_hide_stdint_typedefs() {
        let sources = sources(
            "#[export] fn add(int32_t: i32, right: i32) -> i32 { return int32_t + right; }",
        );
        for profile in PROFILES {
            let output = compile_program_with_header("root.cyt", &sources, profile).unwrap();
            assert_eq!(
                body(&output.header),
                "#include <stdint.h>\n\nint32_t add(int32_t, int32_t right);\n"
            );
            assert!(output.c.contains("i32 add(i32 int32_t, i32 right)"));
            assert_eq!(
                output.c,
                compile_program("root.cyt", &sources, profile).unwrap()
            );
        }
    }

    #[test]
    fn export_header_dependency_layout_and_private_module_exports_only() {
        let mut sources = sources("import child; fn main() -> i32 { return 0; }");
        sources.add_file("child.cyt", r#"
            #[repr(C)] struct Outer { inner: Inner, count: u64, weight: f64 }
            #[repr(C)] struct Inner { flag: bool, value: i16 }
            #[repr(C)] struct Unused { spare: u8 }
            struct Helper { data: i32 }
            extern "C" fn foreign(value: i32) -> i32;
            #[callback] fn callback(value: c_int) -> c_int { return value; }
            fn ordinary(value: f32) -> f32 { return value; }
            #[export] fn exchange(value: Outer, increment: i32, length: size_t) -> Outer { return value; }
            #[export] fn make_inner(value: Inner) -> Inner { return value; }
        "#);
        let expected = concat!(
            "#include <stdint.h>\n#include <stdbool.h>\n#include <stddef.h>\n\n",
            "typedef struct Inner {\n    bool flag;\n    int16_t value;\n} Inner;\n\n",
            "typedef struct Outer {\n    Inner inner;\n    uint64_t count;\n    double weight;\n} Outer;\n\n",
            "Outer exchange(Outer value, int32_t increment, size_t length);\n",
            "Inner make_inner(Inner value);\n",
        );
        for profile in PROFILES {
            let output = compile_program_with_header("root.cyt", &sources, profile).unwrap();
            assert_eq!(body(&output.header), expected);
            assert_eq!(
                output.c,
                compile_program("root.cyt", &sources, profile).unwrap()
            );
        }
    }

    #[test]
    fn export_header_empty_and_minimal_standard_includes() {
        for (source, expected) in [
            ("fn helper() {}", ""),
            (
                "#[export] fn ready() -> bool { return true; }",
                "#include <stdbool.h>\n\nbool ready(void);\n",
            ),
            (
                "#[export] fn real(value: f64) -> f32 { return 1.0; }",
                "float real(double value);\n",
            ),
            (
                "#[export] fn native(value: c_long) -> c_long { return value; }",
                "long native(long value);\n",
            ),
            (
                "#[export] fn count(value: size_t) -> size_t { return value; }",
                "#include <stddef.h>\n\nsize_t count(size_t value);\n",
            ),
            (
                "#[export] fn fixed(value: u64) -> u64 { return value; }",
                "#include <stdint.h>\n\nuint64_t fixed(uint64_t value);\n",
            ),
        ] {
            let sources = sources(&format!("{source} fn main() -> i32 {{ return 0; }}"));
            for profile in PROFILES {
                let output = compile_program_with_header("root.cyt", &sources, profile).unwrap();
                assert_eq!(body(&output.header), expected);
                let guard = output
                    .header
                    .lines()
                    .next()
                    .unwrap()
                    .strip_prefix("#ifndef CYTLUS_EH_")
                    .unwrap();
                assert_eq!(guard.len(), 16);
                assert!(guard.bytes().all(|b| b.is_ascii_hexdigit()));
                assert_eq!(
                    output.header.lines().nth(1).unwrap(),
                    format!("#define CYTLUS_EH_{guard}")
                );
                assert_eq!(
                    output.c,
                    compile_program("root.cyt", &sources, profile).unwrap()
                );
            }
        }
    }

    #[test]
    fn export_header_validation_failures_match_legacy() {
        for source in [
            "#[export] fn wrong(value: str) {}",
            "fn main(value: i32) -> i32 { return value; }",
            "#[export] fn CHAR_BIT() {} fn main() -> i32 { return 0; }",
            "import absent; fn main() -> i32 { return 0; }",
        ] {
            let sources = sources(source);
            for profile in PROFILES {
                let old = compile_program("root.cyt", &sources, profile);
                let new = compile_program_with_header("root.cyt", &sources, profile);
                match (old, new) {
                    (Err(old), Err(new)) => assert_eq!(old.diagnostics, new.diagnostics),
                    (Ok(old), Ok(new)) => assert_eq!(old, new.c),
                    _ => panic!("header API changed validation for {source:?}, {profile:?}"),
                }
            }
        }
    }

    #[test]
    fn export_header_does_not_mark_body_float_usage_or_change_generation() {
        let sources = sources("#[export] fn real(value: f32) -> f64 { return 1.0; }");
        let loaded = crate::modules::load_program("root.cyt", &sources).unwrap();
        let validated = crate::validated::validate_program(&loaded.program).unwrap();
        for profile in PROFILES {
            let mut generator = super::CodeGenerator::with_profile(&validated, profile);
            let header = generator.generate_export_header();
            assert_eq!(body(&header), "double real(float value);\n");
            assert!(!generator.float_use.get().f32);
            assert!(!generator.float_use.get().f64);
            assert!(generator.output.is_empty());
            assert_eq!(generator.generate_export_header(), header);
            assert_eq!(
                generator.generate(),
                super::CodeGenerator::with_profile(&validated, profile).generate()
            );
        }
    }

    #[test]
    fn export_header_guard_uses_fnv1a_and_avoids_identifiers() {
        let output = compile_program_with_header(
            "root.cyt",
            &sources("fn helper() {}"),
            TargetProfile::Freestanding,
        )
        .unwrap();
        assert_eq!(
            output.header,
            "#ifndef CYTLUS_EH_CBF29CE484222325\n#define CYTLUS_EH_CBF29CE484222325\n#endif\n"
        );
        let base = "CYTLUS_EH_0123456789ABCDEF";
        assert_eq!(
            super::unused_guard("CYTLUS_EH_0123456789ABCDEF_1", base),
            base
        );
        assert_eq!(
            super::unused_guard(
                "void CYTLUS_EH_0123456789ABCDEF(void); int CYTLUS_EH_0123456789ABCDEF_1;",
                base
            ),
            format!("{base}_2")
        );
    }
}
