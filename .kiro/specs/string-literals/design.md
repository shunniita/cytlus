# Design Document

## Overview

不変の文字列型`str`を、`{byte列へのpointer, 長さ}`の値として追加する。値はすべて静的storageの
文字列リテラルを指すため、所有権・allocator・生存期間の追跡は不要。長さ`s.len`、byte読み出し
`s[i]`、等値比較`==`/`!=`を既存のmemberアクセス・添字・比較の構文と評価計画へ載せる。
依存crate、CLI、設定は追加しない。

### Goals / Non-Goals

リテラル、型、受け渡し、長さ、範囲検査付きのbyte読み出し、等値比較、文字列を使わない出力の不変を提供する。
連結・変更・所有する文字列・出力・文字リテラル・順序比較・変換・配列の境界チェックは対象外。

## Boundary Commitments

- 所有する責務: 文字列リテラルの字句と構文、`str`型と予約名、`str`に対する長さ・添字・等値比較の型規則、評価計画の`str`添字、文字列用のC表現・helper・識別子。
- 所有しない責務: 型不一致・可変性・評価順序・名前安全化の規則そのもの、配列の境界チェック、target別のリテラル長上限、stdio。
- 依存方向: token → lexer → parser → semantic（typing・evaluation）→ ValidatedProgram → CNames → CodeGenerator。
- 再検証: `Expression`の追加は全visitor、`ResolvedType`の追加は型を列挙する全match、`str`添字の停止は`intrinsic_sensitive`と`validate_completeness`を要求する。
- 将来の所有する文字列型・slice・境界チェックは、この表現（pointerと`i64`長）と範囲検査helperを再審査する。

## Architecture

### Existing Architecture Analysis

型名`Unit`と同じく、`str`をlexerのキーワードにせず`primitive_type`で解決し、宣言名として予約する。
添字は最大chainとして評価計画に記録され、関数の結果を起点とするchainは名前付きbackingを持つ。
helperとtrap入口は使用計画がある場合だけ出力され、名前は既存の割当ての後にレジストリから確保される。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Lexer --> Parser
    Parser --> AST
    AST --> Typing
    Typing --> StringTable
    Typing --> EvaluationPlan
    StringTable --> ValidatedProgram
    EvaluationPlan --> ValidatedProgram
    ValidatedProgram --> CNames
    ValidatedProgram --> CodeGenerator
    CNames --> CodeGenerator
```

## File Structure Plan

| ファイル | 責務 |
|---|---|
| `src/token.rs` | 文字列リテラルの2種の字句エラー |
| `src/lexer.rs` | リテラルの走査、エスケープの復号、字句エラーの位置 |
| `src/ast.rs`, `src/parser.rs` | `Expression::StringLiteral`と前置解析 |
| `src/types.rs` | `ResolvedType::Str`、`StringIndexPlan` |
| `src/semantic.rs`, `src/semantic/scopes.rs` | `str`の型名解決と宣言名の予約 |
| `src/semantic/typing.rs` | リテラル・等値比較・`len`・添字・代入先の型規則と文字列表の記録 |
| `src/semantic/evaluation.rs` | `str`添字のchain、停止の感受性、全visitor |
| `src/validated.rs` | 文字列表と使用有無の公開 |
| `src/cnames.rs` | 文字列用の型・member・helper・引数名の確保、wrapper名 |
| `src/codegen.rs`, `src/codegen/strings.rs`, `src/codegen/sequencing.rs` | support section、リテラル・比較・`len`・添字の描画 |
| `tests/string_literals.rs` | 受理・診断・位置・生成構造の統合検証 |
| `tests/snapshot/expected/string_*.c`, `tests/e2e/cases/string_*.cyan` | 読める生成Cと実行結果 |
| `tests/evaluation_order/` | 比較・添字・範囲外停止の順序ケース |
| `docs/LANGUAGE_SPEC.md`, `.kiro/steering/{product,roadmap,tech}.md` | 仕様と現在地の同期 |

`Expression`・`ResolvedType`を網羅的にmatchする箇所は、ast.rs、typing.rs、evaluation.rs、
cnames.rs（`array_type_candidate`を含む）、codegen.rs（描画・`expression_at`・`c_base_type`）にある。
parser.rsとsemantic.rsの変更は前置解析・型名・予約・表の配線で、網羅的なmatchではない。
returns.rsは式を網羅的にmatchしないので変更しない。

## Components & Interfaces

### Lexer / Parser

`"`で始まる字句を閉じの`"`まで読み、復号した値を`TokenType::String(String)`に持たせる。
`Token.literal`は引用符を含む元の綴り。エスケープは`\n` `\r` `\t` `\\` `\"` `\0`の6種。
未知のエスケープは`LexErrorKind::UnknownStringEscape(char)`とし、Invalidトークンの位置を
そのエスケープ（逆斜線と次の1文字）にする。lexerはリテラルの終端まで読み進め、後続を
字句として誤読しない。改行（LF・CR）または入力の終端に達した場合は
`LexErrorKind::UnterminatedStringLiteral`とし、位置を開始の`"`から終端直前までにする。
復号値は入力（UTF-8の`String`）とASCIIのエスケープだけから作られるため常にUTF-8である。

