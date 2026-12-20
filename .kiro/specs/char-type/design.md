# 文字型の設計

## 概要

[要件](requirements.md)に従い、Unicode スカラー値を表す `char` 型を加える。値は生成 C で既存の `u32` として表し、比較・pattern の照合・引数の退避は整数と同じ生成経路を使う。`char` に固有の処理は、字句解析（文字リテラルと `\u{...}`）、型検査（演算と変換の許可）、値域に穴のある網羅性検査、`u32` からの変換の検査、UTF-8 での出力に限る。調査の詳細は[調査記録](research.md)に示す。

### Goals

- `char` を、整数と同じくコピーでき、比較でき、pattern で分岐できる値型にする。
- 文字リテラルと `\u{...}` の規則と診断を、文字列リテラルと共通の1か所で決める。
- `char` を使わないプログラムの生成 C を変えない。

### Non-Goals

- `str` の文字単位の操作（`str-operations`）、C との受け渡し、定数評価での `char`、`char` の算術。

## Boundary Commitments

### This Spec Owns

- 型名 `char` の解決と予約、`ResolvedType::Char` とその述語・表示名・C 型名。
- 文字リテラルの字句・構文・型付け・生成、文字列リテラルと文字リテラルに共通の `\u{...}` の解読と診断。
- `char` の比較演算の許可、組み込み境界 `Copy`・`Eq`・`Ord` の判定、汎用型引数・`impl` の対象・`match` の対象への追加。
- 文字の pattern とその範囲、`char` の値域（2区間）に基づく網羅性検査と反例の表示。
- `c as u32`・`b as char`・`n as char` の型検査と生成、`std.char_from_u32`。
- 参照されない std の関数を意味解析の前に関数単位で省くこと（`std.char_from_u32` を足しても、それを参照しないプログラムの生成 C を変えないため）。
- `io.Print for char`、`%c` の書式検査と生成、両者が共有する UTF-8 符号化の実行時コード。
- 書式文字列の診断位置の計算を `\u{...}` に対応させること。

### Out of Boundary

- `str` の走査・部分文字列・UTF-8 検査付きの変換、所有する文字列。
- 外部 C 関数・`#[export]`・`#[repr(C)]` で `char` を受け渡すこと。既存の拒否をそのまま使い、専用の検査は加えない。
- 定数評価（トップレベルの `const`・`const fn`）での `char`。拒否の診断文だけを担う。
- バイトリテラルの規則、既存の整数変換・出力の書式。

### Allowed Dependencies

- 既存の整数の生成経路（比較演算子、pattern の照合、退避、`u32` の typedef、整数リテラルの出力）。
- 既存の停止の入口（hosted は `abort()`、freestanding は `cytlus_trap_handler`）。
- 同梱 `std` の暗黙の読み込みと到達性、同梱 `io` の `leaf_*` 置換と実行時コードのセクション選択。
- 新しい外部ライブラリ、ヘッダー、ヒープは使わない。

### Revalidation Triggers

