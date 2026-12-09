//! 対応規格 C99・C11・C17・C23 の予約規則の和集合と、生成 C の prelude が持ち込むものの正本です。
//!
//! 予約名の分類は manifest の走査で決まります。分類器が予約名の独自判定を持つと、規則の追加が
//! 2 か所へ分かれ、行に付いた肯定例・否定例が過剰一致を捕まえられなくなります。
//!
//! prelude の内容をここへ置くのは、codegen の出力・拒否する型名・命名の占有集合という
//! 3 つの利用点が同じ知識を別々に書かないためです。
//!
//! `TRAP_HANDLER` は規格由来ではなく Cytlus が定める名前で、RULES へ入れず `is_remapped` の例外にします。

mod c_identifiers;

pub(crate) use c_identifiers::encode_generated_identifier;

/// C99以降の外部リンケージ名で区別が保証される文字数。
pub const PORTABLE_EXTERNAL_IDENTIFIER_CHARS: usize = 31;

/// 拒否する名前が C 側で持つ意味の区別です。診断の文面がこの区別を伝えます。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RejectedKind {
    Keyword,
    HeaderMacro,
    PreludeType,
    Builtin,
}

/// 名前が生成 C 上で置かれる位置です。
///
/// 集合の定義が「その位置に置くことを許さない」なので、位置なしには分類が決まりません。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum NamePosition {
    FileScope,
    BlockScope,
    Member,
}

/// 接頭辞に続く 1 文字の種別です。
///
/// 種別が 1 つなのは、この形で書く行が外部リンケージ名の予約（`external_prefix!`）
/// だけで、その予約がいずれも英小文字の続く形だからです。英大文字や数字が続く予約は
/// ヘッダのマクロにあり、prelude が取り込む 4 ヘッダのものは前後で挟む形で書けます。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum CharClass {
    LowerAlpha,
}