parserは前置位置の`TokenType::String`から`Expression::StringLiteral { token, value }`を作る。
spanはトークンのspan。既存の`TokenType::Char`は使わない。

### Semantic

- `primitive_type("str")`が`ResolvedType::Str`を返す。`validate_declaration_name`と局所束縛の
  予約判定は`Unit`と同じ文言で`str`を拒否する。表示名は`str`。
- `StringLiteral`は`Str`。`BinaryKind::Equality`は`Str`を受理し、左右が`Str`の比較を
  `StringTable`の比較siteとして記録する。順序比較・算術・論理・bit・単項は既存の判定で拒否される。
- memberアクセスの基底が`Str`なら、`len`は`i64`として長さsiteを記録し、ほかの名前は
  「`str` has no member `x`」とする。
- 添字の基底が`Str`なら結果は`u8`。添字の型から`StringIndexPlan { signed: bool }`を記録し、
  `AccessCandidate`は基底型`Str`・結果`u8`で記録する。
- 代入先のchainが`str`の添字または`len`で終わる場合は、可変性の判定より先に
  「the bytes and length of a `str` cannot be assigned」を代入先へ出す。
- `CallResultTable::record_access`の型ガードと`debug_assert`は`Str`も受理する。添字と`len`の
  どちらでも最大chainへbackingを昇格させ、`get()[k()]`・`make().name[k()]`・`get().len`の
  rootを添字より先に評価する。昇格しないと、helperの実引数どうしの評価順序が規定されない。
- `str`を含む型の宣言（structのfieldを含む）か文字列リテラルがあれば`uses_strings`をtrueとする。
  比較・添字・長さの対象は必ずどちらかに由来する。

### EvaluationPlan

`access`の配列専用の分岐は、基底`Str`の添字をchainの末尾として受理し、結果が整数型であることを
検査する（型付けが`u8`を与える）。
`StringIndexPlan`を持つ`IndexAccess`は`intrinsic_sensitive`でtrueとし、その停止は`access`の
戻り値（chain全体の感受性）にだけ含める。添字ごとのflagと`index_count`には含めない。
`validate_completeness`は添字式とrootの包含からintrinsicを探すため、flag側へ含めると
`arr[f()][i]`で計画と再検査が食い違う。等値比較は既存の比較groupのまま。
新しい式は全visitorで子を持たない葉として扱う。

### CNames / CodeGenerator

`uses_strings`のときだけ、既存の全割当ての後に次の名前を確保する。順序はhelper（使う演算の分だけ）、
型、member、引数で、衝突時の接尾辞もこの順で決まる。

| 用途 | 既定の名前 | 位置 |
|---|---|---|
| 型 | `cyan_str` | FileScope |
| member | `cyan_bytes`, `cyan_len` | Member |
| 比較helper | `cyan_str_eq` | FileScope（比較siteがある場合） |
| 添字helper | `cyan_str_at_i64`, `cyan_str_at_u64` | FileScope（該当符号のsiteがある場合） |
| helper引数 | `cyan_str_left`, `cyan_str_right`, `cyan_str_value`, `cyan_str_index` | BlockScope |

配列wrapperの要素名は`str`とする（例: `cyan_array_str_2`）。
support sectionはWrapping Helpersの後、struct定義の前に出す。添字helperはtrap入口を要求する。

```c
// String Support
typedef struct cyan_str { const unsigned char *cyan_bytes; i64 cyan_len; } cyan_str;
static bool cyan_str_eq(cyan_str cyan_str_left, cyan_str cyan_str_right) {
    if (cyan_str_left.cyan_len != cyan_str_right.cyan_len) { return false; }
    for (i64 cyan_str_index = 0; cyan_str_index < cyan_str_left.cyan_len; cyan_str_index = cyan_str_index + 1) {
        if (cyan_str_left.cyan_bytes[cyan_str_index] != cyan_str_right.cyan_bytes[cyan_str_index]) { return false; }
    }
    return true;
}
static u8 cyan_str_at_i64(cyan_str cyan_str_value, i64 cyan_str_index) {
    if (cyan_str_index < 0 || cyan_str_index >= cyan_str_value.cyan_len) { cyan_trap(); }
    return cyan_str_value.cyan_bytes[cyan_str_index];
}
```