- `char` の C での表現を `u32` 以外に変えた場合は、生成 C、配列・タプルの C 型名、`std.min::<char>` などの具体化名を再検証する。
- 値域の関数を変えた場合は、整数の網羅性と範囲 pattern の既存試験を再実行する。
- 字句解析の共通エスケープを変えた場合は、文字列リテラル・書式文字列の診断位置・バイトリテラルの診断を再検証する。
- std の関数を省く規則（起点の検出と閉包のたどり方）を変えた場合は、std を使う全事例の生成 C と、std の全関数の意味解析の試験を再検証する。std の関数の中から別の std の関数を修飾付きやメソッド形式で呼ぶ形、std への `impl` のメソッド、合成する補助関数からの std の関数の呼び出しを導入する場合は、閉包のたどり方を見直す（いまの閉包は関数の所有者を見ず、修飾なしの呼び出しだけをたどる）。std の関数の中で、std の関数と同じ名前の局所変数や無名関数の仮引数を呼ぶ形を書く場合も、閉包の束縛の扱いを局所変数まで広げる。
- 同梱 `io` に関数・`impl` を足す場合は `io.cyt` の末尾に置く（2026-12-20 に 6.2 の作業で判明）。`impl` のメソッドの C 名（`cytlus_impl_fn_N`）は、未使用のものも含む全 `impl` のメソッドの宣言順の番号で、文書の診断例（`docs/TRAITS.md`）は `io.cyt` の行番号を引用するため、途中への追加や並べ替えは既存のプログラムの生成 C と文書を変える。行う場合はタスク1の比較と `tests/run_docs.py` を再実行する。std は参照されない関数を省くため関数の位置に依存しないが、std に `impl` を足す場合は同じ規則に従う。
- 後続の `str-operations` は、本仕様の `char` の値域・UTF-8 符号化・`\u{...}` の規則に依存する。これらを変えた場合は再検証が要る。

## Architecture

### 既存の構造との関係

コンパイラは字句解析 → 構文解析 → 意味解析（型付け・pattern・定数評価）→ 到達性 → C 生成の順に進む。`char` はこの各段に、`bool` や `str` と同じ位置で加わる。新しい段やモジュールは作らない。

```mermaid
flowchart LR
  Lexer[字句解析 文字リテラルと共通エスケープ] --> Parser[構文解析 式と pattern]
  Parser --> Typing[型付け 比較 変換 境界]
  Parser --> Patterns[pattern 解決と網羅性]
  Domain[値域 区間の列] --> Patterns
  Domain --> PatternCodegen[pattern の照合の生成]
  Typing --> Codegen[C 生成 u32 として出力]
  Typing --> Casts[変換の検査付き補助関数]
  Std[std char_from_u32] --> Typing
  IoStub[io Print for char と leaf_char] --> IoRuntime[io 実行時 UTF-8 符号化]
  Format[printf 書式 %c] --> IoRuntime
```

依存の向きは既存どおり、字句解析 → 構文解析 → 意味解析 → 到達性 → C 生成。値域の関数は型の定義側（`src/types.rs`）に置き、意味解析と C 生成の両方から参照する。

### 技術スタック

既存の Rust 製コンパイラと、生成 C に埋め込む `src/codegen/io_runtime.c` だけを変更する。新しい依存はない。

## File Structure Plan

パスはリポジトリのルートから示す。新規と記したもの以外は既存ファイルの変更。

### 字句解析と構文

| ファイル | 担当 |
|---|---|
| `src/token.rs` | `TokenType::Char(char)`、`LexErrorKind` に `InvalidCharLiteral(CharLiteralProblem)`・`UnterminatedCharLiteral`・`InvalidUnicodeEscape(UnicodeEscapeProblem)` を加え、診断文を定める |
| `src/lexer.rs` | `'` から始まる `read_char_literal`、文字列と文字に共通のエスケープ解読（純粋関数 `decode_escape(rest, quote)` と、それを呼ぶ字句解析器のメソッド `read_escape(quote)`）。`read_string` を共通解読に切り替える |
| `src/ast.rs` | `Expression::CharLiteral { token, value: char }`、`Pattern::Char`・`Pattern::CharRange` |
| `src/parser.rs` | 式の文字リテラル。値・pattern の開始トークンの2つの一覧（`matches!` の列挙）に `TokenType::Char` を加える |
| `src/parser/patterns.rs` | 文字の pattern と範囲 pattern の構文 |

### 型と意味解析