/// C11 §7.1.3 が区別するアンダースコア名の 3 形です。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum UnderscoreForm {
    /// `__` で始まる名前。
    Double,
    /// `_` に英大文字が続く名前。
    UpperAfter,
    /// `_` で始まるその他の名前。
    Other,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Matcher {
    Exact(&'static str),
    /// `str` + 英小文字のように、接頭辞と続く 1 文字の種別で決まる形
    Prefixed {
        prefix: &'static str,
        next: CharClass,
    },
    /// `cr_` のように、続く 1 文字を規定しない接頭辞
    Prefix(&'static str),
    /// `INT`…`_MAX` のように前後で挟む形
    Bracketed {
        prefix: &'static str,
        suffix: &'static str,
    },
    Underscore(UnderscoreForm),
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RulePosition {
    /// 前処理と構文の段階で効くので、どの位置にも置けない
    AnyPosition,
    /// ファイルスコープの識別子としてだけ効く
    FileScopeOnly,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RuleClass {
    Rejected(RejectedKind),
    Remapped,
}

/// prelude が include するヘッダ。規則側からも参照するので列挙型で持ちます。
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum HeaderId {
    Stdint,
    Stdio,
    Stdbool,
    Stdlib,
}

/// 予約規則 1 件です。
///
/// 由来と例の 4 列は分類器が読まず、manifest の全行走査テストだけが読みます。
/// 行が本当に外れる境界と、どの規定から和集合へ入ったかは、この 4 列でしか追えません。
/// 抑制は列ごとに付け、後から足した列の死蔵をこの 4 列が覆い隠さないようにします。
pub struct ReservedRule {
    /// 由来。版名の無い番号は「対応規格 4 版のすべてにあり、C11 の採番で書いている」
    /// ことを意味します。特定の版にしか無い名前は `"C99 7.19.7.7"` のように版を併記し、
    /// 節番号もその版のものを書きます。4 版すべてにあるが番号が版ごとに動くものを
    /// 追いたいときは `"C99 7.20; C11/C17 7.22; C23 7.24"` のように `;` で並べます。
    /// prelude から導いた行は導出元の名前を書きます。
    #[allow(dead_code)]
    pub clause: &'static str,
    /// include があって初めて効く規則だけが値を持ちます。
    #[allow(dead_code)]
    pub header: Option<HeaderId>,
    pub matcher: Matcher,
    pub position: RulePosition,
    pub class: RuleClass,
    #[allow(dead_code)]
    pub positive: &'static str,
    /// 隣接する非該当例。1 文字だけ違えて外れる名前を置きます。
    /// パターンの過剰一致はこの列でだけ捕まります。
    #[allow(dead_code)]
    pub negative: &'static str,
}

impl ReservedRule {
    /// 位置を問わず、字面がこの行の照合方法に該当するかを返します。
    fn matches(&self, name: &str) -> bool {
        match self.matcher {
            Matcher::Exact(exact) => name == exact,
            Matcher::Prefixed { prefix, next } => name
                .strip_prefix(prefix)
                .and_then(|rest| rest.chars().next())
                .is_some_and(|c| match next {
                    CharClass::LowerAlpha => c.is_ascii_lowercase(),
                }),
            Matcher::Prefix(prefix) => name.starts_with(prefix),
            Matcher::Bracketed { prefix, suffix } => name
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.ends_with(suffix)),
            Matcher::Underscore(form) => {
                let Some(rest) = name.strip_prefix('_') else {
                    return false;
                };
                let second = rest.chars().next();
                match form {
                    UnderscoreForm::Double => second == Some('_'),
                    UnderscoreForm::UpperAfter => second.is_some_and(|c| c.is_ascii_uppercase()),
                    UnderscoreForm::Other => {
                        !second.is_some_and(|c| c == '_' || c.is_ascii_uppercase())
                    }
                }
            }
        }
    }

    /// その位置でこの行が効くかを返します。
    fn applies_at(&self, position: NamePosition) -> bool {
        match self.position {
            RulePosition::AnyPosition => true,
            RulePosition::FileScopeOnly => position == NamePosition::FileScope,
        }
    }
}

// 個別名の行は照合方法・肯定例・否定例の 3 列が名前 1 つから決まる。手で 3 度書くと
// 3 つがずれうるので、行を組み立てる側で閉じる。否定例は 1 文字足して外れる隣接例になる。
macro_rules! keyword {
    ($clause:literal, $name:literal) => {
        ReservedRule {
            clause: $clause,
            header: None,
            matcher: Matcher::Exact($name),
            position: RulePosition::AnyPosition,
            class: RuleClass::Rejected(RejectedKind::Keyword),
            positive: $name,
            negative: concat!($name, "x"),
        }
    };
}

macro_rules! header_macro {
    ($clause:literal, $header:ident, $name:literal) => {
        ReservedRule {
            clause: $clause,
            header: Some(HeaderId::$header),
            matcher: Matcher::Exact($name),
            position: RulePosition::AnyPosition,
            class: RuleClass::Rejected(RejectedKind::HeaderMacro),
            positive: $name,
            negative: concat!($name, "x"),
        }
    };
}

macro_rules! header_name {
    ($clause:literal, $header:ident, $name:literal) => {
        ReservedRule {
            clause: $clause,
            header: Some(HeaderId::$header),
            matcher: Matcher::Exact($name),
            position: RulePosition::FileScopeOnly,
            class: RuleClass::Remapped,
            positive: $name,
            negative: concat!($name, "x"),
        }
    };
}

macro_rules! prelude_type {
    ($name:literal) => {
        ReservedRule {
            clause: "TYPEDEFS",
            header: None,
            matcher: Matcher::Exact($name),
            position: RulePosition::FileScopeOnly,
            class: RuleClass::Rejected(RejectedKind::PreludeType),
            positive: $name,
            negative: concat!($name, "x"),
        }
    };
}

// 標準ライブラリの外部リンケージ識別子。C11 §7.1.3 と §7.31 冒頭が「どのヘッダを
// include したかにかかわらず」予約するので header を持たない。C の関数の中では
// リンケージを持たず外側を隠すだけなので、効くのはファイルスコープだけである。
macro_rules! external {
    ($clause:literal, $name:literal) => {
        ReservedRule {
            clause: $clause,
            header: None,
            matcher: Matcher::Exact($name),
            position: RulePosition::FileScopeOnly,
            class: RuleClass::Remapped,
            positive: $name,
            negative: concat!($name, "x"),
        }
    };
}

// future library directions が外部名として予約する形は、いずれも「接頭辞 + 英小文字」
// である。肯定例と否定例は導けないので、続く 1 文字だけを英大文字へ変えた対を書く。
macro_rules! external_prefix {
    ($clause:literal, $prefix:literal, $positive:literal, $negative:literal) => {
        ReservedRule {
            clause: $clause,
            header: None,
            matcher: Matcher::Prefixed {
                prefix: $prefix,
                next: CharClass::LowerAlpha,
            },
            position: RulePosition::FileScopeOnly,
            class: RuleClass::Remapped,
            positive: $positive,
            negative: $negative,
        }
    };
}

// C23 が足した項のうち `cr_` `stdc_` `ckd_` は続く 1 文字を規定しない。英小文字へ狭めると
// 規格本文より狭い集合になるので、接頭辞だけで決まる形を使う。否定例は接頭辞の中の
// 1 文字を落として外す。
macro_rules! external_bare_prefix {
    ($clause:literal, $prefix:literal, $positive:literal, $negative:literal) => {
        ReservedRule {
            clause: $clause,
            header: None,
            matcher: Matcher::Prefix($prefix),
            position: RulePosition::FileScopeOnly,
            class: RuleClass::Remapped,
            positive: $positive,
            negative: $negative,
        }
    };
}

/// C11 由来の予約規則の正本。
pub const RULES: &[ReservedRule] = &[
    // C11 §6.4.1 のキーワード 44 語。
    keyword!("6.4.1", "auto"),
    keyword!("6.4.1", "break"),
    keyword!("6.4.1", "case"),
    keyword!("6.4.1", "char"),
    keyword!("6.4.1", "const"),
    keyword!("6.4.1", "continue"),
    keyword!("6.4.1", "default"),
    keyword!("6.4.1", "do"),
    keyword!("6.4.1", "double"),
    keyword!("6.4.1", "else"),
    keyword!("6.4.1", "enum"),
    keyword!("6.4.1", "extern"),
    keyword!("6.4.1", "float"),
    keyword!("6.4.1", "for"),
    keyword!("6.4.1", "goto"),
    keyword!("6.4.1", "if"),
    keyword!("6.4.1", "inline"),
    keyword!("6.4.1", "int"),
    keyword!("6.4.1", "long"),
    keyword!("6.4.1", "register"),
    keyword!("6.4.1", "restrict"),
    keyword!("6.4.1", "return"),
    keyword!("6.4.1", "short"),
    keyword!("6.4.1", "signed"),
    keyword!("6.4.1", "sizeof"),
    keyword!("6.4.1", "static"),
    keyword!("6.4.1", "struct"),
    keyword!("6.4.1", "switch"),
    keyword!("6.4.1", "typedef"),
    keyword!("6.4.1", "union"),
    keyword!("6.4.1", "unsigned"),
    keyword!("6.4.1", "void"),
    keyword!("6.4.1", "volatile"),
    keyword!("6.4.1", "while"),
    keyword!("6.4.1", "_Alignas"),
    keyword!("6.4.1", "_Alignof"),
    keyword!("6.4.1", "_Atomic"),
    keyword!("6.4.1", "_Bool"),
    keyword!("6.4.1", "_Complex"),
    keyword!("6.4.1", "_Generic"),
    keyword!("6.4.1", "_Imaginary"),
    keyword!("6.4.1", "_Noreturn"),
    keyword!("6.4.1", "_Static_assert"),
    keyword!("6.4.1", "_Thread_local"),
    // C23 §6.4.1 が追加したキーワード。生成 C は C99 以上が対象なので、後続規格で
    // コンパイルされうる。新しい規格が出たら、その規格が追加した語の行群を足す。
    keyword!("C23 6.4.1", "alignas"),
    keyword!("C23 6.4.1", "alignof"),
    keyword!("C23 6.4.1", "bool"),
    keyword!("C23 6.4.1", "constexpr"),
    keyword!("C23 6.4.1", "false"),
    keyword!("C23 6.4.1", "nullptr"),
    keyword!("C23 6.4.1", "static_assert"),
    keyword!("C23 6.4.1", "thread_local"),
    keyword!("C23 6.4.1", "true"),
    keyword!("C23 6.4.1", "typeof"),
    keyword!("C23 6.4.1", "typeof_unqual"),
    keyword!("C23 6.4.1", "_BitInt"),
    keyword!("C23 6.4.1", "_Decimal32"),
    keyword!("C23 6.4.1", "_Decimal64"),
    keyword!("C23 6.4.1", "_Decimal128"),
    // <stdbool.h> §7.18
    header_macro!("C99 7.16; C11/C17 7.18", Stdbool, "bool"),
    header_macro!("C99 7.16; C11/C17 7.18", Stdbool, "true"),
    header_macro!("C99 7.16; C11/C17 7.18", Stdbool, "false"),
    header_macro!("7.18", Stdbool, "__bool_true_false_are_defined"),
    // <stdint.h> §7.20.3。§7.20.2 と §7.20.4 が個別に規定する `INT`…／`UINT`… の
    // マクロは、下の §7.31.10 のパターン行がそのまま覆うので行を重ねない。
    // C23 が足した幅マクロと feature test macro は、下の §7.33.14 のパターン行と
    // C23 固有の個別行で扱う。
    header_macro!("C23 7.22", Stdint, "__STDC_VERSION_STDINT_H__"),
    header_macro!("7.20.3", Stdint, "PTRDIFF_MIN"),
    header_macro!("7.20.3", Stdint, "PTRDIFF_MAX"),
    header_macro!("7.20.3", Stdint, "SIG_ATOMIC_MIN"),
    header_macro!("7.20.3", Stdint, "SIG_ATOMIC_MAX"),
    header_macro!("7.20.3", Stdint, "SIZE_MAX"),
    header_macro!("7.20.3", Stdint, "WCHAR_MIN"),
    header_macro!("7.20.3", Stdint, "WCHAR_MAX"),
    header_macro!("7.20.3", Stdint, "WINT_MIN"),
    header_macro!("7.20.3", Stdint, "WINT_MAX"),
    header_macro!("C23 7.22.3", Stdint, "PTRDIFF_WIDTH"),
    header_macro!("C23 7.22.3", Stdint, "SIG_ATOMIC_WIDTH"),
    header_macro!("C23 7.22.3", Stdint, "SIZE_WIDTH"),
    header_macro!("C23 7.22.3", Stdint, "WCHAR_WIDTH"),
    header_macro!("C23 7.22.3", Stdint, "WINT_WIDTH"),
    // <stdio.h> §7.21.1
    header_macro!("C23 7.23.1", Stdio, "__STDC_VERSION_STDIO_H__"),
    header_macro!("C23 7.23.1", Stdio, "_PRINTF_NAN_LEN_MAX"),
    header_macro!("7.21.1", Stdio, "_IOFBF"),
    header_macro!("7.21.1", Stdio, "_IOLBF"),
    header_macro!("7.21.1", Stdio, "_IONBF"),
    header_macro!("7.21.1", Stdio, "BUFSIZ"),
    header_macro!("7.21.1", Stdio, "EOF"),
    header_macro!("7.21.1", Stdio, "FOPEN_MAX"),
    header_macro!("7.21.1", Stdio, "FILENAME_MAX"),
    header_macro!("7.21.1", Stdio, "L_tmpnam"),
    header_macro!("7.21.1", Stdio, "NULL"),
    header_macro!("7.21.1", Stdio, "SEEK_CUR"),
    header_macro!("7.21.1", Stdio, "SEEK_END"),
    header_macro!("7.21.1", Stdio, "SEEK_SET"),
    header_macro!("7.21.1", Stdio, "TMP_MAX"),
    header_macro!("7.21.1", Stdio, "stderr"),
    header_macro!("7.21.1", Stdio, "stdin"),
    header_macro!("7.21.1", Stdio, "stdout"),
    // <stdlib.h> §7.22。`NULL` は stdio でも定義されるが、行はヘッダごとに独立して
    // 起こす。ヘッダを 1 つ外したとき、消える行がそのヘッダの分だけになる。
    header_macro!("7.22", Stdlib, "NULL"),
    header_macro!("7.22", Stdlib, "EXIT_FAILURE"),
    header_macro!("7.22", Stdlib, "EXIT_SUCCESS"),
    header_macro!("7.22", Stdlib, "RAND_MAX"),
    header_macro!("7.22", Stdlib, "MB_CUR_MAX"),
    header_macro!("C23 7.24", Stdlib, "__STDC_VERSION_STDLIB_H__"),
    // `<threads.h>` だけの名前に見えるが、C23 は `call_once` を `<stdlib.h>` にも
    // 置いたので §7.24 ¶4 がこのマクロを、¶3 が `once_flag` を同ヘッダへ入れている。
    header_macro!("C23 7.24", Stdlib, "ONCE_FLAG_INIT"),
    // <stdint.h> §7.31.10 の future library directions。準拠処理系がこのパターンで
    // 定義したマクロと Cytlus の名前が衝突しうるので、個別名だけでは閉じない。
    ReservedRule {
        clause: "7.31.10",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "INT",
            suffix: "_MAX",
        },
        position: RulePosition::AnyPosition,
        class: RuleClass::Rejected(RejectedKind::HeaderMacro),
        positive: "INT32_MAX",
        negative: "INT32_MAXX",
    },
    ReservedRule {
        clause: "7.31.10",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "INT",
            suffix: "_MIN",
        },
        position: RulePosition::AnyPosition,
        class: RuleClass::Rejected(RejectedKind::HeaderMacro),
        positive: "INT32_MIN",
        negative: "INT32_MINN",
    },
    ReservedRule {
        clause: "7.31.10",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "INT",
            suffix: "_C",
        },
        position: RulePosition::AnyPosition,
        class: RuleClass::Rejected(RejectedKind::HeaderMacro),
        positive: "INT32_C",
        negative: "INT32_CC",
    },
    ReservedRule {
        clause: "7.31.10",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "UINT",
            suffix: "_MAX",
        },
        position: RulePosition::AnyPosition,
        class: RuleClass::Rejected(RejectedKind::HeaderMacro),
        positive: "UINT32_MAX",
        negative: "UINT32_MAXX",
    },
    ReservedRule {
        clause: "7.31.10",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "UINT",
            suffix: "_MIN",
        },
        position: RulePosition::AnyPosition,
        class: RuleClass::Rejected(RejectedKind::HeaderMacro),
        // §7.31.10 は名前の形だけを予約するので、肯定例は実在するマクロでなくてよい。
        positive: "UINT32_MIN",
        negative: "UINT32_MINN",
    },
    ReservedRule {
        clause: "7.31.10",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "UINT",
            suffix: "_C",
        },
        position: RulePosition::AnyPosition,
        class: RuleClass::Rejected(RejectedKind::HeaderMacro),
        positive: "UINT32_C",
        negative: "UINT32_CC",
    },
    ReservedRule {
        clause: "C23 7.33.14",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "INT",
            suffix: "_WIDTH",
        },
        position: RulePosition::AnyPosition,
        class: RuleClass::Rejected(RejectedKind::HeaderMacro),
        positive: "INT24_WIDTH",
        negative: "INT24_WIDTHX",
    },
    ReservedRule {
        clause: "C23 7.33.14",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "UINT",
            suffix: "_WIDTH",
        },
        position: RulePosition::AnyPosition,
        class: RuleClass::Rejected(RejectedKind::HeaderMacro),
        positive: "UINT24_WIDTH",
        negative: "UINT24_WIDTHX",
    },
    // ヘッダを取り込んだとき、同じ名前空間のファイルスコープ識別子として予約される型名。
    // <stdint.h> は future library directions が `int` / `uint` ... `_t` の形も予約する。
    ReservedRule {
        clause: "C99 7.26.8; C11/C17 7.31.10; C23 7.33.14",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "int",
            suffix: "_t",
        },
        position: RulePosition::FileScopeOnly,
        class: RuleClass::Remapped,
        positive: "int24_t",
        negative: "int24_tx",
    },
    ReservedRule {
        clause: "C99 7.26.8; C11/C17 7.31.10; C23 7.33.14",
        header: Some(HeaderId::Stdint),
        matcher: Matcher::Bracketed {
            prefix: "uint",
            suffix: "_t",
        },
        position: RulePosition::FileScopeOnly,
        class: RuleClass::Remapped,
        positive: "uint24_t",
        negative: "uint24_tx",
    },
    header_name!("C99 7.19.1; C11/C17 7.21.1; C23 7.23.1", Stdio, "size_t"),
    header_name!("C99 7.19.1; C11/C17 7.21.1; C23 7.23.1", Stdio, "FILE"),
    header_name!("C99 7.19.1; C11/C17 7.21.1; C23 7.23.1", Stdio, "fpos_t"),
    header_name!("C99 7.20; C11/C17 7.22; C23 7.24", Stdlib, "size_t"),
    header_name!("C99 7.20; C11/C17 7.22; C23 7.24", Stdlib, "wchar_t"),
    header_name!("C99 7.20; C11/C17 7.22; C23 7.24", Stdlib, "div_t"),
    header_name!("C99 7.20; C11/C17 7.22; C23 7.24", Stdlib, "ldiv_t"),
    header_name!("C99 7.20; C11/C17 7.22; C23 7.24", Stdlib, "lldiv_t"),
    // `ONCE_FLAG_INIT` の行と同じ理由で `<stdlib.h>` に属する。
    header_name!("C23 7.24", Stdlib, "once_flag"),
    // prelude が出力する typedef の別名と元の型名。`TYPEDEFS` と 1 対 1 で対応し、
    // 対応は prelude_typedefs_are_rejected_as_types_at_file_scope_only が固定する。
    prelude_type!("int8_t"),
    prelude_type!("i8"),
    prelude_type!("int16_t"),
    prelude_type!("i16"),
    prelude_type!("int32_t"),
    prelude_type!("i32"),
    prelude_type!("int64_t"),
    prelude_type!("i64"),
    prelude_type!("uint8_t"),
    prelude_type!("u8"),
    prelude_type!("uint16_t"),
    prelude_type!("u16"),
    prelude_type!("uint32_t"),
    prelude_type!("u32"),
    prelude_type!("uint64_t"),
    prelude_type!("u64"),
    prelude_type!("float"),
    prelude_type!("f32"),
    prelude_type!("double"),
    prelude_type!("f64"),
    ReservedRule {
        clause: "Cytlus builtin type",
        header: None,
        matcher: Matcher::Exact("Unit"),
        position: RulePosition::FileScopeOnly,
        class: RuleClass::Rejected(RejectedKind::Builtin),
        positive: "Unit",
        negative: "Unitx",
    },
    ReservedRule {
        clause: "7.22.4.1",
        header: None,
        matcher: Matcher::Exact("abort"),
        position: RulePosition::FileScopeOnly,
        class: RuleClass::Remapped,
        positive: "abort",
        negative: "aborts",
    },
    // <complex.h> §7.3
    // §7.3.5 Trigonometric functions
    external!("7.3.5.1", "cacos"),
    external!("7.3.5.1", "cacosf"),
    external!("7.3.5.1", "cacosl"),
    external!("7.3.5.2", "casin"),
    external!("7.3.5.2", "casinf"),
    external!("7.3.5.2", "casinl"),
    external!("7.3.5.3", "catan"),
    external!("7.3.5.3", "catanf"),
    external!("7.3.5.3", "catanl"),
    external!("7.3.5.4", "ccos"),
    external!("7.3.5.4", "ccosf"),
    external!("7.3.5.4", "ccosl"),
    external!("7.3.5.5", "csin"),
    external!("7.3.5.5", "csinf"),
    external!("7.3.5.5", "csinl"),
    external!("7.3.5.6", "ctan"),
    external!("7.3.5.6", "ctanf"),
    external!("7.3.5.6", "ctanl"),
    // §7.3.6 Hyperbolic functions
    external!("7.3.6.1", "cacosh"),
    external!("7.3.6.1", "cacoshf"),
    external!("7.3.6.1", "cacoshl"),
    external!("7.3.6.2", "casinh"),
    external!("7.3.6.2", "casinhf"),
    external!("7.3.6.2", "casinhl"),
    external!("7.3.6.3", "catanh"),
    external!("7.3.6.3", "catanhf"),
    external!("7.3.6.3", "catanhl"),
    external!("7.3.6.4", "ccosh"),
    external!("7.3.6.4", "ccoshf"),
    external!("7.3.6.4", "ccoshl"),
    external!("7.3.6.5", "csinh"),
    external!("7.3.6.5", "csinhf"),
    external!("7.3.6.5", "csinhl"),
    external!("7.3.6.6", "ctanh"),
    external!("7.3.6.6", "ctanhf"),
    external!("7.3.6.6", "ctanhl"),
    // §7.3.7 Exponential and logarithmic functions
    external!("7.3.7.1", "cexp"),
    external!("7.3.7.1", "cexpf"),
    external!("7.3.7.1", "cexpl"),
    external!("7.3.7.2", "clog"),
    external!("7.3.7.2", "clogf"),
    external!("7.3.7.2", "clogl"),
    // §7.3.8 Power and absolute-value functions
    external!("7.3.8.1", "cabs"),
    external!("7.3.8.1", "cabsf"),
    external!("7.3.8.1", "cabsl"),
    external!("7.3.8.2", "cpow"),
    external!("7.3.8.2", "cpowf"),
    external!("7.3.8.2", "cpowl"),
    external!("7.3.8.3", "csqrt"),
    external!("7.3.8.3", "csqrtf"),
    external!("7.3.8.3", "csqrtl"),
    // §7.3.9 Manipulation functions
    external!("7.3.9.1", "carg"),
    external!("7.3.9.1", "cargf"),
    external!("7.3.9.1", "cargl"),
    external!("7.3.9.2", "cimag"),
    external!("7.3.9.2", "cimagf"),
    external!("7.3.9.2", "cimagl"),
    external!("7.3.9.3", "conj"),
    external!("7.3.9.3", "conjf"),
    external!("7.3.9.3", "conjl"),
    external!("7.3.9.4", "cproj"),
    external!("7.3.9.4", "cprojf"),
    external!("7.3.9.4", "cprojl"),
    external!("7.3.9.5", "creal"),
    external!("7.3.9.5", "crealf"),
    external!("7.3.9.5", "creall"),
    // <ctype.h> §7.4
    external!("7.4.1", "isalnum"),
    external!("7.4.1", "isalpha"),
    external!("7.4.1", "isblank"),
    external!("7.4.1", "iscntrl"),
    external!("7.4.1", "isdigit"),
    external!("7.4.1", "isgraph"),
    external!("7.4.1", "islower"),
    external!("7.4.1", "isprint"),
    external!("7.4.1", "ispunct"),
    external!("7.4.1", "isspace"),
    external!("7.4.1", "isupper"),
    external!("7.4.1", "isxdigit"),
    external!("7.4.2", "tolower"),
    external!("7.4.2", "toupper"),
    // <inttypes.h> §7.8
    external!("7.8.2.1", "imaxabs"),
    external!("7.8.2.2", "imaxdiv"),
    external!("7.8.2.3", "strtoimax"),
    external!("7.8.2.3", "strtoumax"),
    external!("7.8.2.4", "wcstoimax"),
    external!("7.8.2.4", "wcstoumax"),
    // <math.h> §7.12
    // §7.12.4 Trigonometric functions
    // `<math.h>` のマクロだが、§7.1.3 の脚注 218 が `setjmp` `va_copy` `va_end` と並べて
    // 予約される外部リンケージ名に数えるので、ヘッダの include に依存せず効く。
    external!("7.12", "math_errhandling"),
    external!("7.12.4.1", "acos"),
    external!("7.12.4.1", "acosf"),
    external!("7.12.4.1", "acosl"),
    external!("7.12.4.2", "asin"),
    external!("7.12.4.2", "asinf"),
    external!("7.12.4.2", "asinl"),
    external!("7.12.4.3", "atan"),
    external!("7.12.4.3", "atanf"),
    external!("7.12.4.3", "atanl"),
    external!("7.12.4.4", "atan2"),
    external!("7.12.4.4", "atan2f"),
    external!("7.12.4.4", "atan2l"),
    external!("7.12.4.5", "cos"),
    external!("7.12.4.5", "cosf"),
    external!("7.12.4.5", "cosl"),
    external!("7.12.4.6", "sin"),
    external!("7.12.4.6", "sinf"),
    external!("7.12.4.6", "sinl"),
    external!("7.12.4.7", "tan"),
    external!("7.12.4.7", "tanf"),
    external!("7.12.4.7", "tanl"),
    external!("C23 7.12.4", "acospi"),
    external!("C23 7.12.4", "acospif"),
    external!("C23 7.12.4", "acospil"),
    external!("C23 7.12.4", "asinpi"),
    external!("C23 7.12.4", "asinpif"),
    external!("C23 7.12.4", "asinpil"),
    external!("C23 7.12.4", "atanpi"),
    external!("C23 7.12.4", "atanpif"),
    external!("C23 7.12.4", "atanpil"),
    external!("C23 7.12.4", "atan2pi"),
    external!("C23 7.12.4", "atan2pif"),
    external!("C23 7.12.4", "atan2pil"),
    external!("C23 7.12.4", "cospi"),
    external!("C23 7.12.4", "cospif"),
    external!("C23 7.12.4", "cospil"),
    external!("C23 7.12.4", "sinpi"),
    external!("C23 7.12.4", "sinpif"),
    external!("C23 7.12.4", "sinpil"),
    external!("C23 7.12.4", "tanpi"),
    external!("C23 7.12.4", "tanpif"),
    external!("C23 7.12.4", "tanpil"),
    // §7.12.5 Hyperbolic functions
    external!("7.12.5.1", "acosh"),
    external!("7.12.5.1", "acoshf"),
    external!("7.12.5.1", "acoshl"),
    external!("7.12.5.2", "asinh"),
    external!("7.12.5.2", "asinhf"),
    external!("7.12.5.2", "asinhl"),
    external!("7.12.5.3", "atanh"),
    external!("7.12.5.3", "atanhf"),
    external!("7.12.5.3", "atanhl"),
    external!("7.12.5.4", "cosh"),
    external!("7.12.5.4", "coshf"),
    external!("7.12.5.4", "coshl"),
    external!("7.12.5.5", "sinh"),
    external!("7.12.5.5", "sinhf"),
    external!("7.12.5.5", "sinhl"),
    external!("7.12.5.6", "tanh"),
    external!("7.12.5.6", "tanhf"),
    external!("7.12.5.6", "tanhl"),
    // §7.12.6 Exponential and logarithmic functions
    external!("7.12.6.1", "exp"),
    external!("7.12.6.1", "expf"),
    external!("7.12.6.1", "expl"),
    external!("7.12.6.2", "exp2"),
    external!("7.12.6.2", "exp2f"),
    external!("7.12.6.2", "exp2l"),
    external!("7.12.6.3", "expm1"),
    external!("7.12.6.3", "expm1f"),
    external!("7.12.6.3", "expm1l"),
    external!("7.12.6.4", "frexp"),
    external!("7.12.6.4", "frexpf"),
    external!("7.12.6.4", "frexpl"),
    external!("7.12.6.5", "ilogb"),
    external!("7.12.6.5", "ilogbf"),
    external!("7.12.6.5", "ilogbl"),
    external!("7.12.6.6", "ldexp"),
    external!("7.12.6.6", "ldexpf"),
    external!("7.12.6.6", "ldexpl"),
    external!("7.12.6.7", "log"),
    external!("7.12.6.7", "logf"),
    external!("7.12.6.7", "logl"),
    external!("7.12.6.8", "log10"),
    external!("7.12.6.8", "log10f"),
    external!("7.12.6.8", "log10l"),
    external!("7.12.6.9", "log1p"),
    external!("7.12.6.9", "log1pf"),
    external!("7.12.6.9", "log1pl"),
    external!("7.12.6.10", "log2"),
    external!("7.12.6.10", "log2f"),
    external!("7.12.6.10", "log2l"),
    external!("7.12.6.11", "logb"),
    external!("7.12.6.11", "logbf"),
    external!("7.12.6.11", "logbl"),
    external!("7.12.6.12", "modf"),
    external!("7.12.6.12", "modff"),
    external!("7.12.6.12", "modfl"),
    external!("7.12.6.13", "scalbn"),
    external!("7.12.6.13", "scalbnf"),
    external!("7.12.6.13", "scalbnl"),
    external!("7.12.6.13", "scalbln"),
    external!("7.12.6.13", "scalblnf"),
    external!("7.12.6.13", "scalblnl"),
    external!("C23 7.12.6", "exp10"),
    external!("C23 7.12.6", "exp10f"),
    external!("C23 7.12.6", "exp10l"),
    external!("C23 7.12.6", "exp10m1"),
    external!("C23 7.12.6", "exp10m1f"),
    external!("C23 7.12.6", "exp10m1l"),
    external!("C23 7.12.6", "exp2m1"),
    external!("C23 7.12.6", "exp2m1f"),
    external!("C23 7.12.6", "exp2m1l"),
    external!("C23 7.12.6", "log10p1"),
    external!("C23 7.12.6", "log10p1f"),
    external!("C23 7.12.6", "log10p1l"),
    external!("C23 7.12.6", "log2p1"),
    external!("C23 7.12.6", "log2p1f"),
    external!("C23 7.12.6", "log2p1l"),
    external!("C23 7.12.6", "logp1"),
    external!("C23 7.12.6", "logp1f"),
    external!("C23 7.12.6", "logp1l"),
    external!("C23 7.12.6", "llogb"),
    external!("C23 7.12.6", "llogbf"),
    external!("C23 7.12.6", "llogbl"),
    // §7.12.7 Power and absolute-value functions
    external!("7.12.7.1", "cbrt"),
    external!("7.12.7.1", "cbrtf"),
    external!("7.12.7.1", "cbrtl"),
    external!("7.12.7.2", "fabs"),
    external!("7.12.7.2", "fabsf"),
    external!("7.12.7.2", "fabsl"),
    external!("7.12.7.3", "hypot"),
    external!("7.12.7.3", "hypotf"),
    external!("7.12.7.3", "hypotl"),
    external!("7.12.7.4", "pow"),
    external!("7.12.7.4", "powf"),
    external!("7.12.7.4", "powl"),
    external!("7.12.7.5", "sqrt"),
    external!("7.12.7.5", "sqrtf"),
    external!("7.12.7.5", "sqrtl"),
    external!("C23 7.12.7", "rsqrt"),
    external!("C23 7.12.7", "rsqrtf"),
    external!("C23 7.12.7", "rsqrtl"),
    external!("C23 7.12.7", "compoundn"),
    external!("C23 7.12.7", "compoundnf"),
    external!("C23 7.12.7", "compoundnl"),
    external!("C23 7.12.7", "pown"),
    external!("C23 7.12.7", "pownf"),
    external!("C23 7.12.7", "pownl"),
    external!("C23 7.12.7", "powr"),
    external!("C23 7.12.7", "powrf"),
    external!("C23 7.12.7", "powrl"),
    external!("C23 7.12.7", "rootn"),
    external!("C23 7.12.7", "rootnf"),
    external!("C23 7.12.7", "rootnl"),
    // §7.12.8 Error and gamma functions
    external!("7.12.8.1", "erf"),
    external!("7.12.8.1", "erff"),
    external!("7.12.8.1", "erfl"),
    external!("7.12.8.2", "erfc"),
    external!("7.12.8.2", "erfcf"),
    external!("7.12.8.2", "erfcl"),
    external!("7.12.8.3", "lgamma"),
    external!("7.12.8.3", "lgammaf"),
    external!("7.12.8.3", "lgammal"),
    external!("7.12.8.4", "tgamma"),
    external!("7.12.8.4", "tgammaf"),
    external!("7.12.8.4", "tgammal"),
    // §7.12.9 Nearest integer functions
    external!("7.12.9.1", "ceil"),
    external!("7.12.9.1", "ceilf"),
    external!("7.12.9.1", "ceill"),
    external!("7.12.9.2", "floor"),
    external!("7.12.9.2", "floorf"),
    external!("7.12.9.2", "floorl"),
    external!("7.12.9.3", "nearbyint"),
    external!("7.12.9.3", "nearbyintf"),
    external!("7.12.9.3", "nearbyintl"),
    external!("7.12.9.4", "rint"),
    external!("7.12.9.4", "rintf"),
    external!("7.12.9.4", "rintl"),
    external!("7.12.9.5", "lrint"),
    external!("7.12.9.5", "lrintf"),
    external!("7.12.9.5", "lrintl"),
    external!("7.12.9.5", "llrint"),
    external!("7.12.9.5", "llrintf"),
    external!("7.12.9.5", "llrintl"),
    external!("7.12.9.6", "round"),
    external!("7.12.9.6", "roundf"),
    external!("7.12.9.6", "roundl"),
    external!("7.12.9.7", "lround"),
    external!("7.12.9.7", "lroundf"),
    external!("7.12.9.7", "lroundl"),
    external!("7.12.9.7", "llround"),
    external!("7.12.9.7", "llroundf"),
    external!("7.12.9.7", "llroundl"),
    external!("7.12.9.8", "trunc"),
    external!("7.12.9.8", "truncf"),
    external!("7.12.9.8", "truncl"),
    external!("C23 7.12.9", "roundeven"),
    external!("C23 7.12.9", "roundevenf"),
    external!("C23 7.12.9", "roundevenl"),
    external!("C23 7.12.9", "fromfp"),
    external!("C23 7.12.9", "fromfpf"),
    external!("C23 7.12.9", "fromfpl"),
    external!("C23 7.12.9", "ufromfp"),
    external!("C23 7.12.9", "ufromfpf"),
    external!("C23 7.12.9", "ufromfpl"),
    external!("C23 7.12.9", "fromfpx"),
    external!("C23 7.12.9", "fromfpxf"),
    external!("C23 7.12.9", "fromfpxl"),
    external!("C23 7.12.9", "ufromfpx"),
    external!("C23 7.12.9", "ufromfpxf"),
    external!("C23 7.12.9", "ufromfpxl"),
    // §7.12.10 Remainder functions
    external!("7.12.10.1", "fmod"),
    external!("7.12.10.1", "fmodf"),
    external!("7.12.10.1", "fmodl"),
    external!("7.12.10.2", "remainder"),
    external!("7.12.10.2", "remainderf"),
    external!("7.12.10.2", "remainderl"),
    external!("7.12.10.3", "remquo"),
    external!("7.12.10.3", "remquof"),
    external!("7.12.10.3", "remquol"),
    // §7.12.11 Manipulation functions
    external!("7.12.11.1", "copysign"),
    external!("7.12.11.1", "copysignf"),
    external!("7.12.11.1", "copysignl"),
    external!("7.12.11.2", "nan"),
    external!("7.12.11.2", "nanf"),
    external!("7.12.11.2", "nanl"),
    external!("7.12.11.3", "nextafter"),
    external!("7.12.11.3", "nextafterf"),
    external!("7.12.11.3", "nextafterl"),
    external!("7.12.11.4", "nexttoward"),
    external!("7.12.11.4", "nexttowardf"),
    external!("7.12.11.4", "nexttowardl"),
    external!("C23 7.12.11", "nextup"),
    external!("C23 7.12.11", "nextupf"),
    external!("C23 7.12.11", "nextupl"),
    external!("C23 7.12.11", "nextdown"),
    external!("C23 7.12.11", "nextdownf"),
    external!("C23 7.12.11", "nextdownl"),
    external!("C23 7.12.11", "canonicalize"),
    external!("C23 7.12.11", "canonicalizef"),
    external!("C23 7.12.11", "canonicalizel"),
    // §7.12.12 Maximum, minimum, and positive difference functions
    external!("7.12.12.1", "fdim"),
    external!("7.12.12.1", "fdimf"),
    external!("7.12.12.1", "fdiml"),
    external!("7.12.12.2", "fmax"),
    external!("7.12.12.2", "fmaxf"),
    external!("7.12.12.2", "fmaxl"),
    external!("7.12.12.3", "fmin"),
    external!("7.12.12.3", "fminf"),
    external!("7.12.12.3", "fminl"),
    external!("C23 7.12.12", "fmaximum"),
    external!("C23 7.12.12", "fmaximumf"),
    external!("C23 7.12.12", "fmaximuml"),
    external!("C23 7.12.12", "fminimum"),
    external!("C23 7.12.12", "fminimumf"),
    external!("C23 7.12.12", "fminimuml"),
    external!("C23 7.12.12", "fmaximum_num"),
    external!("C23 7.12.12", "fmaximum_numf"),
    external!("C23 7.12.12", "fmaximum_numl"),
    external!("C23 7.12.12", "fminimum_num"),
    external!("C23 7.12.12", "fminimum_numf"),
    external!("C23 7.12.12", "fminimum_numl"),
    external!("C23 7.12.12", "fmaximum_mag"),
    external!("C23 7.12.12", "fmaximum_magf"),
    external!("C23 7.12.12", "fmaximum_magl"),
    external!("C23 7.12.12", "fminimum_mag"),
    external!("C23 7.12.12", "fminimum_magf"),
    external!("C23 7.12.12", "fminimum_magl"),
    external!("C23 7.12.12", "fmaximum_mag_num"),
    external!("C23 7.12.12", "fmaximum_mag_numf"),
    external!("C23 7.12.12", "fmaximum_mag_numl"),
    external!("C23 7.12.12", "fminimum_mag_num"),
    external!("C23 7.12.12", "fminimum_mag_numf"),
    external!("C23 7.12.12", "fminimum_mag_numl"),
    // §7.12.13 Floating multiply-add
    external!("7.12.13.1", "fma"),
    external!("7.12.13.1", "fmaf"),
    external!("7.12.13.1", "fmal"),
    // C23 Narrowing operations (§7.12.14)
    external!("C23 7.12.14", "fadd"),
    external!("C23 7.12.14", "faddl"),
    external!("C23 7.12.14", "daddl"),
    external!("C23 7.12.14", "fsub"),
    external!("C23 7.12.14", "fsubl"),
    external!("C23 7.12.14", "dsubl"),
    external!("C23 7.12.14", "fmul"),
    external!("C23 7.12.14", "fmull"),
    external!("C23 7.12.14", "dmull"),
    external!("C23 7.12.14", "fdiv"),
    external!("C23 7.12.14", "fdivl"),
    external!("C23 7.12.14", "ddivl"),
    external!("C23 7.12.14", "ffma"),
    external!("C23 7.12.14", "ffmal"),
    external!("C23 7.12.14", "dfmal"),
    external!("C23 7.12.14", "fsqrt"),
    external!("C23 7.12.14", "fsqrtl"),
    external!("C23 7.12.14", "dsqrtl"),
    // C23 Total order and payload functions (§7.12.15)
    external!("C23 7.12.15", "totalorder"),
    external!("C23 7.12.15", "totalorderf"),
    external!("C23 7.12.15", "totalorderl"),
    external!("C23 7.12.15", "totalordermag"),
    external!("C23 7.12.15", "totalordermagf"),
    external!("C23 7.12.15", "totalordermagl"),
    external!("C23 7.12.15", "getpayload"),
    external!("C23 7.12.15", "getpayloadf"),
    external!("C23 7.12.15", "getpayloadl"),
    external!("C23 7.12.15", "setpayload"),
    external!("C23 7.12.15", "setpayloadf"),
    external!("C23 7.12.15", "setpayloadl"),
    external!("C23 7.12.15", "setpayloadsig"),
    external!("C23 7.12.15", "setpayloadsigf"),
    external!("C23 7.12.15", "setpayloadsigl"),
    // <stdio.h> §7.21
    external!("7.21.4", "remove"),
    external!("7.21.4", "rename"),
    external!("7.21.4", "tmpfile"),
    external!("7.21.4", "tmpnam"),
    external!("7.21.5", "fclose"),
    external!("7.21.5", "fflush"),
    external!("7.21.5", "fopen"),
    external!("7.21.5", "freopen"),
    external!("7.21.5", "setbuf"),
    external!("7.21.5", "setvbuf"),
    external!("7.21.6", "fprintf"),
    external!("7.21.6", "fscanf"),
    external!("7.21.6", "printf"),
    external!("7.21.6", "scanf"),
    external!("7.21.6", "snprintf"),
    external!("7.21.6", "sprintf"),
    external!("7.21.6", "sscanf"),
    external!("7.21.6", "vfprintf"),
    external!("7.21.6", "vfscanf"),
    external!("7.21.6", "vprintf"),
    external!("7.21.6", "vscanf"),
    external!("7.21.6", "vsnprintf"),
    external!("7.21.6", "vsprintf"),
    external!("7.21.6", "vsscanf"),
    external!("7.21.7", "fgetc"),
    external!("7.21.7", "fgets"),
    external!("7.21.7", "fputc"),
    external!("7.21.7", "fputs"),
    external!("7.21.7", "getc"),
    external!("7.21.7", "getchar"),
    external!("7.21.7", "putc"),
    external!("7.21.7", "putchar"),
    external!("7.21.7", "puts"),
    external!("7.21.7", "ungetc"),
    external!("C99 7.19.7.7", "gets"),
    external!("7.21.8", "fread"),
    external!("7.21.8", "fwrite"),
    external!("7.21.9", "fgetpos"),
    external!("7.21.9", "fseek"),
    external!("7.21.9", "fsetpos"),
    external!("7.21.9", "ftell"),
    external!("7.21.9", "rewind"),
    external!("7.21.10", "clearerr"),
    external!("7.21.10", "feof"),
    external!("7.21.10", "ferror"),
    external!("7.21.10", "perror"),
    // <stdlib.h> §7.22
    // Annex K の `_s` 群はヘッダをまたぐため、ヘッダ別のこの群には入れない。
    // C23 の 10 進浮動小数点（`strfromd32` `strtod32` など）は §6.4.2 の
    // potentially reserved で、提供の有無が処理系に依存し和集合を数え上げる根拠に
    // できないので個別行にしない。ただし §7.31.13 の `str` + 英小文字の行が拾うため、
    // 改名はされる。
    external!("7.22.1.1", "atof"),
    external!("7.22.1.2", "atoi"),
    external!("7.22.1.2", "atol"),
    external!("7.22.1.2", "atoll"),
    external!("C23 7.24.1.3", "strfromd"),
    external!("C23 7.24.1.3", "strfromf"),
    external!("C23 7.24.1.3", "strfroml"),
    external!("7.22.1.3", "strtod"),
    external!("7.22.1.3", "strtof"),
    external!("7.22.1.3", "strtold"),
    external!("7.22.1.4", "strtol"),
    external!("7.22.1.4", "strtoll"),
    external!("7.22.1.4", "strtoul"),
    external!("7.22.1.4", "strtoull"),
    external!("7.22.2.1", "rand"),
    external!("7.22.2.2", "srand"),
    external!("C11 7.22.3.1", "aligned_alloc"),
    external!("7.22.3.2", "calloc"),
    external!("7.22.3.3", "free"),
    external!("C23 7.24.3.4", "free_sized"),
    external!("C23 7.24.3.5", "free_aligned_sized"),
    external!("7.22.3.4", "malloc"),
    external!("7.22.3.5", "realloc"),
    external!("7.22.4.1", "abort"),
    external!("7.22.4.2", "atexit"),
    external!("C11 7.22.4.3", "at_quick_exit"),
    external!("7.22.4.4", "exit"),
    external!("7.22.4.5", "_Exit"),
    external!("7.22.4.6", "getenv"),
    external!("C11 7.22.4.7", "quick_exit"),
    external!("7.22.4.8", "system"),
    external!("7.22.5.1", "bsearch"),
    external!("7.22.5.2", "qsort"),
    external!("7.22.6.1", "abs"),
    external!("7.22.6.1", "labs"),
    external!("7.22.6.1", "llabs"),
    external!("7.22.6.2", "div"),
    external!("7.22.6.2", "ldiv"),
    external!("7.22.6.2", "lldiv"),
    external!("7.22.7.1", "mblen"),
    external!("7.22.7.2", "mbtowc"),
    external!("7.22.7.3", "wctomb"),
    external!("7.22.8.1", "mbstowcs"),
    external!("7.22.8.2", "wcstombs"),
    external!("C23 7.24.9.1", "memalignment"),
    // <string.h> §7.24
    external!("7.24.2", "memcpy"),
    external!("7.24.2", "memmove"),
    external!("7.24.2", "strcpy"),
    external!("7.24.2", "strncpy"),
    external!("7.24.3", "strcat"),
    external!("7.24.3", "strncat"),
    external!("7.24.4", "memcmp"),
    external!("7.24.4", "strcmp"),
    external!("7.24.4", "strcoll"),
    external!("7.24.4", "strncmp"),
    external!("7.24.4", "strxfrm"),
    external!("7.24.5", "memchr"),
    external!("7.24.5", "strchr"),
    external!("7.24.5", "strcspn"),
    external!("7.24.5", "strpbrk"),
    external!("7.24.5", "strrchr"),
    external!("7.24.5", "strspn"),
    external!("7.24.5", "strstr"),
    external!("7.24.5", "strtok"),
    external!("7.24.6", "memset"),
    external!("7.24.6", "strerror"),
    external!("7.24.6", "strlen"),
    external!("C23 7.26.2.2", "memccpy"),
    external!("C23 7.26.6.2", "memset_explicit"),
    external!("C23 7.26.2.6", "strdup"),
    external!("C23 7.26.2.7", "strndup"),
    // <time.h> §7.27
    external!("7.27.2.1", "clock"),
    external!("7.27.2.2", "difftime"),
    external!("7.27.2.3", "mktime"),
    external!("C23 7.29.2.4", "timegm"),
    external!("7.27.2.4", "time"),
    external!("C11 7.27.2.5", "timespec_get"),
    external!("C23 7.29.2.7", "timespec_getres"),
    external!("7.27.3.1", "asctime"),
    external!("7.27.3.2", "ctime"),
    external!("7.27.3.3", "gmtime"),
    external!("C23 7.29.3.3", "gmtime_r"),
    external!("7.27.3.4", "localtime"),
    external!("C23 7.29.3.4", "localtime_r"),
    external!("7.27.3.5", "strftime"),
    // <wchar.h> §7.29
    external!("7.29.2", "fwprintf"),
    external!("7.29.2", "fwscanf"),
    external!("7.29.2", "swprintf"),
    external!("7.29.2", "swscanf"),
    external!("7.29.2", "vfwprintf"),
    external!("7.29.2", "vfwscanf"),
    external!("7.29.2", "vswprintf"),
    external!("7.29.2", "vswscanf"),
    external!("7.29.2", "vwprintf"),
    external!("7.29.2", "vwscanf"),
    external!("7.29.2", "wprintf"),
    external!("7.29.2", "wscanf"),
    external!("7.29.3", "fgetwc"),
    external!("7.29.3", "fgetws"),
    external!("7.29.3", "fputwc"),
    external!("7.29.3", "fputws"),
    external!("7.29.3", "fwide"),
    external!("7.29.3", "getwc"),
    external!("7.29.3", "getwchar"),
    external!("7.29.3", "putwc"),
    external!("7.29.3", "putwchar"),
    external!("7.29.3", "ungetwc"),
    external!("7.29.4.1", "wcstod"),
    external!("7.29.4.1", "wcstof"),
    external!("7.29.4.1", "wcstold"),
    external!("7.29.4.1", "wcstol"),
    external!("7.29.4.1", "wcstoll"),
    external!("7.29.4.1", "wcstoul"),
    external!("7.29.4.1", "wcstoull"),
    external!("7.29.4.2", "wcscpy"),
    external!("7.29.4.2", "wcsncpy"),
    external!("7.29.4.2", "wmemcpy"),
    external!("7.29.4.2", "wmemmove"),
    external!("7.29.4.3", "wcscat"),
    external!("7.29.4.3", "wcsncat"),
    external!("7.29.4.4", "wcscmp"),
    external!("7.29.4.4", "wcscoll"),
    external!("7.29.4.4", "wcsncmp"),
    external!("7.29.4.4", "wcsxfrm"),
    external!("7.29.4.4", "wmemcmp"),
    external!("7.29.4.5", "wcschr"),
    external!("7.29.4.5", "wcscspn"),
    external!("7.29.4.5", "wcspbrk"),
    external!("7.29.4.5", "wcsrchr"),
    external!("7.29.4.5", "wcsspn"),
    external!("7.29.4.5", "wcsstr"),
    external!("7.29.4.5", "wcstok"),
    external!("7.29.4.5", "wmemchr"),
    external!("7.29.4.6", "wcslen"),
    external!("7.29.4.6", "wmemset"),
    external!("7.29.5", "wcsftime"),
    external!("7.29.6.1", "btowc"),
    external!("7.29.6.1", "wctob"),
    external!("7.29.6.2", "mbsinit"),
    external!("7.29.6.3", "mbrlen"),
    external!("7.29.6.3", "mbrtowc"),
    external!("7.29.6.3", "wcrtomb"),
    external!("7.29.6.4", "mbsrtowcs"),
    external!("7.29.6.4", "wcsrtombs"),
    // <wctype.h> §7.30
    external!("7.30.2.1", "iswalnum"),
    external!("7.30.2.1", "iswalpha"),
    external!("7.30.2.1", "iswblank"),
    external!("7.30.2.1", "iswcntrl"),
    external!("7.30.2.1", "iswdigit"),
    external!("7.30.2.1", "iswgraph"),
    external!("7.30.2.1", "iswlower"),
    external!("7.30.2.1", "iswprint"),
    external!("7.30.2.1", "iswpunct"),
    external!("7.30.2.1", "iswspace"),
    external!("7.30.2.1", "iswupper"),
    external!("7.30.2.1", "iswxdigit"),
    external!("7.30.2.2", "iswctype"),
    external!("7.30.2.2", "wctype"),
    external!("7.30.3.1", "towlower"),
    external!("7.30.3.1", "towupper"),
    external!("7.30.3.2", "towctrans"),
    external!("7.30.3.2", "wctrans"),
    // マクロとして規定される名前（`errno` `setjmp` `va_start`、§7.17 の総称関数）も行にする。
    // §7.1.3 は `errno` を外部リンケージ識別子と並べて名指しし、残りも規格が呼び出し可能な
    // 識別子として提示している。改名は Cytlus 側の受理を変えないので、取りこぼしより過剰を選ぶ。
    external!("7.5", "errno"),
    external!("7.6.2.1", "feclearexcept"),
    external!("7.6.2.2", "fegetexceptflag"),
    external!("7.6.2.3", "feraiseexcept"),
    external!("7.6.2.4", "fesetexceptflag"),
    external!("7.6.2.5", "fetestexcept"),
    external!("C23 7.6", "fesetexcept"),
    external!("C23 7.6", "fetestexceptflag"),
    external!("7.6.3.1", "fegetround"),
    external!("7.6.3.2", "fesetround"),
    external!("C23 7.6", "fegetmode"),
    external!("C23 7.6", "fesetmode"),
    // §7.6.5 の 10 進浮動小数点。`__STDC_IEC_60559_DFP__` を条件に宣言されるが、
    // Requirement 2.15 のとおり条件の成否を判定へ持ち込まない。
    external!("C23 7.6", "fe_dec_getround"),
    external!("C23 7.6", "fe_dec_setround"),
    external!("7.6.4.1", "fegetenv"),
    external!("7.6.4.2", "feholdexcept"),
    external!("7.6.4.3", "fesetenv"),
    external!("7.6.4.4", "feupdateenv"),
    external!("7.11.1.1", "setlocale"),
    external!("7.11.2.1", "localeconv"),
    external!("7.13.1.1", "setjmp"),
    external!("7.13.2.1", "longjmp"),
    external!("7.14.1.1", "signal"),
    external!("7.14.2.1", "raise"),
    // §7.16.1 は `va_start` と `va_arg` を「マクロであって関数ではない」と定め、
    // §7.17.3.1 は `kill_dependency` を総称の引数型を取るマクロとしてのみ定めるので、
    // どれも外部リンケージを持たない。予約はヘッダを取り込んだときにだけ効き、prelude は
    // `<stdarg.h>` も `<stdatomic.h>` も取り込まないので行を持たない。同じ節の `va_copy`
    // と `va_end` はマクロか外部リンケージ識別子かが未規定で、§7.1.3 の脚注が `setjmp`
    // `math_errhandling` と並べて予約される外部名に数えるため、こちらは行を持つ。
    external!("7.16.1.2", "va_copy"),
    external!("7.16.1.3", "va_end"),
    external!("C11 7.17.2.2", "atomic_init"),
    external!("C11 7.17.4.1", "atomic_thread_fence"),
    external!("C11 7.17.4.2", "atomic_signal_fence"),
    external!("C11 7.17.5.1", "atomic_is_lock_free"),
    external!("C11 7.17.7.1", "atomic_store"),
    external!("C11 7.17.7.1", "atomic_store_explicit"),
    external!("C11 7.17.7.2", "atomic_load"),
    external!("C11 7.17.7.2", "atomic_load_explicit"),
    external!("C11 7.17.7.3", "atomic_exchange"),
    external!("C11 7.17.7.3", "atomic_exchange_explicit"),
    external!("C11 7.17.7.4", "atomic_compare_exchange_strong"),
    external!("C11 7.17.7.4", "atomic_compare_exchange_strong_explicit"),
    external!("C11 7.17.7.4", "atomic_compare_exchange_weak"),
    external!("C11 7.17.7.4", "atomic_compare_exchange_weak_explicit"),
    external!("C11 7.17.7.5", "atomic_fetch_add"),
    external!("C11 7.17.7.5", "atomic_fetch_add_explicit"),
    external!("C11 7.17.7.5", "atomic_fetch_sub"),
    external!("C11 7.17.7.5", "atomic_fetch_sub_explicit"),
    external!("C11 7.17.7.5", "atomic_fetch_or"),
    external!("C11 7.17.7.5", "atomic_fetch_or_explicit"),
    external!("C11 7.17.7.5", "atomic_fetch_xor"),
    external!("C11 7.17.7.5", "atomic_fetch_xor_explicit"),
    external!("C11 7.17.7.5", "atomic_fetch_and"),
    external!("C11 7.17.7.5", "atomic_fetch_and_explicit"),
    external!("C11 7.17.8.1", "atomic_flag_test_and_set"),
    external!("C11 7.17.8.1", "atomic_flag_test_and_set_explicit"),
    external!("C11 7.17.8.2", "atomic_flag_clear"),
    external!("C11 7.17.8.2", "atomic_flag_clear_explicit"),
    external!("C11 7.26.2.1", "call_once"),
    external!("C11 7.26.3.1", "cnd_broadcast"),
    external!("C11 7.26.3.2", "cnd_destroy"),
    external!("C11 7.26.3.3", "cnd_init"),
    external!("C11 7.26.3.4", "cnd_signal"),
    external!("C11 7.26.3.5", "cnd_timedwait"),
    external!("C11 7.26.3.6", "cnd_wait"),
    external!("C11 7.26.4.1", "mtx_destroy"),
    external!("C11 7.26.4.2", "mtx_init"),
    external!("C11 7.26.4.3", "mtx_lock"),
    external!("C11 7.26.4.4", "mtx_timedlock"),
    external!("C11 7.26.4.5", "mtx_trylock"),
    external!("C11 7.26.4.6", "mtx_unlock"),
    external!("C11 7.26.5.1", "thrd_create"),
    external!("C11 7.26.5.2", "thrd_current"),
    external!("C11 7.26.5.3", "thrd_detach"),
    external!("C11 7.26.5.4", "thrd_equal"),
    external!("C11 7.26.5.5", "thrd_exit"),
    external!("C11 7.26.5.6", "thrd_join"),
    external!("C11 7.26.5.7", "thrd_sleep"),
    external!("C11 7.26.5.8", "thrd_yield"),
    external!("C11 7.26.6.1", "tss_create"),
    external!("C11 7.26.6.2", "tss_delete"),
    external!("C11 7.26.6.3", "tss_get"),
    external!("C11 7.26.6.4", "tss_set"),
    external!("C11 7.28.1.1", "mbrtoc16"),
    external!("C11 7.28.1.2", "c16rtomb"),
    external!("C11 7.28.1.3", "mbrtoc32"),
    external!("C11 7.28.1.4", "c32rtomb"),
    external!("C23 7.30.1", "mbrtoc8"),
    external!("C23 7.30.1", "c8rtomb"),
    // Annex K はヘッダ別の通常群と分け、マクロ・型名・外部リンケージ関数を 1 群にする。
    // 実装が境界検査インターフェースを定義する場合にだけ公開されるが、条件の成否は判定へ
    // 持ち込まない。マクロと型名は prelude の 4 ヘッダに由来するものだけを、関数名は
    // include 対象にかかわらず全ヘッダから拾う。
    header_macro!("C11/C17/C23 K.3.4", Stdint, "RSIZE_MAX"),
    header_macro!("C11/C17/C23 K.3.5", Stdio, "L_tmpnam_s"),
    header_macro!("C11/C17/C23 K.3.5", Stdio, "TMP_MAX_S"),
    header_name!("C11/C17/C23 K.3.5", Stdio, "errno_t"),
    header_name!("C11/C17/C23 K.3.5", Stdio, "rsize_t"),
    header_name!("C11/C17/C23 K.3.6", Stdlib, "errno_t"),
    header_name!("C11/C17/C23 K.3.6", Stdlib, "rsize_t"),
    header_name!("C11/C17/C23 K.3.6", Stdlib, "constraint_handler_t"),
    // `mem` / `str` / `wcs` + 英小文字で既存の接頭辞規則に当たる名前は重ねない。
    external!("C11/C17/C23 K.3.5.1.1", "tmpfile_s"),
    external!("C11/C17/C23 K.3.5.1.2", "tmpnam_s"),
    external!("C11/C17/C23 K.3.5.2.1", "fopen_s"),
    external!("C11/C17/C23 K.3.5.2.2", "freopen_s"),
    external!("C11/C17/C23 K.3.5.3.2", "fprintf_s"),
    external!("C11/C17/C23 K.3.5.3.3", "fscanf_s"),
    external!("C11/C17/C23 K.3.5.3.4", "printf_s"),
    external!("C11/C17/C23 K.3.5.3.5", "scanf_s"),
    external!("C11/C17/C23 K.3.5.3.6", "snprintf_s"),
    external!("C11/C17/C23 K.3.5.3.7", "sprintf_s"),
    external!("C11/C17/C23 K.3.5.3.8", "sscanf_s"),
    external!("C11/C17/C23 K.3.5.3.9", "vfprintf_s"),
    external!("C11/C17/C23 K.3.5.3.10", "vfscanf_s"),
    external!("C11/C17/C23 K.3.5.3.11", "vprintf_s"),
    external!("C11/C17/C23 K.3.5.3.12", "vscanf_s"),
    external!("C11/C17/C23 K.3.5.3.13", "vsnprintf_s"),
    external!("C11/C17/C23 K.3.5.3.14", "vsprintf_s"),
    external!("C11/C17/C23 K.3.5.3.15", "vsscanf_s"),
    external!("C11/C17/C23 K.3.5.4.1", "gets_s"),
    external!("C11/C17/C23 K.3.6.1.1", "set_constraint_handler_s"),
    external!("C11/C17/C23 K.3.6.1.2", "abort_handler_s"),
    external!("C11/C17/C23 K.3.6.1.3", "ignore_handler_s"),
    external!("C11/C17/C23 K.3.6.2.1", "getenv_s"),
    external!("C11/C17/C23 K.3.6.3.2", "bsearch_s"),
    external!("C11/C17/C23 K.3.6.3.3", "qsort_s"),
    external!("C11/C17/C23 K.3.6.4.1", "wctomb_s"),
    external!("C11/C17/C23 K.3.6.5.1", "mbstowcs_s"),
    external!("C11/C17/C23 K.3.8.3.2", "asctime_s"),
    external!("C11/C17/C23 K.3.8.3.3", "ctime_s"),
    external!("C11/C17/C23 K.3.8.3.4", "gmtime_s"),
    external!("C11/C17/C23 K.3.8.3.5", "localtime_s"),
    external!("C11/C17/C23 K.3.9.2.1", "fwprintf_s"),
    external!("C11/C17/C23 K.3.9.2.2", "fwscanf_s"),
    external!("C11/C17/C23 K.3.9.2.3", "snwprintf_s"),
    external!("C11/C17/C23 K.3.9.2.4", "swprintf_s"),
    external!("C11/C17/C23 K.3.9.2.5", "swscanf_s"),
    external!("C11/C17/C23 K.3.9.2.6", "vfwprintf_s"),
    external!("C11/C17/C23 K.3.9.2.7", "vfwscanf_s"),
    external!("C11/C17/C23 K.3.9.2.8", "vsnwprintf_s"),
    external!("C11/C17/C23 K.3.9.2.9", "vswprintf_s"),
    external!("C11/C17/C23 K.3.9.2.10", "vswscanf_s"),
    external!("C11/C17/C23 K.3.9.2.11", "vwprintf_s"),
    external!("C11/C17/C23 K.3.9.2.12", "vwscanf_s"),
    external!("C11/C17/C23 K.3.9.2.13", "wprintf_s"),
    external!("C11/C17/C23 K.3.9.2.14", "wscanf_s"),
    external!("C11/C17/C23 K.3.9.3.1.3", "wmemcpy_s"),
    external!("C11/C17/C23 K.3.9.3.1.4", "wmemmove_s"),
    external!("C11/C17/C23 K.3.9.4.1.2", "wcrtomb_s"),
    external!("C11/C17/C23 K.3.9.4.2.2", "mbsrtowcs_s"),
    // future library directions が外部名として予約するパターン。同じ形を 2 つの
    // サブクローズが予約する場合も行を分ける。サブクローズを 1 つ落としたとき、
    // 消える行がそのサブクローズの分だけになる。
    // §7.31.1 は将来追加する複素数関数を名指しで予約する。接頭辞では表せないので個別行になる。
    external!("7.31.1", "cerf"),
    external!("7.31.1", "cerff"),
    external!("7.31.1", "cerfl"),
    external!("7.31.1", "cerfc"),
    external!("7.31.1", "cerfcf"),
    external!("7.31.1", "cerfcl"),
    external!("7.31.1", "cexp2"),
    external!("7.31.1", "cexp2f"),
    external!("7.31.1", "cexp2l"),
    external!("7.31.1", "cexpm1"),
    external!("7.31.1", "cexpm1f"),
    external!("7.31.1", "cexpm1l"),
    external!("7.31.1", "clog10"),
    external!("7.31.1", "clog10f"),
    external!("7.31.1", "clog10l"),
    external!("7.31.1", "clog1p"),
    external!("7.31.1", "clog1pf"),
    external!("7.31.1", "clog1pl"),
    external!("7.31.1", "clog2"),
    external!("7.31.1", "clog2f"),
    external!("7.31.1", "clog2l"),
    external!("7.31.1", "clgamma"),
    external!("7.31.1", "clgammaf"),
    external!("7.31.1", "clgammal"),
    external!("7.31.1", "ctgamma"),
    external!("7.31.1", "ctgammaf"),
    external!("7.31.1", "ctgammal"),
    external!("C23 7.33.1", "cacospi"),
    external!("C23 7.33.1", "cacospif"),
    external!("C23 7.33.1", "cacospil"),
    external!("C23 7.33.1", "casinpi"),
    external!("C23 7.33.1", "casinpif"),
    external!("C23 7.33.1", "casinpil"),
    external!("C23 7.33.1", "catanpi"),
    external!("C23 7.33.1", "catanpif"),
    external!("C23 7.33.1", "catanpil"),
    external!("C23 7.33.1", "ccompoundn"),
    external!("C23 7.33.1", "ccompoundnf"),
    external!("C23 7.33.1", "ccompoundnl"),
    external!("C23 7.33.1", "ccospi"),
    external!("C23 7.33.1", "ccospif"),
    external!("C23 7.33.1", "ccospil"),
    external!("C23 7.33.1", "cexp10m1"),
    external!("C23 7.33.1", "cexp10m1f"),
    external!("C23 7.33.1", "cexp10m1l"),
    external!("C23 7.33.1", "cexp10"),
    external!("C23 7.33.1", "cexp10f"),
    external!("C23 7.33.1", "cexp10l"),
    external!("C23 7.33.1", "cexp2m1"),
    external!("C23 7.33.1", "cexp2m1f"),
    external!("C23 7.33.1", "cexp2m1l"),
    external!("C23 7.33.1", "clog10p1"),
    external!("C23 7.33.1", "clog10p1f"),
    external!("C23 7.33.1", "clog10p1l"),
    external!("C23 7.33.1", "clog2p1"),
    external!("C23 7.33.1", "clog2p1f"),
    external!("C23 7.33.1", "clog2p1l"),
    external!("C23 7.33.1", "clogp1"),
    external!("C23 7.33.1", "clogp1f"),
    external!("C23 7.33.1", "clogp1l"),
    external!("C23 7.33.1", "cpown"),
    external!("C23 7.33.1", "cpownf"),
    external!("C23 7.33.1", "cpownl"),
    external!("C23 7.33.1", "cpowr"),
    external!("C23 7.33.1", "cpowrf"),
    external!("C23 7.33.1", "cpowrl"),
    external!("C23 7.33.1", "crootn"),
    external!("C23 7.33.1", "crootnf"),
    external!("C23 7.33.1", "crootnl"),
    external!("C23 7.33.1", "crsqrt"),
    external!("C23 7.33.1", "crsqrtf"),
    external!("C23 7.33.1", "crsqrtl"),
    external!("C23 7.33.1", "csinpi"),
    external!("C23 7.33.1", "csinpif"),
    external!("C23 7.33.1", "csinpil"),
    external!("C23 7.33.1", "ctanpi"),
    external!("C23 7.33.1", "ctanpif"),
    external!("C23 7.33.1", "ctanpil"),
    external_prefix!("7.31.2", "is", "isalpha", "isAlpha"),
    external_prefix!("7.31.2", "to", "tolower", "toLower"),
    external_prefix!("C11 7.31.8", "atomic_", "atomic_load", "atomic_Load"),
    external_prefix!("7.31.12", "str", "strtod", "strTod"),
    external_prefix!("7.31.13", "str", "strcpy", "strCpy"),
    external_prefix!("7.31.13", "mem", "memcpy", "memCpy"),
    external_prefix!("7.31.13", "wcs", "wcscpy", "wcsCpy"),
    external_prefix!("C11 7.31.15", "cnd_", "cnd_wait", "cnd_Wait"),
    external_prefix!("C11 7.31.15", "mtx_", "mtx_lock", "mtx_Lock"),
    external_prefix!("C11 7.31.15", "thrd_", "thrd_join", "thrd_Join"),
    external_prefix!("C11 7.31.15", "tss_", "tss_get", "tss_Get"),
    external_prefix!("7.31.16", "wcs", "wcscpy", "wcsCpy"),
    external_prefix!("7.31.17", "is", "iswalpha", "isWalpha"),
    external_prefix!("7.31.17", "to", "towlower", "toWlower"),
    // C23 の future library directions で本文が変わった項。番号は §7.33 で、C11 の §7.31 に
    // `<float.h>` `<math.h>` `<stdbit.h>` `<stdckdint.h>` の 4 項が加わって以降が繰り下がる
    // （C11 §7.31.8 が C23 §7.33.10、C11 §7.31.10 が C23 §7.33.14）。本文が C11 と同じ項は
    // 上の行が既に覆うので重ねない。`<float.h>` はマクロだけを予約するので行を持たない。
    external_prefix!("C23 7.33.6", "str", "strtoimax", "strToimax"),
    external_prefix!("C23 7.33.6", "wcs", "wcstoimax", "wcsToimax"),
    external_prefix!("C23 7.33.8", "is", "isgreater", "isGreater"),
    external_bare_prefix!("C23 7.33.8", "cr_", "cr_sin", "crsin"),
    external_bare_prefix!("C23 7.33.12", "stdc_", "stdc_count_ones", "stdccount_ones"),
    external_bare_prefix!("C23 7.33.13", "ckd_", "ckd_add", "ckdadd"),
    external_prefix!("C23 7.33.16", "wcs", "wcstod", "wcsTod"),
    ReservedRule {
        clause: "7.1.3",
        header: None,
        matcher: Matcher::Underscore(UnderscoreForm::Double),
        position: RulePosition::AnyPosition,
        class: RuleClass::Remapped,
        positive: "__x",
        negative: "_x",
    },
    ReservedRule {
        clause: "7.1.3",
        header: None,
        matcher: Matcher::Underscore(UnderscoreForm::UpperAfter),
        position: RulePosition::AnyPosition,
        class: RuleClass::Remapped,
        positive: "_X",
        negative: "_x",
    },
    ReservedRule {
        clause: "7.1.3",
        header: None,
        matcher: Matcher::Underscore(UnderscoreForm::Other),
        position: RulePosition::FileScopeOnly,
        class: RuleClass::Remapped,
        positive: "_x",
        // 隣接例は 1 文字だけ違え、隣の形（`_` + 英大文字）へ落ちる名前を選ぶ。
        // 3 つのアンダースコア形が同じ位置で交わらないことが、ここで固定される。
        negative: "_X",
    },
];

