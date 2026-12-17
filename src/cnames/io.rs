use super::{NamePosition, NameRegistry};
use crate::reachability::IoRuntimeNeeds;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct IoNames {
    pub write_bytes: Option<String>,
    pub flush: Option<String>,
    pub write_signed: Option<String>,
    pub write_unsigned: Option<String>,
    pub write_bool: Option<String>,
    pub write_newline: Option<String>,
    pub validate_utf8: Option<String>,
    pub float_digits: Option<String>,
    pub write_f32: Option<String>,
    pub write_f64: Option<String>,
    pub fmt_sink: Option<String>,
    pub fmt_put: Option<String>,
    pub fmt_pad: Option<String>,
    pub fmt_drain: Option<String>,
    pub fmt_int: Option<String>,
    pub fmt_text: Option<String>,
    pub fmt_float: Option<String>,
    pub fmt_float_aux: Vec<(&'static str, String)>,
    pub float_digits_aux: Vec<(&'static str, String)>,
}

impl IoNames {
    pub(super) fn allocate(needs: IoRuntimeNeeds, registry: &mut NameRegistry) -> Self {
        if !needs.needs_any() {
            return Self::default();
        }
        let mut helper =
            |needed: bool, base| needed.then(|| registry.allocate(base, NamePosition::FileScope));
        Self {
            write_bytes: helper(needs.write_bytes, "cytlus_io_write_bytes"),
            flush: helper(needs.flush, "cytlus_io_flush"),
            write_signed: helper(needs.signed_fmt, "cytlus_io_write_signed"),
            write_unsigned: helper(needs.unsigned_fmt, "cytlus_io_write_unsigned"),
            write_bool: helper(needs.bool_fmt, "cytlus_io_write_bool"),
            write_newline: helper(needs.newline, "cytlus_io_write_newline"),
            validate_utf8: helper(needs.utf8_validate, "cytlus_io_validate_utf8"),
            float_digits: helper(needs.f32_fmt || needs.f64_fmt, "cytlus_io_float_digits"),
            write_f32: helper(needs.f32_fmt, "cytlus_io_write_f32"),
            write_f64: helper(needs.f64_fmt, "cytlus_io_write_f64"),
            fmt_sink: helper(needs.format_core, "cytlus_io_fmt_sink"),
            fmt_put: helper(needs.format_put, "cytlus_io_fmt_put"),
            fmt_pad: helper(needs.format_pad, "cytlus_io_fmt_pad"),
            fmt_drain: helper(needs.format_stream, "cytlus_io_fmt_drain"),
            fmt_int: helper(needs.format_int, "cytlus_io_fmt_int"),
            fmt_text: helper(needs.format_text, "cytlus_io_fmt_text"),
            fmt_float: helper(needs.format_float, "cytlus_io_fmt_float"),
            fmt_float_aux: if needs.format_float {
                [
                    "big",
                    "ratio",
                    "mul",
                    "cmp",
                    "sub",
                    "scale",
                    "normalize",
                    "decimal",
                    "increment",
                    "round",
                    "exponent",
                    "span",
                ]
                .into_iter()
                .map(|suffix| {
                    let base = format!("cytlus_io_fmt_float_{suffix}");
                    (suffix, registry.allocate(&base, NamePosition::FileScope))
                })
                .collect()
            } else {
                Vec::new()
            },
            float_digits_aux: if needs.f32_fmt || needs.f64_fmt {
                [
                    "big", "set", "shift", "mul", "pow10", "cmp", "add", "sub", "generate",
                    "format",
                ]
                .into_iter()
                .map(|suffix| {
                    let base = format!("cytlus_io_float_digits_{suffix}");
                    (suffix, registry.allocate(&base, NamePosition::FileScope))
                })
                .collect()
            } else {
                Vec::new()
            },
        }
    }

    // Hosted already includes stdio.h. Explicit flush needs no descriptor operations.
    pub(crate) fn headers(&self) -> &'static [&'static str] {
        if self.write_bytes.is_some() {
            &[
                "#ifdef _WIN32",
                "#include <limits.h>",
                "#include <io.h>",
                "#include <fcntl.h>",
                "#endif",
            ]
        } else {
            &[]
        }
    }
}

// stdio and limits already have policies. Include CRT aliases without leading
// underscores as well: these are valid source names until the writer is needed.
pub(crate) fn io_header_conflict(name: &str, position: NamePosition) -> bool {
    const MACROS: &[&str] = &[
        "F_OK",
        "X_OK",
        "W_OK",
        "R_OK",
        "_O_BINARY",
        "O_RDONLY",
        "O_WRONLY",
        "O_RDWR",
        "O_APPEND",
        "O_CREAT",
        "O_TRUNC",
        "O_EXCL",
        "O_TEXT",
        "O_BINARY",
        "O_RAW",
        "O_TEMPORARY",
        "O_NOINHERIT",
        "O_SEQUENTIAL",
        "O_RANDOM",
        "O_ACCMODE",
    ];
    const FUNCTIONS: &[&str] = &[
        "_fileno",
        "_dup",
        "_setmode",
        "_write",
        "_close",
        "access",
        "chmod",
        "chsize",
        "close",
        "creat",
        "creat64",
        "dup",
        "dup2",
        "eof",
        "filelength",
        "isatty",
        "locking",
        "lseek",
        "lseek64",
        "mktemp",
        "open",
        "open64",
        "read",
        "setmode",
        "sopen",
        "tell",
        "umask",
        "unlink",
        "write",
    ];
    MACROS.contains(&name)
        || (position != NamePosition::Member && matches!(name, "off_t" | "off64_t"))
        || (position == NamePosition::FileScope && FUNCTIONS.contains(&name))
}