符号なし版は`u64`の添字と`(u64)cyan_len`を比較する。各整数型は値を変えずに`i64`・`u64`へ変換される。
描画は次のとおり。

| Cyan | C |
|---|---|
| `"a?\n"` | `(cyan_str){ (const unsigned char *)"a\?\n", 3 }` |
| `a == b` / `a != b` | `cyan_str_eq(a, b)` / `!cyan_str_eq(a, b)` |
| `s.len` | `s.cyan_len` |
| `s[i]` | `cyan_str_at_i64(s, i)`（符号なしは`_u64`） |

Cリテラルには空白から`~`までの印字可能ASCIIをそのまま出し、`"` `\` `?`は`\"` `\\` `\?`、
LF・CR・TABは`\n` `\r` `\t`とする。C17までの基本ソース文字集合に無い`$` `@` `` ` ``と、
ほかのbyteは固定3桁の8進とする。長さは10進のbyte数。そのまま出す文字のbyte値は実行文字集合で
決まるため、ASCII互換の実行文字集合をtargetの前提とする（浮動小数形式の契約と同じ扱い）。
順序計画は既存の`OrderedValues`・`ReadAccess`・call-result backingが比較と添字の左右を固定する。
通常の描画と`render_rooted_projection`の両経路で文字列表を引き、`StringIndexPlan`を持つ添字を
helper呼び出しに、長さsiteの`len`を`cyan_len`にする。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1–1.6 | リテラルと字句エラー | Lexer, Parser, CodeGenerator | `TokenType::String`, `StringLiteral` | 字句→式→Cリテラル |
| 2.1–2.6 | 型と受け渡し・予約・不一致 | Semantic, CNames, CodeGenerator | `ResolvedType::Str`, `cyan_str` | 型解決→宣言→コピー |
| 3.1–3.6 | 長さ・添字・範囲・代入拒否 | Typing, EvaluationPlan, CodeGenerator | `StringIndexPlan`, `cyan_str_at_*` | root→添字→検査→読み出し |
| 4.1–4.4 | 等値比較 | Typing, EvaluationPlan, CodeGenerator | `cyan_str_eq` | 左→右→比較 |
| 5.1–5.4 | 移植性・不変・名前・検証 | CNames, CodeGenerator, harness | NameRegistry, snapshot, E2E, 評価順序 | 全pipeline |

## Error Handling

字句エラーは既存の`TokenType::Invalid`と診断チャネルで1件ずつ報告し、構文解析は既存の回復を使う。
意味解析の診断は既存の`Diagnostic`とSpanを用い、診断があればCを出力しない。実行時の範囲外は
既存の`cyan_trap`（`abort()`）で停止する。

## Testing Strategy

- 1.x: 6種のエスケープと復号値、空・値0・多byte文字の長さ、未知エスケープと未閉鎖（改行・EOF）の位置と件数、後続宣言の回復。
- 2.x: 4注釈位置と配列要素、推論、引数・戻り値・field・配列・代入のコピー、`let`への代入拒否、4宣言位置の予約とfield名`str`の受理、型不一致と`as`拒否。
- 3.x: 長さ、符号付き・符号なし添字、負・長さ・最大値の範囲外停止、`len`以外のmember、非整数添字、byte・長さへの代入拒否、chain末尾の添字、`get()[k()]`・`make().name[k()]`・`get().len`のbacking。
- 4.x: 一致・長さ違い・内容違い・値0を含む比較、`f() == g()`の左capture、順序比較と算術の拒否。
- 5.x: helperとsectionが使用時だけ出ること、既存snapshot 100件の不変、衝突するユーザー名、`?`・`$@`` ` ``・8進の出力、gcc/clang × C99/C11/C17/C23 × O0/O2のE2Eと評価順序16構成、標準14段、fmt、clippy、cccc。

## Risks

`str`は従来は宣言名に使えた。tracked `.cyan`の全件を変更前後の`cyanc`で走査し、`str`を使う入力以外で
出力と終了コードが変わらないことを確かめる（task 1.2の完了条件）。
`cyan_str`型を含む構造体・配列は、support sectionがstruct定義より前に出ることで完全型になる。