/// 生成 C の prelude が include するヘッダ 1 件です。
pub struct PreludeHeader {
    /// codegen は綴りだけを出します。この列は、ヘッダを足して規則を書き忘れていないかを
    /// `RULES` と突き合わせるテストが読みます。
    #[allow(dead_code)]
    pub id: HeaderId,
    pub spelling: &'static str,
    /// freestanding の出力が取り込むか。ホスト環境の関数や入出力を持ち込まないヘッダだけが true。
    pub freestanding: bool,
}

/// 生成 C の prelude が出す typedef 1 件です。
pub struct PreludeTypedef {
    pub source: &'static str,
    pub alias: &'static str,
}

pub const HEADERS: [PreludeHeader; 4] = [
    PreludeHeader {
        id: HeaderId::Stdint,
        spelling: "#include <stdint.h>",
        freestanding: true,
    },
    PreludeHeader {
        id: HeaderId::Stdio,
        spelling: "#include <stdio.h>",
        freestanding: false,
    },
    PreludeHeader {
        id: HeaderId::Stdbool,
        spelling: "#include <stdbool.h>",
        freestanding: true,
    },
    PreludeHeader {
        id: HeaderId::Stdlib,
        spelling: "#include <stdlib.h>",
        freestanding: false,
    },
];

pub const TYPEDEFS: [PreludeTypedef; 10] = [
    PreludeTypedef {
        source: "int8_t",
        alias: "i8",
    },
    PreludeTypedef {
        source: "int16_t",
        alias: "i16",
    },
    PreludeTypedef {
        source: "int32_t",
        alias: "i32",
    },
    PreludeTypedef {
        source: "int64_t",
        alias: "i64",
    },
    PreludeTypedef {
        source: "uint8_t",
        alias: "u8",
    },
    PreludeTypedef {
        source: "uint16_t",
        alias: "u16",
    },
    PreludeTypedef {
        source: "uint32_t",
        alias: "u32",
    },
    PreludeTypedef {
        source: "uint64_t",
        alias: "u64",
    },
    PreludeTypedef {
        source: "float",
        alias: "f32",
    },
    PreludeTypedef {
        source: "double",
        alias: "f64",
    },
];