| ファイル | 担当 |
|---|---|
| `src/types.rs` | `ResolvedType::Char`、値域の関数 `ResolvedType::scalar_domain`、`CastPlan` の文字の形 |
| `src/semantic.rs` | `primitive_type` の `"char"`、`is_reserved_type_name` の `"char"`、`object_size_lower_bound` の4バイト |
| `src/semantic/typing.rs` | 文字リテラルの型、`display_type`、比較の許可、`type_cast` の文字の変換、`%c` の値の型（`type_format_value`） |
| `src/semantic/generic_types.rs` | 型引数として `Char` を許す |
| `src/semantic/traits.rs` | `impl` の対象型として `Char` を許す |
| `src/semantic/tagged_unions.rs` | `match` の対象として `Char` を許し、診断文の型の一覧に加える |
| `src/semantic/moves.rs` | `Char` をコピーできる型に分類する |
| `src/semantic/patterns.rs` | 文字の pattern と範囲の解決、型の不一致の診断 |
| `src/semantic/patterns/coverage.rs` | 値域の関数による網羅性検査と反例探索 |
| `src/semantic/patterns/coverage/diagnostics.rs` | 表示専用の `Constructor::Char` を文字リテラルで表示する |
| `src/semantic/const_eval.rs` ほか定数評価の入口 | `char` の型と文字リテラルを、未対応の診断で拒否する |

### C 生成と実行時

| ファイル | 担当 |
|---|---|
| `src/codegen.rs` | 文字リテラルの出力（同じ値の `u32` の整数リテラルと同じく `emit_integer` で出し、`'A'` と `65u32` の生成 C を一致させる）、`c_base_type` の `Char`、呼び出し引数の退避（`call_stage`）の `Char`（定数評価用の `TypedScalar` には加えない）、変換の生成 |
| `src/codegen/casts.rs` | `u32 → char` の検査付き補助関数 |
| `src/codegen/tagged_unions.rs` | pattern の照合で値域の関数を使う |
| `src/cnames.rs` | 配列などの C 型名の候補 `char`、変換の補助関数名 |
| `src/stdlib/std.cyt` | `pub fn char_from_u32(value: u32) -> Option<char>` |
| `src/modules.rs` | 参照されない std の関数を関数単位で省く `BundledStd::omit_unused_functions` |
| `src/validated.rs` | std の全関数を意味解析にかける単体試験 |
| 意味解析の単体試験の読み込み（6ファイルの7か所と `worklist/tests.rs`） | 本番と同じく省く処理を通す読み込み経路に揃える |
| `src/stdlib/io.cyt` | `leaf_char` の雛形と `impl Print for char` |
| `src/semantic/io.rs` | `IoLeaf::Char` と署名 |
| `src/reachability.rs` | `IoRuntimeNeeds` に文字の出力と `%c` の需要を加える |
| `src/cnames/io.rs` | 追加する実行時関数の C 名 |
| `src/codegen/io.rs` | `leaf_char` の本体と `%c` の部品の生成 |
| `src/codegen/io_runtime.c` | `encode_utf8`、`write_char`、`format_char`（関数 `cytlus_io_fmt_char`）の各セクション |
| `src/io_format/spec.rs` | `Conversion::Char`、フラグと精度の検査、`%c` の拒否の削除、診断位置の計算 |
| `src/io_format.rs` | `%c` の値の型 `char` |

### 試験と文書

| ファイル | 担当 |
|---|---|
| `tests/char_type.rs`（新規） | 受理・拒否・診断文と位置・生成 C の統合試験 |
| `tests/char_type/compat.py`（新規） | 開始版との生成 C の比較 |
| `tests/e2e/cases/NN_char_*.cyt`（新規）と `tests/snapshot/expected/` | 実行と生成 C の固定 |
| `tests/io_printf.rs`・`tests/io_print/` | `%c` と `io.print(char)` の試験 |
| `tests/io_print/docs.py` | 文書の例の件数を更新する |
| `docs/LANGUAGE_SPEC.md`、`docs/STD.md`、`docs/TRAITS.md`、`README.md`、`README.ja.md` | 規則と実行できる例 |

## Components and Interfaces

### 1. 字句解析: 文字リテラルと共通エスケープ（2.1〜2.4、3.1〜3.5）

