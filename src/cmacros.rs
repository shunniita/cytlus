// Source: ISO/IEC 9899 working drafts read from open-std.org as PDF text (pdftotext):
//   C99 N1256 (library 7.2-7.25, Annex B, future library directions 7.26),
//   C11 N1570 (7.2-7.30, Annex B, 7.31), C17 N2310 (7.2-7.30, Annex B, 7.31),
//   C23 N3220 (7.2-7.32, Annex B, future library directions 7.33).
// Object-like status of each name rests on those texts plus the maintainer's knowledge of the
// header synopses; the PDF text was searched, not read line by line, so a missing row is
// possible. Names covered by a prefix row below are not repeated in the exact table.
//! 標準 header が C のマクロとして定義・予約する名前の判定です。
//!
//! 生成 C では repr(C) struct の名前と field 名が字面のまま出るため、object-like macro と
//! 衝突する名前は C 側で展開されて壊れます。function-like macro は直後に `(` が無ければ
//! 展開されないので、ここには含めません。この表は通常の名前の改名と、固定名の検査にも使います。

/// 標準 header が object-like macro として定義する名前の組です。
///
/// 同じ header・同じ節で定義される名前を `names` にまとめます。`positive` と `negative` は
/// 全行走査テストだけが読みます。
struct ExactRow {
    #[cfg_attr(not(test), allow(dead_code))] // 全行走査testだけが読む
    clause: &'static str,
    #[cfg_attr(not(test), allow(dead_code))] // 全行走査testだけが読む
    header: &'static str,
    names: &'static [&'static str],
    limits: Option<LimitsMacroKind>,
    #[cfg_attr(not(test), allow(dead_code))] // 全行走査testだけが読む
    positive: &'static str,
    #[cfg_attr(not(test), allow(dead_code))] // 全行走査testだけが読む
    negative: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LimitsMacroKind {
    AllDialects,
    TargetConditional,
}

pub(crate) fn limits_macro_kind(name: &str) -> Option<LimitsMacroKind> {
    EXACT
        .iter()
        .find_map(|row| row.limits.filter(|_| row.names.contains(&name)))
}

#[cfg(test)]
mod limits_tests {
    use super::*;

    #[test]
    fn limits_names_distinguish_c99_requirements_from_c23_additions() {
        let common = [
            "CHAR_BIT",
            "SCHAR_MIN",
            "SCHAR_MAX",
            "UCHAR_MAX",
            "CHAR_MIN",
            "CHAR_MAX",
            "MB_LEN_MAX",
            "SHRT_MIN",
            "SHRT_MAX",
            "USHRT_MAX",
            "INT_MIN",
            "INT_MAX",
            "UINT_MAX",
            "LONG_MIN",
            "LONG_MAX",
            "ULONG_MAX",
            "LLONG_MIN",
            "LLONG_MAX",
            "ULLONG_MAX",
        ];
        let conditional = [
            "BOOL_MAX",
            "BOOL_WIDTH",
            "CHAR_WIDTH",
            "SCHAR_WIDTH",
            "UCHAR_WIDTH",
            "SHRT_WIDTH",
            "USHRT_WIDTH",
            "INT_WIDTH",
            "UINT_WIDTH",
            "LONG_WIDTH",
            "ULONG_WIDTH",
            "LLONG_WIDTH",
            "ULLONG_WIDTH",
            "BITINT_MAXWIDTH",
            "__STDC_VERSION_LIMITS_H__",
        ];
        for (kind, names) in [
            (LimitsMacroKind::AllDialects, common.as_slice()),
            (LimitsMacroKind::TargetConditional, conditional.as_slice()),
        ] {
            for name in names {
                assert_eq!(limits_macro_kind(name), Some(kind), "{name}");
                assert!(is_standard_macro_name(name));
            }
        }
        let listed: Vec<_> = EXACT
            .iter()
            .filter(|row| row.header == "<limits.h>")
            .flat_map(|row| row.names.iter())
            .copied()
            .collect();
        assert_eq!(listed.len(), common.len() + conditional.len());
        assert!(
            listed
                .iter()
                .all(|name| common.contains(name) || conditional.contains(name))
        );
        for name in [
            "INT32_MAX",
            "INTMAX_WIDTH",
            "EXIT_FAILURE",
            "CHAR_BIT_extra",
            "LONG_WIDTH_extra",
        ] {
            assert_eq!(limits_macro_kind(name), None, "{name}");
        }
    }
}

