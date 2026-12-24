use crate::cnames::StringNames;
use std::fmt::Write;

#[derive(Clone, Copy)]
pub(super) struct StringHelperNeeds {
    pub eq: bool,
    pub compare: bool,
    pub next_char: bool,
    pub at_signed: bool,
    pub at_unsigned: bool,
    pub c_string: bool,
}

/// 文字列の型定義と、使う演算のhelperを組み立てます。
///
/// helperはtrap入口より後、struct定義より前に置かれます。`cytlus_str` を値として持つ
/// struct・配列wrapperより先に完全型が必要なためです。
pub(super) fn string_support(
    names: &StringNames,
    needs: StringHelperNeeds,
    trap: Option<&str>,
) -> Vec<String> {
    let StringNames {
        ty,
        bytes,
        len,
        left,
        right,
        value,
        index,
        ..
    } = names;
    let mut parts = vec![format!(
        "typedef struct {ty} {{ const unsigned char *{bytes}; i64 {len}; }} {ty};"
    )];
    if let Some(sub) = &names.substring {
        let helper = &sub.helper;
        let (input, start, end, view) = (value, left, right, index);
        parts.push(format!(
            "static int {helper}({ty} {input}, i64 {start}, i64 {end}, {ty} *{view}) {{\n    \
             if ({start} < 0 || {start} > {end} || {end} > {input}.{len}) {{ return 1; }}\n    \
             if (({start} < {input}.{len} && ({input}.{bytes}[{start}] & 0xc0) == 0x80) ||\n        \
                 ({end} < {input}.{len} && ({input}.{bytes}[{end}] & 0xc0) == 0x80)) {{ return 2; }}\n    \
             {view}->{bytes} = {start} == 0 ? {input}.{bytes} : {input}.{bytes} + {start};\n    \
             {view}->{len} = {end} - {start};\n    \
             return 0;\n}}"
        ));
    }
    if let Some(next) = names.next_char.as_ref().filter(|_| needs.next_char) {
        parts.push(match &names.checked_next_char {
            Some(checked) => checked_next_char_helper(
                names,
                next,
                checked,
                trap.expect("checked text decoding implies the trap entry"),
            ),
            None => next_char_helper(names, next),
        });
    }
    if let Some(eq) = names.eq.as_ref().filter(|_| needs.eq) {
        parts.push(format!(
            "static bool {eq}({ty} {left}, {ty} {right}) {{\n    \
             if ({left}.{len} != {right}.{len}) {{ return false; }}\n    \
             for (i64 {index} = 0; {index} < {left}.{len}; {index} = {index} + 1) {{\n        \
             if ({left}.{bytes}[{index}] != {right}.{bytes}[{index}]) {{ return false; }}\n    \
             }}\n    \
             return true;\n}}"
        ));
    }
    if let Some(compare) = names.compare.as_deref().filter(|_| needs.compare) {
        parts.push(order_helper(names, compare));
    }
    let trap = || trap.expect("a string index implies the trap entry");
    if let Some(at) = names.at_signed.as_ref().filter(|_| needs.at_signed) {
        let trap = trap();
        parts.push(format!(
            "static u8 {at}({ty} {value}, i64 {index}) {{\n    \
             if ({index} < 0 || {index} >= {value}.{len}) {{ {trap}(); }}\n    \
             return {value}.{bytes}[{index}];\n}}"
        ));
    }
    if let Some(at) = names.at_unsigned.as_ref().filter(|_| needs.at_unsigned) {
        let trap = trap();
        parts.push(format!(
            "static u8 {at}({ty} {value}, u64 {index}) {{\n    \
             if ({index} >= (u64){value}.{len}) {{ {trap}(); }}\n    \
             return {value}.{bytes}[{index}];\n}}"
        ));
    }
    if let Some(check) = names.c_string.as_ref().filter(|_| needs.c_string) {
        let trap = trap();
        parts.push(format!(
            "static {ty} {check}({ty} {value}) {{\n    \
             for (i64 {index} = 0; {index} < {value}.{len}; {index} = {index} + 1) {{\n        \
             if ({value}.{bytes}[{index}] == 0) {{ {trap}(); }}\n    \
             }}\n    \
             return {value};\n}}"
        ));
    }
    parts
}