- `'` は、直前の `b` で始まるバイトリテラルの判定の後に、`read_char_literal` へ進む。閉じる `'` か行末まで読み進め、誤りがあっても字句全体を1つの `Invalid` にして次の字句を正しく始める（既存の `read_byte_literal` と同じ回復）。
- `read_escape(context)` は、`\` の後を解読して1つの `char` を返す。文字列と文字で共通に、`\n` `\r` `\t` `\\` `\"` `\0` と `\u{...}` を受け付ける。文字リテラルでだけ `\'` も受け付ける。バイトリテラルはこの関数を使わない（3.5）。
- `\u{...}` は1〜6桁の16進数字を読み、`char::from_u32` で検査する。誤りの種類と診断の範囲:

| `UnicodeEscapeProblem` | 例 | 診断の範囲 |
|---|---|---|
| `MissingOpenBrace` | `\u41` | `\u` |
| `Empty` | `\u{}` | エスケープ全体 |
| `TooManyDigits` | `\u{1234567}` | エスケープ全体 |
| `NotHex` | `\u{12G}` | エスケープ全体 |
| `MissingCloseBrace` | `\u{41` | `\u{` から読んだ所まで |
| `Surrogate` | `\u{D800}` | エスケープ全体 |
| `TooLarge` | `\u{110000}` | エスケープ全体 |

- `CharLiteralProblem` は `Empty`、`TooLong`（2つ以上のスカラー値）、`Control`（U+0000〜U+001F・U+007F をそのまま書いた）、`UnescapedQuote`、`UnknownEscape(char)`。改行に達したら `UnterminatedCharLiteral`。
- 診断文は既存のバイトリテラルと同じ英文の形式とする。例: ``invalid character literal: more than one character``、``invalid unicode escape `\u{D800}`: surrogate code points are not characters``。

### 2. 型 `char`（1.1〜1.8、4.1〜4.3）

- `primitive_type("char")` が `ResolvedType::Char` を返す。型名の解決は型の位置すべて（変数、仮引数、戻り値、field、配列・タプルの要素、型引数、参照、スライスの要素、`as` の変換先）でこの関数を通る。
- `is_reserved_type_name` に `"char"` を加える。呼び出し元は `str` と同じ（1.5）。fieldの名前は検査しない（field の名前の `char` は、既存の C のキーワードの規則で拒否される）。
- `is_numeric` には含めない。`BinaryKind::accepts` の Equality と Ordering にだけ加える。これで算術・ビット・シフト・論理・複合代入が既存の判定で拒否され（4.3）、組み込み境界 `Eq`・`Ord` が満たされる（1.4）。単項 `-` `!` `~` が `char` を拒否することは試験で固定する。
- 両辺が同じ型であることの検査は既存のまま。`char` と整数の比較は型の不一致で拒否される（4.2）。
- 次のワイルドカードの `match` に `Char` を加える: 汎用型引数の妥当性、`impl` の対象型、`match` の対象の型、`moves` のコピー判定（1.2〜1.4、5.1）。
- C との境界（1.6）は既存の `validate_abi_type`・`validate_repr_c_field` の既定の腕が拒否する。`export_header.rs` の `unreachable!` に達しないことを試験で確かめる。
- 定数評価（1.7）: `const_eval::scalar_type` が `char` に対し ``constant evaluation does not support `char` `` と診断する。`const fn` の本体の文字リテラルも同じ診断にし、定数 IR（`ConstType::checked`）へ `char` が入らないようにする。
- freestanding（1.8）: 型・リテラル・比較・pattern・変換は出力の種類によらない。`u32 → char` の停止は既存の停止の入口を使う。

### 3. 値域（5.3〜5.5）

```rust
impl ResolvedType {
    /// 整数は1区間、char は [0, 0xD800) と [0xE000, 0x110000) の2区間。その他は None。
    pub(crate) fn scalar_domain(&self) -> Option<Vec<IntegerInterval>>;
}
```