macro_rules! exact {
    ($clause:literal, $header:literal, $first:literal $(, $rest:literal)* $(,)?) => {
        ExactRow {
            clause: $clause,
            header: $header,
            names: &[$first $(, $rest)*],
            limits: None,
            positive: $first,
            negative: concat!("q", $first),
        }
    };
}

macro_rules! limits {
    ($kind:ident, $($row:tt)*) => {
        ExactRow {
            limits: Some(LimitsMacroKind::$kind),
            ..exact!($($row)*)
        }
    };
}

/// 接頭辞に続く 1 文字の種別です。
#[derive(Clone, Copy)]
enum Following {
    Upper,
    DigitOrUpper,
    /// 英小文字、`B`、`X`。`PRI`/`SCN` の予約が C99–C17 では小文字と `X`、C23 で `B` も加わる。
    LowerOrBOrX,
}

#[derive(Clone, Copy)]
enum Form {
    Next {
        prefix: &'static str,
        next: Following,
    },
    /// `INT`…`_MAX` のように前後で挟む形。
    Bracketed {
        prefix: &'static str,
        suffix: &'static str,
    },
}

/// future library directions が header の macro 名として予約する形です。
struct PrefixRow {
    #[cfg_attr(not(test), allow(dead_code))] // 全行走査testだけが読む
    clause: &'static str,
    #[cfg_attr(not(test), allow(dead_code))] // 全行走査testだけが読む
    header: &'static str,
    form: Form,
    #[cfg_attr(not(test), allow(dead_code))] // 全行走査testだけが読む
    positive: &'static str,
    #[cfg_attr(not(test), allow(dead_code))] // 全行走査testだけが読む
    negative: &'static str,
}

impl PrefixRow {
    fn matches(&self, name: &str) -> bool {
        match self.form {
            Form::Next { prefix, next } => name
                .strip_prefix(prefix)
                .and_then(|rest| rest.chars().next())
                .is_some_and(|c| match next {
                    Following::Upper => c.is_ascii_uppercase(),
                    Following::DigitOrUpper => c.is_ascii_digit() || c.is_ascii_uppercase(),
                    Following::LowerOrBOrX => c.is_ascii_lowercase() || c == 'B' || c == 'X',
                }),
            Form::Bracketed { prefix, suffix } => name
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.ends_with(suffix)),
        }
    }
}

macro_rules! next {
    ($clause:literal, $header:literal, $prefix:literal, $next:ident, $positive:literal, $negative:literal) => {
        PrefixRow {
            clause: $clause,
            header: $header,
            form: Form::Next {
                prefix: $prefix,
                next: Following::$next,
            },
            positive: $positive,
            negative: $negative,
        }
    };
}

macro_rules! bracketed {
    ($clause:literal, $header:literal, $prefix:literal, $suffix:literal, $positive:literal, $negative:literal) => {
        PrefixRow {
            clause: $clause,
            header: $header,
            form: Form::Bracketed {
                prefix: $prefix,
                suffix: $suffix,
            },
            positive: $positive,
            negative: $negative,
        }
    };
}