pub(super) fn byte_view_helper(
    names: &StringNames,
    slice_type: &str,
    (data, length): (&str, &str),
) -> String {
    let StringNames {
        ty,
        bytes,
        len,
        value,
        ..
    } = names;
    let helper = names
        .bytes_view
        .as_deref()
        .expect("the byte view helper is named");
    format!(
        "static {slice_type} {helper}({ty} {value}) {{\n    \
         return ({slice_type}){{ .{data} = {value}.{bytes}, .{length} = {value}.{len} }};\n}}"
    )
}

/// 文字列リテラルを、`char` の符号や規格版のtrigraphに依存しないC式にします。
///
/// 印字可能ASCIIはそのまま出し、`?` はtrigraphを作らないよう常にエスケープします。
/// `$` `@` `` ` `` はC17までの基本ソース文字集合に無いので、他のbyteと同じく固定3桁の
/// 8進にします。8進は後続の数字と結合しません。
pub(super) fn escaped_bytes(bytes: &[u8]) -> String {
    let mut text = String::new();
    for &byte in bytes {
        match byte {
            b'"' => text.push_str("\\\""),
            b'\\' => text.push_str("\\\\"),
            b'?' => text.push_str("\\?"),
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b'\t' => text.push_str("\\t"),
            b'$' | b'@' | b'`' => {
                write!(text, "\\{byte:03o}").expect("writing to a String cannot fail")
            }
            b' '..=b'~' => text.push(char::from(byte)),
            other => write!(text, "\\{other:03o}").expect("writing to a String cannot fail"),
        }
    }
    text
}