- 整数型の区間は既存の `IntegerInterval::domain(width, signed)` と同じ値を返す。既存の3か所（網羅性の `Wild` の場合、`constructor_count`、`missing_integer`）と pattern の照合の生成は、この関数を使うように置き換える。整数の振る舞いは変えない。
- `constructor_count` は区間の長さの和（`char` は 1,112,064）。

### 4. pattern（5.1〜5.6）

- 構文: 文字リテラル、`'a'..'z'`、`'a'..='z'`。範囲の端点はどちらも文字リテラル。
- 解決: 照合の位置の型が `Char` のときだけ受け付け、`ResolvedPattern::Integer { value, ty: Char }` と、型を持つ範囲 `ResolvedPattern::IntegerRange { interval, ty }` にする。整数の範囲 pattern は `width`・`signed` を `ty` から求めるように変える。`|`、入れ子、`let`・`let else`、ガードは既存の構造がそのまま扱う（5.2）。
- 型の不一致（5.6）: 文字の pattern を `Char` 以外に、整数・バイトリテラル・文字列の pattern を `Char` に照合した場合は、既存の ``{shape} cannot match `{ty}` `` で拒否する。
- 空の範囲（5.5）: 既存と同じく、始点が半開区間の終点以上なら ``empty character range pattern`` で拒否する。逆順の `'z'..='a'` と、始点と終点が同じ半開区間 `'a'..'a'` がこれに当たる。サロゲートは文字リテラルで書けないため、始点が終点より前にあれば、範囲は必ず有効なスカラー値を1つ以上含む。
- 網羅性（5.3、5.4）: `useful_integer_interval` に渡す区間は、`Wild` の腕でも範囲 pattern（`IntegerRange`）の腕でも、値域の各区間との共通部分に分けてから渡す。代表値と反例は値域の区間からだけ選ぶため、サロゲートを要求せず、サロゲートを代表値に選んで到達不能な腕を見逃すこともない。`'\u{0}'..='\u{10FFFF}'` は全区間を覆う。`'\u{0}'..='\u{D7FF}'` と `'\u{E000}'..='\u{10FFFF}'` の後に置いた `'\u{D7FF}'..='\u{E000}'` は到達不能と判定する。
- 反例の区別: 照合と特殊化では文字も `Constructor::Integer` を使う。反例を組み立てる箇所（`missing_integer` と、列の整数の値から反例を作る箇所）は列の型を受け取り、`Char` の列では表示専用の `Constructor::Char(u32)` を作る。これにより `(char, i32)` や `Option<char>` の中でも文字と整数を区別して表示する。
- 反例の表示: `char` の値は、`'` と `\` を除く印字可能な ASCII なら `'a'`、`'` は `'\''`、`\` は `'\\'`、それ以外は `'\u{80}'` の形（大文字16進、先頭のゼロを付けない最小の桁数）とする。診断文の形式は整数と同じ（``non-exhaustive `match`: `'\u{80}'` is not covered``）。
- 照合の生成: 既存の整数の照合（`==`、`>=`・`<`）をそのまま使う。区間の端が値域の端と同じなら比較を省く既存の規則は、`char` では `u32` の値域を基準にする。

### 5. 整数との変換（6.1〜6.7）

| 変換 | 型検査 | 生成 C |
|---|---|---|
| `c as u32` | 常に受理 | 変換元をそのまま出す |
| `b as char`（`u8`） | 常に受理 | `(u32)` を付けて出す |
| `n as char`（`u32`） | 定数で範囲外ならエラー | 検査付き補助関数を呼ぶ |
| 上記以外の `char` との `as`、`c as u8` | ``a conversion from `{from}` to `{to}` is unsupported`` | なし |

- `type_cast` は、変換先が `char` で、変換元が接尾辞のない整数リテラル（単項 `-` 付きを含む）のときだけ、変換元を `u32` の期待で型付けする（6.3）。負のリテラルは `u32` に収まらないという既存の診断になる。
- 定数の範囲検査（6.4）は既存の `eval_integer_const` を使い、範囲外なら `` `{value}` is not a valid `char` `` と診断する。
- `CastPlan` に文字の形を加える。補助関数を出すのは `u32 → char` だけで、本体は `if (v > (u32)0x10FFFF || (v >= (u32)0xD800 && v <= (u32)0xDFFF)) { trap(); } return v;`。比較の定数には、既存の `range_checks` と同じく変換元の型の明示キャストを付け、符号の混在の警告を出さない。補助関数を使うときは停止の入口を必要として記録する（6.5）。
- `std.char_from_u32`（6.6）は std に Cytlus で書く。範囲を確かめてから `as char` を呼ぶため停止しない。

```cytlus
pub fn char_from_u32(value: u32) -> Option<char> {
    if value <= 0x10FFFF && (value < 0xD800 || value > 0xDFFF) {
        return Option::<char>::Some(value as char);
    }
    return Option::<char>::None();
}
```

- 参照されない std の関数を、意味解析の前に関数単位で省く（2026-12-20 に設計を変更。利用者が確認）。
  - 背景: 既存の std の関数はすべて汎用関数で、使われるまで具体化と名前の割り当てに加わらない（宣言の本体の型検査は受ける）。初めての非汎用関数 `char_from_u32` を足すと、`char` を使わないプログラムでも、その仮引数名が root の同名の関数を `cytlus_` 付きに改名させ、戻り値の `Option<char>` の具体化が汎用 enum の C 名の番号をずらした（8.1 に反する）。以前の `omit_unused_functions` は「std の関数が1つも参照されなければ全部を省く」だけだった。
  - 変更: `src/modules.rs` の `BundledStd::omit_unused_functions` は、std 以外の関数本体から `std.f` の形で参照される std の関数を起点に、残した std の関数の本体が修飾なしで呼ぶ std の関数をたどって閉包を作り、それ以外の std の関数を省く。閉包でたどるのは呼び出しの位置にある修飾なしの名前（`f(..)`・`f::<T>(..)`）だけで、その関数の仮引数と同じ名前はたどらない（仮引数名に反応して別の関数を残すと、その関数の名前が利用者の C 名を変えるため）。局所変数や無名関数の仮引数に std の関数と同じ名前を付けて呼ぶ std の関数は、その名前の関数も残してしまう。いまの std にその形はなく、std にその形を書かないことを規則とする（再検証の条件に挙げる）。型（`Option`・`Result`）は省かない。後から合成する補助関数と宣言（`io_input` の入力宣言、`checked_operations`、`io_format`）は std の型だけを使い、std の関数を呼ばない。
  - 効果: 参照されない std の関数は、解析・具体化・C 名の割り当て・出力のどこにも現れない。以後 std に関数を足しても、それを参照しないプログラムの生成 C は変わらない。
  - 試験の読み込み経路: 補助関数の合成（`synthesize_helpers`）を直接呼んで省く処理を通らなかった試験の読み込み（6ファイルの7か所）を、本番の `attach_helpers`（省いてから合成する）に揃える。`worklist/tests.rs` は合成を伴わない読み込みなので、省く処理だけを加える。`load_program` を使う既存の試験は、従来どおり std 全体を読み込む。
  - std 全体の検証: 参照されない関数は解析されなくなるため、省く前の std の全関数を意味解析へかける単体試験を `src/validated.rs` に置く。汎用関数は具体化されなくても宣言の本体が型検査されるので、この試験で全関数を確かめられる。
  - 仮引数名は、既存の std の汎用関数と揃えて `value` とする（省く処理が入る前の対策として決めた名前で、省く処理の後は必須ではない）。

### 6. 出力（7.1〜7.6）

- `io.cyt` に `fn leaf_char(value: char, dest: Stream) -> std.Result<Unit, Error>` の雛形と `impl Print for char` を加える。`IoLeaf::Char` は既存の `leaf_bool` と同じく実行時関数の呼び出しに置き換える（7.1、7.2）。
- 実行時コードに次の3セクションを加える。`write_char` と `format_char` は `encode_utf8` に依存する。

| セクション | 契約 |
|---|---|
| `encode_utf8` | `size_t cytlus_io_encode_utf8(u32 value, unsigned char out[4])`。有効なスカラー値を1〜4バイトに符号化し、バイト数を返す |
| `write_char` | 符号化したバイト列を既存の `write_bytes` で書く。戻り値の意味は `write_bytes` と同じ。UTF-8 検査は行わない |
| `format_char` | 符号化したバイト列を既存の `fmt_text` に精度なし（`-1`）で渡す。幅はバイト数で、長い文字は切り詰めない（7.3、7.4） |

- 到達性: `IoRuntimeNeeds` に文字の出力と `%c` の需要を加え、使ったときだけ各セクションを出す。
- 書式（7.3〜7.5）: `Conversion::Char`（`c`）を加え、`accepts` は `-` だけを許す。`%c` に精度があれば、精度の位置を示して ``precision is not allowed with `%c` `` と診断する。`invalid_conversion` から `c` を除く。値の型は `char` で、`char` 以外を対応させた場合と、`%s` などに `char` を対応させた場合は既存の型の診断になる。
- 書式文字列の診断位置: `source_error` を、元の字句を先頭から解読して「解読後のバイト位置 → 元の位置」を求める形に変える。`\u{...}` は元の位置ではエスケープ全体、解読後では UTF-8 のバイト数として数える。解読後の位置がエスケープの途中を指す場合は、エスケープの先頭に対応させる。
- freestanding（7.6）: `io` は提供しない既存の規則のまま。

## Requirements Traceability

| 要件 | 構成要素 | 検証 |
|---|---|---|
| 1.1 | 型（`primitive_type`、`Char`） | `char` の変数・関数の実行 |
| 1.2 | 型、汎用型引数の妥当性、退避 | 各位置での受け渡し、`std.min::<char>`、汎用 struct |
| 1.3 | 型、既存の参照とスライス | `std.swap::<char>`、`&[char]` を読む関数、`&mut [char]` を書く関数 |
| 1.4 | 比較の許可、`moves` | `Copy`・`Eq`・`Ord` の境界を持つ汎用関数 |
| 1.5 | `is_reserved_type_name` | `str` が拒否される全ての位置と、fieldの名前の既存の拒否 |
| 1.6 | 既存の境界検査 | 外部 C 関数・`#[export]`・`#[repr(C)]`・`&[char]` の外部引数の拒否 |
| 1.7 | 定数評価の入口 | `const C: char`、`const fn` の仮引数・戻り値・本体の文字リテラル |
| 1.8 | 停止の入口 | freestanding での比較・pattern・変換と、`u32 → char` の停止 |
| 2.1 | `read_char_literal` | ASCII・ひらがな・絵文字の値 |
| 2.2 | `read_escape` | 8種のエスケープの値 |
| 2.3 | `CharLiteralProblem`、`UnterminatedCharLiteral` | 各誤りの診断文と範囲、後続の字句 |
| 2.4 | 字句の振り分け | `b'b'` と `'b'` の型、`ab'` を含む隣接 |
| 3.1 | `read_escape` | 1〜6桁、大文字・小文字、文字列中の UTF-8 バイト列 |
| 3.2、3.3 | `UnicodeEscapeProblem` | 表の各例の診断と範囲 |
| 3.4 | 既存の文字列の生成 | `"\u{0}"` の長さと生成 C |
| 3.5 | `read_byte_literal`（変更なし） | `b'\u{41}'` の既存の診断 |
| 4.1 | 比較の許可、整数の比較の生成 | 6演算子の境界値 |
| 4.2 | 既存の型の一致検査 | `char` と `u32`・`str` の比較の拒否 |
| 4.3 | `is_numeric` から除外 | 各演算子・複合代入の拒否 |
| 5.1、5.2 | pattern の構文と解決 | 範囲、`|`、タプル・enum の中、`let else`、ガード |
| 5.3 | 値域、範囲との共通部分 | サロゲートをまたぐ範囲、全範囲の網羅、2区間で覆った後のまたぐ範囲の到達不能 |
| 5.4 | 値域、反例の表示 | 欠けた値ごとの反例の文、`'\''`・`'\\'`・`'\u{80}'`、`(char, i32)`・`Option<char>` の中の反例 |
| 5.5 | 範囲の解決 | 逆順の範囲、`'a'..'a'` |
| 5.6 | 型の不一致の診断 | 双方向の取り違え |
| 6.1〜6.3 | `type_cast`、`CastPlan` | 往復、`65 as char`、`0x3042 as char`、`b'A' as char` |
| 6.4 | `eval_integer_const` | `0xD800 as char`、`0x110000 as char` |
| 6.5 | 検査付き補助関数 | 実行時の範囲外で停止（hosted と freestanding） |
| 6.6 | `std.char_from_u32` | 境界値（0、0xD7FF、0xD800、0xDFFF、0xE000、0x10FFFF、0x110000）、停止しないこと |
| 6.7 | 既存の変換の拒否 | `c as u8`、`c as i64`、`5i64 as char`、`c as bool` |
| 7.1、7.2 | `leaf_char`、`write_char` | 1〜4バイトの文字、汎用関数経由、各出力関数 |
| 7.3、7.4 | `format_char`、`Conversion::Char` | `'\0'`、`%-5c`、`%2c` に `'あ'`、`sprintf` |
| 7.5 | 書式の検査、診断位置 | `%+c`・`%.1c`・`%c` に `u32`・`%s` に `char`、`\u{...}` を含む書式での位置 |
| 7.6 | 既存の規則 | freestanding での `import io` の拒否 |
| 8.1 | 全体 | 開始版との生成 C の比較、名前 `char` の拒否 |
| 8.2〜8.4 | 文書 | 例の実行と文書検査 |