const EXACT: &[ExactRow] = &[
    // <assert.h> `assert` は function-like、`NDEBUG` はユーザー定義なので含めない。
    // `static_assert` は C11/C17 では `_Static_assert` へ展開する object-like macro（C23 では keyword）。
    exact!("C11/C17 7.2", "<assert.h>", "static_assert"),
    exact!("C23 7.2", "<assert.h>", "__STDC_VERSION_ASSERT_H__"),
    // <complex.h> `imaginary` と `_Imaginary_I` は虚数型を持つ処理系だけが定義する。
    exact!(
        "C99/C11/C17/C23 7.3",
        "<complex.h>",
        "complex",
        "imaginary",
        "I",
        "_Complex_I",
        "_Imaginary_I"
    ),
    exact!("C23 7.3", "<complex.h>", "__STDC_VERSION_COMPLEX_H__"),
    // <errno.h>
    exact!(
        "C99/C11/C17/C23 7.5",
        "<errno.h>",
        "errno",
        "EDOM",
        "EILSEQ",
        "ERANGE"
    ),
    // <fenv.h>
    exact!(
        "C99/C11/C17/C23 7.6",
        "<fenv.h>",
        "FE_DIVBYZERO",
        "FE_INEXACT",
        "FE_INVALID",
        "FE_OVERFLOW",
        "FE_UNDERFLOW",
        "FE_ALL_EXCEPT",
        "FE_DOWNWARD",
        "FE_TONEAREST",
        "FE_TOWARDZERO",
        "FE_UPWARD",
        "FE_DFL_ENV"
    ),
    exact!(
        "C23 7.6",
        "<fenv.h>",
        "FE_DFL_MODE",
        "FE_DYNAMIC",
        "FE_DEC_DOWNWARD",
        "FE_DEC_TONEAREST",
        "FE_DEC_TONEARESTFROMZERO",
        "FE_DEC_TOWARDZERO",
        "FE_DEC_UPWARD",
        "FE_SNANS_ALWAYS_SIGNAL",
        "__STDC_VERSION_FENV_H__"
    ),
    // <float.h> C23 の `DEC_`/`DECn_` 群は下の接頭辞表が覆う。
    exact!(
        "C99/C11/C17/C23 7.7",
        "<float.h>",
        "FLT_ROUNDS",
        "FLT_EVAL_METHOD",
        "FLT_RADIX",
        "DECIMAL_DIG",
        "FLT_MANT_DIG",
        "DBL_MANT_DIG",
        "LDBL_MANT_DIG",
        "FLT_DIG",
        "DBL_DIG",
        "LDBL_DIG",
        "FLT_MIN_EXP",
        "DBL_MIN_EXP",
        "LDBL_MIN_EXP",
        "FLT_MIN_10_EXP",
        "DBL_MIN_10_EXP",
        "LDBL_MIN_10_EXP",
        "FLT_MAX_EXP",
        "DBL_MAX_EXP",
        "LDBL_MAX_EXP",
        "FLT_MAX_10_EXP",
        "DBL_MAX_10_EXP",
        "LDBL_MAX_10_EXP",
        "FLT_MAX",
        "DBL_MAX",
        "LDBL_MAX",
        "FLT_EPSILON",
        "DBL_EPSILON",
        "LDBL_EPSILON",
        "FLT_MIN",
        "DBL_MIN",
        "LDBL_MIN"
    ),
    exact!(
        "C11/C17/C23 7.7",
        "<float.h>",
        "FLT_DECIMAL_DIG",
        "DBL_DECIMAL_DIG",
        "LDBL_DECIMAL_DIG",
        "FLT_HAS_SUBNORM",
        "DBL_HAS_SUBNORM",
        "LDBL_HAS_SUBNORM",
        "FLT_TRUE_MIN",
        "DBL_TRUE_MIN",
        "LDBL_TRUE_MIN"
    ),
    exact!(
        "C23 7.7",
        "<float.h>",
        "FLT_IS_IEC_60559",
        "DBL_IS_IEC_60559",
        "LDBL_IS_IEC_60559",
        "FLT_NORM_MAX",
        "DBL_NORM_MAX",
        "LDBL_NORM_MAX",
        "FLT_SNAN",
        "DBL_SNAN",
        "LDBL_SNAN",
        "INFINITY",
        "NAN",
        "CR_DECIMAL_DIG",
        "__STDC_VERSION_FLOAT_H__"
    ),
    // <inttypes.h> `PRI*`/`SCN*` は下の接頭辞表が覆う。
    exact!("C23 7.8", "<inttypes.h>", "__STDC_VERSION_INTTYPES_H__"),
    // <iso646.h>
    exact!(
        "C99/C11/C17/C23 7.9",
        "<iso646.h>",
        "and",
        "and_eq",
        "bitand",
        "bitor",
        "compl",
        "not",
        "not_eq",
        "or",
        "or_eq",
        "xor",
        "xor_eq"
    ),
    // <limits.h>
    limits!(
        AllDialects,
        "C99/C11/C17/C23 7.10",
        "<limits.h>",
        "CHAR_BIT",
        "SCHAR_MIN",
        "SCHAR_MAX",
        "UCHAR_MAX",
        "CHAR_MIN",
        "CHAR_MAX",
        "MB_LEN_MAX",
        "SHRT_MIN",
        "SHRT_MAX",
        "USHRT_MAX",
        "INT_MIN",
        "INT_MAX",
        "UINT_MAX",
        "LONG_MIN",
        "LONG_MAX",
        "ULONG_MAX",
        "LLONG_MIN",
        "LLONG_MAX",
        "ULLONG_MAX"
    ),
    limits!(
        TargetConditional,
        "C23 7.10",
        "<limits.h>",
        "BOOL_MAX",
        "BOOL_WIDTH",
        "CHAR_WIDTH",
        "SCHAR_WIDTH",
        "UCHAR_WIDTH",
        "SHRT_WIDTH",
        "USHRT_WIDTH",
        "INT_WIDTH",
        "UINT_WIDTH",
        "LONG_WIDTH",
        "ULONG_WIDTH",
        "LLONG_WIDTH",
        "ULLONG_WIDTH",
        "BITINT_MAXWIDTH",
        "__STDC_VERSION_LIMITS_H__"
    ),
    // <locale.h>
    exact!(
        "C99/C11/C17/C23 7.11",
        "<locale.h>",
        "NULL",
        "LC_ALL",
        "LC_COLLATE",
        "LC_CTYPE",
        "LC_MONETARY",
        "LC_NUMERIC",
        "LC_TIME"
    ),
    // <math.h> `FP_FAST_*D32…` の decimal 群と `HUGE_VAL_Dn` の一部は接頭辞表の `FP_` が覆う。
    exact!(
        "C99/C11/C17/C23 7.12",
        "<math.h>",
        "HUGE_VAL",
        "HUGE_VALF",
        "HUGE_VALL",
        "INFINITY",
        "NAN",
        "FP_INFINITE",
        "FP_NAN",
        "FP_NORMAL",
        "FP_SUBNORMAL",
        "FP_ZERO",
        "FP_FAST_FMA",
        "FP_FAST_FMAF",
        "FP_FAST_FMAL",
        "FP_ILOGB0",
        "FP_ILOGBNAN",
        "MATH_ERRNO",
        "MATH_ERREXCEPT",
        "math_errhandling"
    ),
    exact!(
        "C23 7.12",
        "<math.h>",
        "FP_LLOGB0",
        "FP_LLOGBNAN",
        "FP_INT_UPWARD",
        "FP_INT_DOWNWARD",
        "FP_INT_TOWARDZERO",
        "FP_INT_TONEARESTFROMZERO",
        "FP_INT_TONEAREST",
        "FP_FAST_FADD",
        "FP_FAST_FADDL",
        "FP_FAST_DADDL",
        "FP_FAST_FSUB",
        "FP_FAST_FSUBL",
        "FP_FAST_DSUBL",
        "FP_FAST_FMUL",
        "FP_FAST_FMULL",
        "FP_FAST_DMULL",
        "FP_FAST_FDIV",
        "FP_FAST_FDIVL",
        "FP_FAST_DDIVL",
        "FP_FAST_FFMA",
        "FP_FAST_FFMAL",
        "FP_FAST_DFMAL",
        "FP_FAST_FSQRT",
        "FP_FAST_FSQRTL",
        "FP_FAST_DSQRTL",
        "HUGE_VAL_D32",
        "HUGE_VAL_D64",
        "HUGE_VAL_D128",
        "__STDC_VERSION_MATH_H__"
    ),
    // <setjmp.h> `setjmp` は function-like。
    exact!("C23 7.13", "<setjmp.h>", "__STDC_VERSION_SETJMP_H__"),
    // <signal.h>
    exact!(
        "C99/C11/C17/C23 7.14",
        "<signal.h>",
        "SIG_DFL",
        "SIG_ERR",
        "SIG_IGN",
        "SIGABRT",
        "SIGFPE",
        "SIGILL",
        "SIGINT",
        "SIGSEGV",
        "SIGTERM"
    ),
    // <stdalign.h> C23 では内容が無く、`alignas` と `alignof` はキーワードになった。
    exact!(
        "C11/C17 7.15",
        "<stdalign.h>",
        "alignas",
        "alignof",
        "__alignas_is_defined",
        "__alignof_is_defined"
    ),
    // <stdarg.h> `va_*` は function-like。
    exact!("C23 7.16", "<stdarg.h>", "__STDC_VERSION_STDARG_H__"),
    // <stdatomic.h> `ATOMIC_VAR_INIT` は function-like。
    exact!(
        "C11/C17/C23 7.17",
        "<stdatomic.h>",
        "ATOMIC_BOOL_LOCK_FREE",
        "ATOMIC_CHAR_LOCK_FREE",
        "ATOMIC_CHAR16_T_LOCK_FREE",
        "ATOMIC_CHAR32_T_LOCK_FREE",
        "ATOMIC_WCHAR_T_LOCK_FREE",
        "ATOMIC_SHORT_LOCK_FREE",
        "ATOMIC_INT_LOCK_FREE",
        "ATOMIC_LONG_LOCK_FREE",
        "ATOMIC_LLONG_LOCK_FREE",
        "ATOMIC_POINTER_LOCK_FREE",
        "ATOMIC_FLAG_INIT"
    ),
    exact!(
        "C23 7.17",
        "<stdatomic.h>",
        "ATOMIC_CHAR8_T_LOCK_FREE",
        "__STDC_VERSION_STDATOMIC_H__"
    ),
    // <stdbit.h> `stdc_*` は function-like。
    exact!(
        "C23 7.18",
        "<stdbit.h>",
        "__STDC_ENDIAN_LITTLE__",
        "__STDC_ENDIAN_BIG__",
        "__STDC_ENDIAN_NATIVE__",
        "__STDC_VERSION_STDBIT_H__"
    ),
    // <stdbool.h> C23 では `bool` `true` `false` がキーワードだが、C99–C17 では macro。
    // `__bool_true_false_are_defined` は C23 7.19 にも廃止予定として残る。
    exact!(
        "C99 7.16; C11/C17 7.18",
        "<stdbool.h>",
        "bool",
        "true",
        "false",
        "__bool_true_false_are_defined"
    ),
    // <stdckdint.h> `ckd_*` は function-like。
    exact!("C23 7.20", "<stdckdint.h>", "__STDC_VERSION_STDCKDINT_H__"),
    // <stddef.h> `offsetof` と `unreachable` は function-like。
    exact!("C99 7.17; C11/C17 7.19; C23 7.21", "<stddef.h>", "NULL"),
    exact!("C23 7.21", "<stddef.h>", "__STDC_VERSION_STDDEF_H__"),
    // <stdint.h> `INTn_MAX` などは下の接頭辞表の `INT`/`UINT` 行が覆う。
    exact!(
        "C99 7.18.3; C11/C17 7.20.3; C23 7.22.3",
        "<stdint.h>",
        "PTRDIFF_MIN",
        "PTRDIFF_MAX",
        "SIG_ATOMIC_MIN",
        "SIG_ATOMIC_MAX",
        "SIZE_MAX",
        "WCHAR_MIN",
        "WCHAR_MAX",
        "WINT_MIN",
        "WINT_MAX"
    ),
    exact!(
        "C23 7.22.3",
        "<stdint.h>",
        "PTRDIFF_WIDTH",
        "SIG_ATOMIC_WIDTH",
        "SIZE_WIDTH",
        "WCHAR_WIDTH",
        "WINT_WIDTH",
        "__STDC_VERSION_STDINT_H__"
    ),
    // <stdio.h>
    exact!(
        "C99 7.19.1; C11/C17 7.21.1; C23 7.23.1",
        "<stdio.h>",
        "NULL",
        "_IOFBF",
        "_IOLBF",
        "_IONBF",
        "BUFSIZ",
        "EOF",
        "FOPEN_MAX",
        "FILENAME_MAX",
        "L_tmpnam",
        "SEEK_CUR",
        "SEEK_END",
        "SEEK_SET",
        "TMP_MAX",
        "stderr",
        "stdin",
        "stdout"
    ),
    exact!(
        "C23 7.23.1",
        "<stdio.h>",
        "_PRINTF_NAN_LEN_MAX",
        "__STDC_VERSION_STDIO_H__"
    ),
    // <stdlib.h>
    exact!(
        "C99 7.20; C11/C17 7.22; C23 7.24",
        "<stdlib.h>",
        "NULL",
        "EXIT_FAILURE",
        "EXIT_SUCCESS",
        "RAND_MAX",
        "MB_CUR_MAX"
    ),
    // C23 は `call_once` を <stdlib.h> にも置いたので `ONCE_FLAG_INIT` もここで定義される。
    exact!(
        "C23 7.24",
        "<stdlib.h>",
        "ONCE_FLAG_INIT",
        "__STDC_VERSION_STDLIB_H__"
    ),
    // <stdnoreturn.h> C23 でも `noreturn` は `_Noreturn` へ展開する macro として残る（廃止予定）。
    exact!("C11/C17 7.23; C23 7.25", "<stdnoreturn.h>", "noreturn"),
    // <string.h>
    exact!("C99 7.21; C11/C17 7.24; C23 7.26", "<string.h>", "NULL"),
    exact!("C23 7.26", "<string.h>", "__STDC_VERSION_STRING_H__"),
    // <tgmath.h> 総称 macro は function-like。
    exact!("C23 7.27", "<tgmath.h>", "__STDC_VERSION_TGMATH_H__"),
    // <threads.h> C23 では `thread_local` がキーワード。
    exact!(
        "C11/C17 7.26; C23 7.28",
        "<threads.h>",
        "thread_local",
        "ONCE_FLAG_INIT",
        "TSS_DTOR_ITERATIONS"
    ),
    // <time.h> `TIME_MONOTONIC` `TIME_ACTIVE` `TIME_THREAD_ACTIVE` は処理系が対応する場合だけ。
    exact!(
        "C99 7.23; C11/C17 7.27; C23 7.29",
        "<time.h>",
        "NULL",
        "CLOCKS_PER_SEC"
    ),
    exact!("C11/C17 7.27; C23 7.29", "<time.h>", "TIME_UTC"),
    exact!(
        "C23 7.29",
        "<time.h>",
        "TIME_MONOTONIC",
        "TIME_ACTIVE",
        "TIME_THREAD_ACTIVE",
        "__STDC_VERSION_TIME_H__"
    ),
    // <uchar.h>
    exact!("C23 7.30", "<uchar.h>", "__STDC_VERSION_UCHAR_H__"),
    // <wchar.h>
    exact!(
        "C99 7.24; C11/C17 7.29; C23 7.31",
        "<wchar.h>",
        "NULL",
        "WCHAR_MIN",
        "WCHAR_MAX",
        "WEOF"
    ),
    exact!("C23 7.31", "<wchar.h>", "__STDC_VERSION_WCHAR_H__"),
    // <wctype.h>
    exact!("C99 7.25; C11/C17 7.30; C23 7.32", "<wctype.h>", "WEOF"),
];

