fn identifier_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn directive_end(source: &[u8], mut index: usize) -> usize {
    while let Some(offset) = source[index..].iter().position(|&byte| byte == b'\n') {
        let newline = index + offset;
        if !source[..newline].ends_with(b"\\") && !source[..newline].ends_with(b"\\\r") {
            return newline;
        }
        index = newline + 1;
    }
    source.len()
}

fn quoted_end(source: &[u8], mut index: usize, quote: u8) -> usize {
    while let Some(&byte) = source.get(index) {
        index += 1;
        match byte {
            b'\\' => index = (index + 1).min(source.len()),
            byte if byte == quote => break,
            _ => {}
        }
    }
    index
}

fn hex_float_width(token: &str) -> Option<bool> {
    let number = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))?;
    let (mantissa, exponent) = number.split_once(['p', 'P'])?;
    let narrow = exponent.ends_with(['f', 'F']);
    let exponent = if narrow {
        &exponent[..exponent.len() - 1]
    } else {
        exponent
    };
    let digits = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    (mantissa.bytes().any(|byte| byte.is_ascii_hexdigit())
        && mantissa
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'.')
        && mantissa.matches('.').count() <= 1
        && !digits.is_empty()
        && digits.bytes().all(|byte| byte.is_ascii_digit()))
    .then_some(narrow)
}

pub fn emitted_widths(output: &str) -> (bool, bool) {
    let source = output.as_bytes();
    let mut seen = (false, false);
    let mut index = 0;
    let mut line_has_code = false;
    while let Some(&byte) = source.get(index) {
        if byte.is_ascii_whitespace() {
            line_has_code &= byte != b'\n';
            index += 1;
            continue;
        }
        let rest = &source[index..];
        if (byte == b'#' && !line_has_code) || rest.starts_with(b"//") {
            index = if byte == b'#' {
                directive_end(source, index)
            } else {
                index
                    + rest
                        .iter()
                        .position(|&byte| byte == b'\n')
                        .unwrap_or(rest.len())
            };
            continue;
        }
        if rest.starts_with(b"/*") {
            let len = rest[2..]
                .windows(2)
                .position(|end| end == b"*/")
                .map_or(rest.len(), |end| end + 4);
            line_has_code &= !rest[..len].contains(&b'\n');
            index += len;
            continue;
        }
        if !line_has_code {
            let line_end = rest
                .iter()
                .position(|&byte| byte == b'\n')
                .unwrap_or(rest.len());
            let line = output[index..index + line_end].trim_end();
            if matches!(line, "typedef float f32;" | "typedef double f64;") {
                index += line_end;
                continue;
            }
        }
        line_has_code = true;
        if matches!(byte, b'"' | b'\'') {
            index = quoted_end(source, index + 1, byte);
            continue;
        }
        if !identifier_byte(byte) {
            index += 1;
            continue;
        }
        let start = index;
        let number = byte.is_ascii_digit();
        index += 1;
        while let Some(&next) = source.get(index) {
            let signed_exponent = matches!(next, b'+' | b'-')
                && matches!(source[index - 1], b'p' | b'P' | b'e' | b'E');
            if !(identifier_byte(next) || number && (next == b'.' || signed_exponent)) {
                break;
            }
            index += 1;
        }
        let token = &output[start..index];
        match token {
            "f32" | "float" => seen.0 = true,
            "f64" | "double" => seen.1 = true,
            _ if number => match hex_float_width(token) {
                Some(true) => seen.0 = true,
                Some(false) => seen.1 = true,
                None => {}
            },
            _ => {}
        }
    }
    seen
}

pub fn assert_width_checks(output: &str, context: &str) {
    let (narrow, wide) = emitted_widths(output);
    for (width, used) in [("f32", narrow), ("f64", wide)] {
        let diagnostic = format!("#error \"Cytlus {width} requires ");
        let guards = output
            .lines()
            .filter(|line| line.starts_with(&diagnostic))
            .count();
        assert_eq!(guards, usize::from(used), "{context}: {width}\n{output}");
    }
    assert_eq!(
        output
            .lines()
            .filter(|line| *line == "#include <float.h>")
            .count(),
        usize::from(narrow || wide),
        "{context}\n{output}"
    );
}