## Error Handling

すべての誤りはコンパイル時の診断か、既存の停止の入口による停止で表す。実行時に停止するのは `n as char` の範囲外だけで、`std.char_from_u32` は停止しない。出力の失敗は既存の `io.Error` を返す。

## Testing Strategy

1. 開始版 `79a00d5` のコンパイラで、既存の E2E・snapshot の全事例と文書の例の生成 C を保存する。変更後に同じ入力で比較し、一致を確かめる（8.1）。std を使い、root に `fn n()`・`fn value()`・`fn char_from_u32()` を定義したプログラムを加え、関数の C 名が開始版と同じであることを確かめる。
2. 字句解析の単体試験で、リテラルとエスケープの値、誤りの種類、診断の範囲、誤りの後の字句を確かめる（2.x、3.x）。
3. `tests/char_type.rs` で、受理と拒否、診断文と位置を確かめる（1.x、4.x、5.x、6.x の型検査）。ワイルドカードの `match` の4か所と開始トークンの2つの一覧は、それぞれを通る事例を置く。
4. E2E で、比較・pattern・変換・出力の実行結果と終了コードを確かめ、snapshot で生成 C を固定する。`u32 → char` の停止は hosted と freestanding の両方で確かめる。
5. `%c` と `io.print(char)` は既存の io の試験に加え、出力のバイト列を比較する。
6. 文書の例は `io-example` の印で実行し、`tests/run_docs.py` を全部回す。
7. 標準検証（`tests/run_compact.ps1`）と既存の CI 構成（gcc・clang の C99〜C23 × O0・O2、MSVC）で確かめる。