const PREFIXES: &[PrefixRow] = &[
    next!(
        "C99 7.26.3; C11/C17 7.31.3; C23 7.33.3",
        "<errno.h>",
        "E",
        DigitOrUpper,
        "EINVAL",
        "Einval"
    ),
    next!(
        "C11/C17 7.31.4; C23 7.33.4",
        "<fenv.h>",
        "FE_",
        Upper,
        "FE_FOO",
        "FE_foo"
    ),
    next!(
        "C23 7.33.5",
        "<float.h>",
        "DBL_",
        Upper,
        "DBL_FOO",
        "DBL_foo"
    ),
    next!(
        "C23 7.33.5",
        "<float.h>",
        "DEC32_",
        Upper,
        "DEC32_FOO",
        "DEC32_foo"
    ),
    next!(
        "C23 7.33.5",
        "<float.h>",
        "DEC64_",
        Upper,
        "DEC64_FOO",
        "DEC64_foo"
    ),
    next!(
        "C23 7.33.5",
        "<float.h>",
        "DEC128_",
        Upper,
        "DEC128_FOO",
        "DEC128_foo"
    ),
    next!(
        "C23 7.33.5",
        "<float.h>",
        "DEC_",
        Upper,
        "DEC_FOO",
        "DEC_foo"
    ),
    next!(
        "C23 7.33.5",
        "<float.h>",
        "FLT_",
        Upper,
        "FLT_FOO",
        "FLT_foo"
    ),
    next!(
        "C23 7.33.5",
        "<float.h>",
        "LDBL_",
        Upper,
        "LDBL_FOO",
        "LDBL_foo"
    ),
    next!(
        "C99 7.26.4; C11/C17 7.31.5; C23 7.33.6",
        "<inttypes.h>",
        "PRI",
        LowerOrBOrX,
        "PRIx64",
        "PRI64"
    ),
    next!(
        "C99 7.26.4; C11/C17 7.31.5; C23 7.33.6",
        "<inttypes.h>",
        "SCN",
        LowerOrBOrX,
        "SCNx64",
        "SCN64"
    ),
    next!(
        "C99 7.26.5; C11/C17 7.31.6; C23 7.33.7",
        "<locale.h>",
        "LC_",
        Upper,
        "LC_FOO",
        "LC_foo"
    ),
    next!("C23 7.33.8", "<math.h>", "FP_", Upper, "FP_FOO", "FP_foo"),
    next!(
        "C23 7.33.8",
        "<math.h>",
        "MATH_",
        Upper,
        "MATH_FOO",
        "MATH_foo"
    ),
    next!(
        "C99 7.26.6; C11/C17 7.31.7; C23 7.33.9",
        "<signal.h>",
        "SIG",
        Upper,
        "SIGFOO",
        "SIGfoo"
    ),
    next!(
        "C99 7.26.6; C11/C17 7.31.7; C23 7.33.9",
        "<signal.h>",
        "SIG_",
        Upper,
        "SIG_FOO",
        "SIG_foo"
    ),
    next!(
        "C11/C17 7.31.8; C23 7.33.10",
        "<stdatomic.h>",
        "ATOMIC_",
        Upper,
        "ATOMIC_FOO",
        "ATOMIC_foo"
    ),
    next!(
        "C11/C17 7.31.14; C23 7.33.18",
        "<time.h>",
        "TIME_",
        Upper,
        "TIME_FOO",
        "TIME_foo"
    ),
    bracketed!(
        "C99 7.26.8; C11/C17 7.31.10; C23 7.33.14",
        "<stdint.h>",
        "INT",
        "_MAX",
        "INT32_MAX",
        "INT32_MAXX"
    ),
    bracketed!(
        "C99 7.26.8; C11/C17 7.31.10; C23 7.33.14",
        "<stdint.h>",
        "INT",
        "_MIN",
        "INT32_MIN",
        "INT32_MINN"
    ),
    bracketed!(
        "C99 7.26.8; C11/C17 7.31.10; C23 7.33.14",
        "<stdint.h>",
        "INT",
        "_C",
        "INT32_C",
        "INT32_CC"
    ),
    bracketed!(
        "C99 7.26.8; C11/C17 7.31.10; C23 7.33.14",
        "<stdint.h>",
        "UINT",
        "_MAX",
        "UINT32_MAX",
        "UINT32_MAXX"
    ),
    bracketed!(
        "C99 7.26.8; C11/C17 7.31.10; C23 7.33.14",
        "<stdint.h>",
        "UINT",
        "_MIN",
        "UINT32_MIN",
        "UINT32_MINN"
    ),
    bracketed!(
        "C99 7.26.8; C11/C17 7.31.10; C23 7.33.14",
        "<stdint.h>",
        "UINT",
        "_C",
        "UINT32_C",
        "UINT32_CC"
    ),
    bracketed!(
        "C23 7.33.14",
        "<stdint.h>",
        "INT",
        "_WIDTH",
        "INT24_WIDTH",
        "INT24_WIDTHX"
    ),
    bracketed!(
        "C23 7.33.14",
        "<stdint.h>",
        "UINT",
        "_WIDTH",
        "UINT24_WIDTH",
        "UINT24_WIDTHX"
    ),
];