pub(super) fn string_literal(value: &str, names: &StringNames) -> String {
    let text = escaped_bytes(value.as_bytes());
    format!(
        "({}){{ (const unsigned char *)\"{text}\", {} }}",
        names.ty,
        value.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn names() -> StringNames {
        StringNames {
            checked_next_char: None,
            owned_view: None,
            substring: None,
            ty: "cytlus_str".to_string(),
            bytes: "cytlus_bytes".to_string(),
            len: "cytlus_len".to_string(),
            eq: None,
            compare: None,
            next_char: None,
            scalar: Some("cytlus_str_scalar".to_string()),
            remaining: Some("cytlus_str_remaining".to_string()),
            at_signed: None,
            at_unsigned: None,
            bytes_view: None,
            c_string: None,
            left: "cytlus_str_left".to_string(),
            right: "cytlus_str_right".to_string(),
            value: "cytlus_str_value".to_string(),
            index: "cytlus_str_index".to_string(),
        }
    }

    #[test]
    fn every_byte_value_has_a_portable_spelling() {
        let all: String = (0u8..=127).map(char::from).collect();
        let literal = string_literal(&all, &names());
        let body = literal
            .split_once('"')
            .and_then(|(_, rest)| rest.rsplit_once('"'))
            .map(|(body, _)| body)
            .unwrap();
        assert!(body.chars().all(|ch| (' '..='~').contains(&ch)), "{body}");
        assert!(!body.contains("??"), "{body}");
        assert!(!body.contains(['$', '@', '`']), "{body}");
        assert!(literal.ends_with(", 128 }"), "{literal}");
    }

    #[test]
    fn octal_escapes_do_not_absorb_following_digits() {
        assert_eq!(
            string_literal("\u{0}7\u{7f}", &names()),
            "(cytlus_str){ (const unsigned char *)\"\\0007\\177\", 3 }"
        );
    }
}

#[cfg(test)]
#[path = "strings_order_tests.rs"]
mod order_tests;

pub(super) fn order_helper(names: &StringNames, helper: &str) -> String {
    let StringNames {
        ty,
        bytes,
        len,
        left,
        right,
        index,
        ..
    } = names;
    format!(
        "static int {helper}({ty} {left}, {ty} {right}) {{\n    \
         for (i64 {index} = 0; {index} < {left}.{len} && {index} < {right}.{len}; {index} = {index} + 1) {{\n        \
         if ({left}.{bytes}[{index}] < {right}.{bytes}[{index}]) {{ return -1; }}\n        \
         if ({left}.{bytes}[{index}] > {right}.{bytes}[{index}]) {{ return 1; }}\n    \
         }}\n    \
         if ({left}.{len} < {right}.{len}) {{ return -1; }}\n    \
         if ({left}.{len} > {right}.{len}) {{ return 1; }}\n    \
         return 0;\n}}"
    )
}

#[cfg(test)]
#[path = "strings_next_tests.rs"]
mod next_tests;

/// Decodes one scalar at a valid, nonempty UTF-8 character position.
/// The caller checks index < len; UTF-8 validity is a string invariant.
pub(super) fn next_char_helper(names: &StringNames, helper: &str) -> String {
    let StringNames {
        ty,
        bytes,
        value,
        index,
        ..
    } = names;
    let scalar = names
        .scalar
        .as_deref()
        .expect("the decoder scalar is named");
    let remaining = names
        .remaining
        .as_deref()
        .expect("the decoder counter is named");
    format!(
        "static u32 {helper}({ty} {value}, i64 *{index}) {{\n    \
         u32 {scalar} = {value}.{bytes}[*{index}];\n    \
         *{index} = *{index} + 1;\n    \
         if ({scalar} < 0x80u) {{ return {scalar}; }}\n    \
         unsigned int {remaining};\n    \
         if ({scalar} < 0xE0u) {{ {scalar} = {scalar} & 0x1Fu; {remaining} = 1; }}\n    \
         else if ({scalar} < 0xF0u) {{ {scalar} = {scalar} & 0x0Fu; {remaining} = 2; }}\n    \
         else {{ {scalar} = {scalar} & 0x07u; {remaining} = 3; }}\n    \
         while ({remaining} != 0) {{\n        \
         {scalar} = ({scalar} << 6) | ({value}.{bytes}[*{index}] & 0x3Fu);\n        \
         *{index} = *{index} + 1;\n        \
         {remaining} = {remaining} - 1;\n    \
         }}\n    \
         return {scalar};\n}}"
    )
}

fn checked_next_char_helper(
    names: &StringNames,
    helper: &str,
    checked: &crate::cnames::OwnedStringNames,
    trap: &str,
) -> String {
    let StringNames {
        ty,
        bytes,
        len,
        value,
        index,
        ..
    } = names;
    let scalar = names
        .scalar
        .as_deref()
        .expect("the decoder scalar is named");
    let remaining = names
        .remaining
        .as_deref()
        .expect("the decoder counter is named");
    let crate::cnames::OwnedStringNames { minimum, byte } = checked;
    format!(
        "static u32 {helper}({ty} {value}, i64 *{index}) {{\n    \
         u32 {scalar} = {value}.{bytes}[*{index}];\n    \
         *{index} = *{index} + 1;\n    \
         if ({scalar} < 0x80u) {{ return {scalar}; }}\n    \
         if ({scalar} < 0xC2u || {scalar} > 0xF4u) {{ {trap}(); }}\n    \
         unsigned int {remaining};\n    \
         u32 {minimum};\n    \
         if ({scalar} < 0xE0u) {{ {scalar} = {scalar} & 0x1Fu; {remaining} = 1; {minimum} = 0x80u; }}\n    \
         else if ({scalar} < 0xF0u) {{ {scalar} = {scalar} & 0x0Fu; {remaining} = 2; {minimum} = 0x800u; }}\n    \
         else {{ {scalar} = {scalar} & 0x07u; {remaining} = 3; {minimum} = 0x10000u; }}\n    \
         while ({remaining} != 0) {{\n        \
         if (*{index} >= {value}.{len}) {{ {trap}(); }}\n        \
         unsigned int {byte} = {value}.{bytes}[*{index}];\n        \
         if (({byte} & 0xC0u) != 0x80u) {{ {trap}(); }}\n        \
         {scalar} = ({scalar} << 6) | ({byte} & 0x3Fu);\n        \
         *{index} = *{index} + 1;\n        \
         {remaining} = {remaining} - 1;\n    \
         }}\n    \
         if ({scalar} < {minimum} || ({scalar} >= 0xD800u && {scalar} <= 0xDFFFu) || {scalar} > 0x10FFFFu) {{ {trap}(); }}\n    \
         return {scalar};\n}}"
    )
}