/// 生成 C のランタイムが依存する標準ライブラリ識別子です。
///
/// 依存する名前が全件ファイルスコープで改名対象になっている（ユーザーの同名関数に
/// 奪われない）ことを確かめるテストがこの一覧を読みます。停止の入口はこの一覧を
/// 分解して呼び出す形にすることで、要素が増えたときにコンパイルが壊れるようにしています。
pub const RUNTIME_DEPENDENCIES: [&str; 1] = ["abort"];

/// freestanding 出力で利用者が定義する停止ハンドラの名前。ユーザーの同名宣言に奪われないよう
/// ファイルスコープで改名対象にする。
pub const TRAP_HANDLER: &str = "cytlus_trap_handler";

pub(crate) const STDDEF_TYPE_NAMES: [&str; 5] =
    ["size_t", "ptrdiff_t", "wchar_t", "max_align_t", "nullptr_t"];

pub(crate) fn is_stddef_name(name: &str) -> bool {
    STDDEF_TYPE_NAMES.contains(&name) || matches!(name, "NULL" | "offsetof" | "unreachable")
}

pub(crate) fn is_stddef_remapped(name: &str, position: NamePosition) -> bool {
    match position {
        NamePosition::FileScope => {
            STDDEF_TYPE_NAMES.contains(&name) || matches!(name, "offsetof" | "unreachable")
        }
        NamePosition::BlockScope => STDDEF_TYPE_NAMES.contains(&name),
        NamePosition::Member => false,
    }
}