/// C の標準 header が macro として定義する、または将来の定義のために予約する名前かを返します。
///
/// header の include の有無を問いません。生成 C を include の違う環境でコンパイルしても
/// 名前が壊れないことを保証するためです。
pub(crate) fn is_standard_macro_name(name: &str) -> bool {
    EXACT.iter().any(|row| row.names.contains(&name))
        || PREFIXES.iter().any(|row| row.matches(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_exact_row_has_matching_positive_and_non_matching_negative() {
        for row in EXACT {
            assert!(
                !row.clause.is_empty() && !row.header.is_empty(),
                "{}",
                row.positive
            );
            assert!(row.names.contains(&row.positive), "{}", row.positive);
            assert!(is_standard_macro_name(row.positive), "{}", row.positive);
            assert!(
                !is_standard_macro_name(row.negative),
                "{} {}",
                row.header,
                row.negative
            );
        }
    }

    #[test]
    fn every_prefix_row_has_matching_positive_and_non_matching_negative() {
        for row in PREFIXES {
            assert!(
                !row.clause.is_empty() && !row.header.is_empty(),
                "{}",
                row.positive
            );
            assert!(row.matches(row.positive), "{}", row.positive);
            assert!(!row.matches(row.negative), "{}", row.negative);
        }
    }

    #[test]
    fn exact_rows_are_unique_per_clause_and_header() {
        for (i, a) in EXACT.iter().enumerate() {
            for b in &EXACT[i + 1..] {
                if a.header == b.header && a.clause == b.clause {
                    panic!("duplicate row {} {}", a.header, a.clause);
                }
            }
        }
    }

    #[test]
    fn standard_names_are_macros() {
        for name in [
            "EDOM",
            "I",
            "INT_MAX",
            "errno",
            "EINVAL",
            "SIGFOO",
            "LC_FOO",
            "NULL",
            "EOF",
            "stdin",
            "bool",
            "true",
            "false",
            "and",
            "xor_eq",
            "noreturn",
            "thread_local",
            "static_assert",
            "INT8_MAX",
            "UINT_FAST64_WIDTH",
            "INTPTR_MIN",
            "UINTMAX_MAX",
            "PRIB64",
            "SCNb8",
            "PRIdMAX",
            "SIZE_MAX",
            "WEOF",
            "FP_NAN",
            "MATH_ERRNO",
            "math_errhandling",
            "FLT_SNAN",
            "DEC64_EPSILON",
            "ATOMIC_INT_LOCK_FREE",
            "TIME_UTC",
            "BITINT_MAXWIDTH",
            "__STDC_VERSION_STDBIT_H__",
        ] {
            assert!(is_standard_macro_name(name), "{name}");
        }
    }

    #[test]
    fn ordinary_names_are_not_macros() {
        for name in [
            "log",
            "x",
            "point",
            "",
            "E",
            "Error",
            "Einval",
            "SIG",
            "SIGfoo",
            "LC_foo",
            "main",
            "isgreater",
            "va_arg",
            "assert",
            "offsetof",
            "setjmp",
            "int_max",
            "INT",
            "INT_MAXX",
            "PRI64",
            "FILE",
            "size_t",
            "NDEBUG",
            "Entry",
            "Point",
            "Signal",
            "Line",
            "Fe",
            "Int",
            "value",
            "data",
        ] {
            assert!(!is_standard_macro_name(name), "{name}");
        }
    }
}
