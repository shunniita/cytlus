use std::borrow::Cow;
use std::fmt::Write;

// C99〜C17 で UTF-8 の識別子をそのまま受け付けるかは処理系定義なので、生成 C の名前は ASCII に限る。
pub(super) fn is_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    characters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub(crate) fn encode_generated_identifier(base: &str) -> Cow<'_, str> {
    if is_identifier(base) {
        return Cow::Borrowed(base);
    }

    let mut encoded = String::with_capacity(base.len());
    for character in base.chars() {
        if character.is_ascii_alphanumeric() || character == '_' {
            encoded.push(character);
        } else {
            write!(encoded, "_u{:X}_", u32::from(character))
                .expect("writing to a String cannot fail");
        }
    }
    Cow::Owned(encoded)
}