/// その位置で拒否する名前なら、その理由の種別を返します。
pub fn classify_rejected(name: &str, position: NamePosition) -> Option<RejectedKind> {
    RULES.iter().find_map(|rule| match rule.class {
        RuleClass::Rejected(kind) if rule.applies_at(position) && rule.matches(name) => Some(kind),
        _ => None,
    })
}

/// その位置で改名の対象になるかを返します。同じ位置で拒否する名前には `false` を返します。
pub fn is_remapped(name: &str, position: NamePosition) -> bool {
    if classify_rejected(name, position).is_some() {
        return false;
    }
    if !c_identifiers::is_identifier(name)
        || (position == NamePosition::FileScope && name == TRAP_HANDLER)
    {
        return true;
    }
    // 実在の処理系は include したheaderに他のheaderのマクロを持ち込む（MinGW・MSVCの<stdlib.h>は
    // <errno.h>の`errno`や`EDOM`を定義する）ので、標準マクロ名はどの位置でも生成Cに残さない。
    // <limits.h>の名前は既存の割当を動かさないようcnamesの後段で改名する。
    if crate::cmacros::is_standard_macro_name(name)
        && crate::cmacros::limits_macro_kind(name).is_none()
    {
        return true;
    }
    RULES.iter().any(|rule| {
        rule.class == RuleClass::Remapped && rule.applies_at(position) && rule.matches(name)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rule_matches_its_positive_and_misses_its_negative() {
        for rule in RULES {
            let row = format!("{} {}", rule.clause, rule.positive);
            assert!(rule.matches(rule.positive), "{row}");
            assert!(!rule.matches(rule.negative), "{row}");

            // どの行も FileScope では効くので、排他性はこの位置で全行について見られる。
            // 2 行に該当する名前がありうるので、種別ではなく拒否されることだけを見る。
            if let RuleClass::Rejected(_) = rule.class {
                assert!(
                    classify_rejected(rule.positive, NamePosition::FileScope).is_some(),
                    "{row}"
                );
                assert!(
                    !is_remapped(rule.positive, NamePosition::FileScope),
                    "{row}"
                );
            }
        }
    }

    #[test]
    fn rejected_rules_win_over_remapped_rules_at_the_same_position() {
        assert_eq!(
            classify_rejected("_IOFBF", NamePosition::FileScope),
            Some(RejectedKind::HeaderMacro)
        );
        assert!(!is_remapped("_IOFBF", NamePosition::FileScope));
    }

    #[test]
    fn unit_reservation_is_builtin_and_void_remains_a_keyword() {
        assert!(
            !TYPEDEFS
                .iter()
                .any(|ty| ty.alias == "Unit" || ty.source == "void")
        );
        assert_eq!(
            classify_rejected("Unit", NamePosition::FileScope),
            Some(RejectedKind::Builtin)
        );
        for position in [NamePosition::BlockScope, NamePosition::Member] {
            assert_eq!(classify_rejected("Unit", position), None);
        }
        for position in [
            NamePosition::FileScope,
            NamePosition::BlockScope,
            NamePosition::Member,
        ] {
            assert_eq!(
                classify_rejected("void", position),
                Some(RejectedKind::Keyword)
            );
            assert!(!prelude_type_rule_applies("void", position));
            assert!(!prelude_type_rule_applies("Unit", position));
        }
    }

    #[test]
    fn file_scope_only_rules_do_not_reach_the_other_positions() {
        assert_eq!(
            classify_rejected("int8_t", NamePosition::FileScope),
            Some(RejectedKind::PreludeType)
        );
        assert_eq!(classify_rejected("int8_t", NamePosition::BlockScope), None);
        assert_eq!(classify_rejected("int8_t", NamePosition::Member), None);

        assert!(is_remapped("abort", NamePosition::FileScope));
        assert!(!is_remapped("abort", NamePosition::BlockScope));

        assert!(is_remapped("__x", NamePosition::FileScope));
        assert!(is_remapped("__x", NamePosition::BlockScope));
        assert!(is_remapped("__x", NamePosition::Member));
    }

    /// `PreludeType` の行だけを走査します。位置依存が群として成り立つかは、
    /// 他の群に当たる名前（`float` などのキーワード）と混ざらない形でしか見られません。
    fn prelude_type_rule_applies(name: &str, position: NamePosition) -> bool {
        RULES.iter().any(|rule| {
            rule.class == RuleClass::Rejected(RejectedKind::PreludeType)
                && rule.applies_at(position)
                && rule.matches(name)
        })
    }

    #[test]
    fn prelude_typedefs_are_rejected_as_types_at_file_scope_only() {
        for typedef in TYPEDEFS {
            for name in [typedef.source, typedef.alias] {
                assert!(
                    prelude_type_rule_applies(name, NamePosition::FileScope),
                    "{name}"
                );
                assert!(
                    !prelude_type_rule_applies(name, NamePosition::BlockScope),
                    "{name}"
                );
                assert!(
                    !prelude_type_rule_applies(name, NamePosition::Member),
                    "{name}"
                );
                assert!(
                    classify_rejected(name, NamePosition::FileScope).is_some(),
                    "{name}"
                );

                // `float` `double` `void` は C のキーワードでもあるので、どの位置でも拒否される。
                // 残りは prelude の typedef としてだけ効くので、ファイルスコープの外では通る。
                let expected = match name {
                    "float" | "double" | "void" => Some(RejectedKind::Keyword),
                    _ => None,
                };
                assert_eq!(
                    classify_rejected(name, NamePosition::BlockScope),
                    expected,
                    "{name}"
                );
                assert_eq!(
                    classify_rejected(name, NamePosition::Member),
                    expected,
                    "{name}"
                );
            }
        }

        for rule in RULES
            .iter()
            .filter(|rule| rule.class == RuleClass::Rejected(RejectedKind::PreludeType))
        {
            let Matcher::Exact(name) = rule.matcher else {
                panic!("prelude type must be an exact-name rule: {}", rule.clause);
            };
            assert!(
                TYPEDEFS
                    .iter()
                    .any(|typedef| typedef.source == name || typedef.alias == name),
                "extra prelude type rule: {name}"
            );
        }
    }

    #[test]
    fn every_prelude_header_has_at_least_one_rule() {
        for header in HEADERS {
            assert!(
                RULES.iter().any(|rule| rule.header == Some(header.id)),
                "{}",
                header.spelling
            );
        }
    }

    #[test]
    fn header_derived_names_are_remapped_at_file_scope_only() {
        for name in [
            "int24_t",
            "uint24_t",
            "size_t",
            "FILE",
            "fpos_t",
            "wchar_t",
            "div_t",
            "ldiv_t",
            "lldiv_t",
            "once_flag",
        ] {
            assert!(is_remapped(name, NamePosition::FileScope), "{name}");
            assert!(!is_remapped(name, NamePosition::BlockScope), "{name}");
            assert!(!is_remapped(name, NamePosition::Member), "{name}");
        }
    }

    #[test]
    fn macro_only_library_names_are_not_reserved_anywhere() {
        // 節の見出しが「マクロ」であるものを外部リンケージ名として起こすと、prelude が
        // 取り込まないヘッダの名前まで改名してしまう。境界は節の本文が決める。
        for name in ["va_start", "va_arg", "kill_dependency"] {
            for position in [
                NamePosition::FileScope,
                NamePosition::BlockScope,
                NamePosition::Member,
            ] {
                assert!(!is_remapped(name, position), "{name}");
                assert_eq!(classify_rejected(name, position), None, "{name}");
            }
        }
        for name in ["va_copy", "va_end", "setjmp"] {
            assert!(is_remapped(name, NamePosition::FileScope), "{name}");
            assert!(!is_remapped(name, NamePosition::BlockScope), "{name}");
        }
    }

    #[test]
    fn keywords_and_header_macros_are_rejected_at_every_position() {
        // 宣言の 5 位置は 3 つの NamePosition へ落ちる。関数名と構造体名が FileScope、
        // ローカル名と仮引数名が BlockScope、フィールド名が Member である。
        let cases = [
            ("switch", RejectedKind::Keyword),
            ("constexpr", RejectedKind::Keyword),
            ("__bool_true_false_are_defined", RejectedKind::HeaderMacro),
            ("SIZE_MAX", RejectedKind::HeaderMacro),
            ("INT32_MIN", RejectedKind::HeaderMacro),
            ("NULL", RejectedKind::HeaderMacro),
            ("EXIT_SUCCESS", RejectedKind::HeaderMacro),
        ];
        for position in [
            NamePosition::FileScope,
            NamePosition::BlockScope,
            NamePosition::Member,
        ] {
            for (name, kind) in cases {
                assert_eq!(classify_rejected(name, position), Some(kind), "{name}");
            }
        }
    }

    #[test]
    fn external_linkage_names_are_remapped_at_file_scope_only() {
        // C の関数の中ではリンケージを持たず外側を隠すだけなので、ブロックスコープと
        // メンバ位置では同じ字面が正しい C になる。
        for name in [
            "remove",
            "printf",
            "strcpy",
            "isalpha",
            "wctype",
            "wctrans",
            "fgetwc",
            "mbsinit",
            "sin",
            "sinf",
            "sinl",
            "fabs",
            "cabs",
            "cpow",
            "creal",
            "csqrt",
            "hypot",
            "roundeven",
            "abs",
            "malloc",
            "atoi",
            "time",
            "free",
            "rand",
            "clock",
            "imaxabs",
            "timegm",
            "gmtime_r",
            "localtime_r",
            "raise",
            "signal",
            "longjmp",
            "setlocale",
            "feclearexcept",
            "fesetexcept",
            "fegetmode",
            "atomic_thread_fence",
            "atomic_fetch_add_explicit",
            "thrd_create",
            "mtx_lock",
            "tss_get",
            "call_once",
            "mbrtoc16",
            "mbrtoc8",
            "cerf",
            "ctgammal",
            "fe_dec_getround",
            "fe_dec_setround",
            "cacospi",
            "ctanpil",
            "cr_sin",
            "stdc_count_ones",
            "ckd_add",
        ] {
            assert!(is_remapped(name, NamePosition::FileScope), "{name}");
            assert!(!is_remapped(name, NamePosition::BlockScope), "{name}");
            assert!(!is_remapped(name, NamePosition::Member), "{name}");
        }
    }

    #[test]
    fn macro_names_of_headers_not_included_are_remapped_at_every_position() {
        for name in [
            "errno",
            "EDOM",
            "ERANGE",
            "EINVAL",
            "SIGINT",
            "LC_ALL",
            "I",
            "math_errhandling",
        ] {
            for position in [
                NamePosition::FileScope,
                NamePosition::BlockScope,
                NamePosition::Member,
            ] {
                assert!(is_remapped(name, position), "{name}");
            }
        }
    }

    #[test]
    fn future_direction_prefixes_stop_at_the_adjacent_name() {
        // 個別名の行では捕まらない、まだ規格に無い名前で見る。続く 1 文字を英大文字へ
        // 変えた隣接例が外れることが、接頭辞行が過剰一致していないことの証拠になる。
        let cases = [
            ("strdup", "strDup"),
            ("memccpy", "memCcpy"),
            ("wcsdup", "wcsDup"),
            ("isascii", "isAscii"),
            ("toascii", "toAscii"),
            // 規格にまだ無い名前で見る。個別行では拾えず、接頭辞行だけが受け止める。
            ("atomic_fetch_max", "atomic_Fetch"),
            ("cnd_reltimedwait", "cnd_Reltimedwait"),
            ("mtx_consistent", "mtx_Consistent"),
            ("thrd_setname", "thrd_Setname"),
            ("tss_reset", "tss_Reset"),
        ];
        for (positive, negative) in cases {
            assert!(is_remapped(positive, NamePosition::FileScope), "{positive}");
            assert!(
                !is_remapped(positive, NamePosition::BlockScope),
                "{positive}"
            );
            assert!(
                !is_remapped(negative, NamePosition::FileScope),
                "{negative}"
            );
        }
    }

    #[test]
    fn potentially_reserved_names_are_left_to_the_prefix_rules() {
        // 個別行を持たない名前なので、接頭辞行を外すか狭めるとこのケースも落ちる。
        for name in ["strtod32", "strtod64", "strtod128", "strfromd32"] {
            assert!(is_remapped(name, NamePosition::FileScope), "{name}");
            assert!(!is_remapped(name, NamePosition::BlockScope), "{name}");
        }
    }

    /// future library directions は 1 つの節の下にヘッダごとの項が並ぶので、そこだけ 1 階層深く見る。
    const FUTURE_DIRECTIONS: [(&str, u32, u32); 3] = [("", 7, 31), ("C11", 7, 31), ("C23", 7, 33)];

    /// 節番号から規格版と、ヘッダ 1 つを表すところまでを取り出します。
    fn header_clause(clause: &str) -> (String, u32, u32, u32) {
        let (version, number) = match clause.split_once(' ') {
            Some((version, number)) => (version.to_string(), number),
            None => (String::new(), clause),
        };
        let mut parts = number.split('.');
        let major = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
        let minor = parts.next().and_then(|part| part.parse().ok()).unwrap_or(0);
        let third = if FUTURE_DIRECTIONS.contains(&(version.as_str(), major, minor)) {
            parts.next().and_then(|part| part.parse().ok()).unwrap_or(0)
        } else {
            0
        };
        (version, major, minor, third)
    }

    #[test]
    fn external_linkage_rules_cover_every_expected_subclause() {
        // サブクローズを 1 つ落としても、行が減るだけで他のテストは緑のままになる。
        // 群の単位で取りこぼしたことは、節番号の一覧を突き合わせないと見えない。
        let mut actual: Vec<(String, u32, u32, u32)> = RULES
            .iter()
            .filter(|rule| {
                rule.class == RuleClass::Remapped
                    && rule.header.is_none()
                    && matches!(rule.position, RulePosition::FileScopeOnly)
                    && !matches!(rule.matcher, Matcher::Underscore(_))
                    && !rule.clause.contains("K.3")
            })
            .map(|rule| header_clause(rule.clause))
            .collect();
        actual.sort();
        actual.dedup();

        let expected: Vec<(String, u32, u32, u32)> = [
            ("", 7, 3, 0),
            ("", 7, 4, 0),
            ("", 7, 5, 0),
            ("", 7, 6, 0),
            ("", 7, 8, 0),
            ("", 7, 11, 0),
            ("", 7, 12, 0),
            ("", 7, 13, 0),
            ("", 7, 14, 0),
            ("", 7, 16, 0),
            ("", 7, 21, 0),
            ("", 7, 22, 0),
            ("", 7, 24, 0),
            ("", 7, 27, 0),
            ("", 7, 29, 0),
            ("", 7, 30, 0),
            ("", 7, 31, 1),
            ("", 7, 31, 2),
            ("", 7, 31, 12),
            ("", 7, 31, 13),
            ("", 7, 31, 16),
            ("", 7, 31, 17),
            ("C11", 7, 17, 0),
            ("C11", 7, 22, 0),
            ("C11", 7, 26, 0),
            ("C11", 7, 27, 0),
            ("C11", 7, 28, 0),
            ("C11", 7, 31, 8),
            ("C11", 7, 31, 15),
            ("C23", 7, 6, 0),
            ("C23", 7, 12, 0),
            ("C23", 7, 24, 0),
            ("C23", 7, 26, 0),
            ("C23", 7, 29, 0),
            ("C23", 7, 30, 0),
            ("C23", 7, 33, 1),
            ("C23", 7, 33, 6),
            ("C23", 7, 33, 8),
            ("C23", 7, 33, 12),
            ("C23", 7, 33, 13),
            ("C23", 7, 33, 16),
            ("C99", 7, 19, 0),
        ]
        .into_iter()
        .map(|(version, major, minor, third)| (version.to_string(), major, minor, third))
        .collect();

        assert_eq!(actual, expected);
    }

    #[test]
    fn version_only_names_reach_the_position_their_edition_gives_them() {
        // 版間差分は片方の版にしか無い名前で見る。C11 が削除した `gets` と C23 が足した
        // `INT8_WIDTH` はどちらも 4 版のうち 1 版にしか無く、和集合から落ちても
        // 他の版の行が残るので、名指しで押さえないと欠落が見えない。
        assert!(is_remapped("gets", NamePosition::FileScope));
        assert!(!is_remapped("gets", NamePosition::BlockScope));
        assert!(!is_remapped("gets", NamePosition::Member));
        assert_eq!(classify_rejected("gets", NamePosition::FileScope), None);

        for position in [
            NamePosition::FileScope,
            NamePosition::BlockScope,
            NamePosition::Member,
        ] {
            assert_eq!(
                classify_rejected("INT8_WIDTH", position),
                Some(RejectedKind::HeaderMacro),
                "INT8_WIDTH"
            );
            for name in [
                "INT24_WIDTH",
                "UINT24_WIDTH",
                "SIZE_WIDTH",
                "__STDC_VERSION_STDINT_H__",
                "__STDC_VERSION_STDIO_H__",
                "__STDC_VERSION_STDLIB_H__",
                "_PRINTF_NAN_LEN_MAX",
                "ONCE_FLAG_INIT",
            ] {
                assert_eq!(
                    classify_rejected(name, position),
                    Some(RejectedKind::HeaderMacro),
                    "{name}"
                );
            }
        }
        assert!(!is_remapped("INT8_WIDTH", NamePosition::FileScope));

        // 隣接する非該当例。対応規格が予約しない名前を本仕様だけを理由に拒否しない。
        assert_eq!(
            classify_rejected("INT8_WIDTHx", NamePosition::FileScope),
            None
        );
        assert!(!is_remapped("getsx", NamePosition::FileScope));
    }

    #[test]
    fn annex_k_names_follow_their_kind_and_position() {
        // 関数名・構造体名、ローカル名・仮引数名、フィールド名の 5 位置は、
        // 分類器の FileScope / BlockScope / Member の 3 値へそれぞれ写される。
        for name in [
            "tmpfile_s",
            "printf_s",
            "getenv_s",
            "qsort_s",
            "gmtime_s",
            "fwprintf_s",
            "wmemcpy_s",
            "wcrtomb_s",
            "mbsrtowcs_s",
        ] {
            assert!(is_remapped(name, NamePosition::FileScope), "{name}");
            assert!(!is_remapped(name, NamePosition::BlockScope), "{name}");
            assert!(!is_remapped(name, NamePosition::Member), "{name}");
            assert_eq!(
                classify_rejected(name, NamePosition::FileScope),
                None,
                "{name}"
            );
        }

        for name in ["rsize_t", "errno_t", "constraint_handler_t"] {
            assert!(is_remapped(name, NamePosition::FileScope), "{name}");
            assert!(!is_remapped(name, NamePosition::BlockScope), "{name}");
            assert!(!is_remapped(name, NamePosition::Member), "{name}");
            assert_eq!(
                classify_rejected(name, NamePosition::FileScope),
                None,
                "{name}"
            );
        }

        for name in ["RSIZE_MAX", "L_tmpnam_s", "TMP_MAX_S"] {
            for position in [
                NamePosition::FileScope,
                NamePosition::BlockScope,
                NamePosition::Member,
            ] {
                assert_eq!(
                    classify_rejected(name, position),
                    Some(RejectedKind::HeaderMacro),
                    "{name}"
                );
                assert!(!is_remapped(name, position), "{name}");
            }
        }
    }

    /// Annex K に個別行を置かず、既存の future library directions へ委ねる関数です。
    /// 節番号も残し、個別行と合わせて K.3 を最後まで監査できるようにします。
    const ANNEX_K_PREFIX_HANDLED: &[(&str, &str)] = &[
        ("K.3.6.5.2", "wcstombs_s"),
        ("K.3.7.2.1", "memcpy_s"),
        ("K.3.7.2.2", "memmove_s"),
        ("K.3.7.2.3", "strcpy_s"),
        ("K.3.7.2.4", "strncpy_s"),
        ("K.3.7.3.1", "strcat_s"),
        ("K.3.7.3.2", "strncat_s"),
        ("K.3.7.4.1", "strtok_s"),
        ("K.3.7.5.1", "memset_s"),
        ("K.3.7.5.2", "strerror_s"),
        ("K.3.7.5.3", "strerrorlen_s"),
        ("K.3.7.5.4", "strnlen_s"),
        ("K.3.9.3.1.1", "wcscpy_s"),
        ("K.3.9.3.1.2", "wcsncpy_s"),
        ("K.3.9.3.2.1", "wcscat_s"),
        ("K.3.9.3.2.2", "wcsncat_s"),
        ("K.3.9.3.3.1", "wcstok_s"),
        ("K.3.9.3.4.1", "wcsnlen_s"),
        ("K.3.9.4.2.3", "wcsrtombs_s"),
    ];

    #[test]
    fn annex_k_prefix_handled_names_have_no_duplicate_exact_row() {
        for &(clause, name) in ANNEX_K_PREFIX_HANDLED {
            assert!(
                is_remapped(name, NamePosition::FileScope),
                "{clause} {name}"
            );
            assert!(
                !RULES.iter().any(|rule| {
                    rule.clause.contains("K.3")
                        && matches!(rule.matcher, Matcher::Exact(exact) if exact == name)
                }),
                "duplicate Annex K row: {clause} {name}"
            );
        }
    }

    #[test]
    fn annex_k_named_subclauses_are_audited() {
        let mut actual: Vec<&str> = RULES
            .iter()
            .filter_map(|rule| rule.clause.find("K.3").map(|start| &rule.clause[start..]))
            .chain(ANNEX_K_PREFIX_HANDLED.iter().map(|(clause, _)| *clause))
            .collect();
        actual.sort_unstable();
        actual.dedup();

        let mut expected = vec![
            "K.3.4",
            "K.3.5",
            "K.3.5.1.1",
            "K.3.5.1.2",
            "K.3.5.2.1",
            "K.3.5.2.2",
            "K.3.5.3.2",
            "K.3.5.3.3",
            "K.3.5.3.4",
            "K.3.5.3.5",
            "K.3.5.3.6",
            "K.3.5.3.7",
            "K.3.5.3.8",
            "K.3.5.3.9",
            "K.3.5.3.10",
            "K.3.5.3.11",
            "K.3.5.3.12",
            "K.3.5.3.13",
            "K.3.5.3.14",
            "K.3.5.3.15",
            "K.3.5.4.1",
            "K.3.6",
            "K.3.6.1.1",
            "K.3.6.1.2",
            "K.3.6.1.3",
            "K.3.6.2.1",
            "K.3.6.3.2",
            "K.3.6.3.3",
            "K.3.6.4.1",
            "K.3.6.5.1",
            "K.3.6.5.2",
            "K.3.7.2.1",
            "K.3.7.2.2",
            "K.3.7.2.3",
            "K.3.7.2.4",
            "K.3.7.3.1",
            "K.3.7.3.2",
            "K.3.7.4.1",
            "K.3.7.5.1",
            "K.3.7.5.2",
            "K.3.7.5.3",
            "K.3.7.5.4",
            "K.3.8.3.2",
            "K.3.8.3.3",
            "K.3.8.3.4",
            "K.3.8.3.5",
            "K.3.9.2.1",
            "K.3.9.2.2",
            "K.3.9.2.3",
            "K.3.9.2.4",
            "K.3.9.2.5",
            "K.3.9.2.6",
            "K.3.9.2.7",
            "K.3.9.2.8",
            "K.3.9.2.9",
            "K.3.9.2.10",
            "K.3.9.2.11",
            "K.3.9.2.12",
            "K.3.9.2.13",
            "K.3.9.2.14",
            "K.3.9.3.1.1",
            "K.3.9.3.1.2",
            "K.3.9.3.1.3",
            "K.3.9.3.1.4",
            "K.3.9.3.2.1",
            "K.3.9.3.2.2",
            "K.3.9.3.3.1",
            "K.3.9.3.4.1",
            "K.3.9.4.1.2",
            "K.3.9.4.2.2",
            "K.3.9.4.2.3",
        ];
        expected.sort_unstable();

        assert_eq!(actual, expected);
    }

    #[test]
    fn runtime_dependencies_are_remapped_at_file_scope() {
        for name in RUNTIME_DEPENDENCIES {
            assert!(is_remapped(name, NamePosition::FileScope), "{name}");
        }
        assert!(is_remapped(TRAP_HANDLER, NamePosition::FileScope));
    }

    #[test]
    fn trap_handler_is_not_remapped_below_file_scope() {
        for position in [NamePosition::BlockScope, NamePosition::Member] {
            assert!(!is_remapped(TRAP_HANDLER, position), "{position:?}");
        }
    }

    #[test]
    fn stddef_remapped_matches_scope_rules() {
        for name in STDDEF_TYPE_NAMES {
            assert!(is_stddef_remapped(name, NamePosition::FileScope), "{name}");
            assert!(is_stddef_remapped(name, NamePosition::BlockScope), "{name}");
            assert!(!is_stddef_remapped(name, NamePosition::Member), "{name}");
        }
        for name in ["offsetof", "unreachable"] {
            assert!(is_stddef_remapped(name, NamePosition::FileScope), "{name}");
            assert!(
                !is_stddef_remapped(name, NamePosition::BlockScope),
                "{name}"
            );
            assert!(!is_stddef_remapped(name, NamePosition::Member), "{name}");
        }
        for position in [
            NamePosition::FileScope,
            NamePosition::BlockScope,
            NamePosition::Member,
        ] {
            assert!(!is_stddef_remapped("NULL", position), "{position:?}");
            assert!(!is_stddef_remapped("size_tx", position), "{position:?}");
        }
    }
}
