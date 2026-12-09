# core-type-checking-and-inference 実装検証

## ゲート

| ゲート | 結果 |
|---|---|
| `cargo test --all-targets` | 466 passed / 0 failed（lib 384、cli 15、compile 17、diagnostics 35、type_diagnostics 15） |
| `cargo fmt --check` | PASS |
| clippy（`-D warnings`） | PASS |
| snapshot | 23/23、SKIP 0、exit 0 |
| gcc E2E | 23/23、SKIP 0、exit 0 |
| clang E2E | 23/23、SKIP 0、exit 0 |

`cargo test` は最初に失敗した test binary で止まるため、件数の合計では失敗を検出できない。
合否は終了コードで判定している。

## 既存 19 fixture の不変性

`git diff main -- tests/snapshot/expected/` の差分は新規 4 件（20-23）の追加だけで、
既存 19 件の期待 C は 1 バイトも変わっていない。gcc / clang の両 lane も 19 件すべてが
導入前と同じ終了コードで通る（R10.1）。

## 変えた受理・拒否

実バイナリの出力で確認した。

### 拒否へ変わったもの

| 入力 | 診断 |
|---|---|
| `1(2);` | `` `i32` is not callable `` |
| `let x = 42usize;` | `` `usize` is not a Cyan type name `` |
| `let x = 42isize;` | `` `isize` is not a Cyan type name `` |
| `let as: i32 = 1;` | ``expected a variable name after `let`, found `as` `` |
| `fn as() -> i32 { ... }` | ``expected a function name, found `as` `` |
| `let p: i32 = true;` | ``expected `i32`, found `bool` `` |
| `let b: bool = true; let n = b + 1;` | ``` `+` does not accept `bool` ``` |
| `fn f() -> i32 { }` | `` `f` does not return a value on every path `` |
| `let value = 9223372036854775807;` | `` `9223372036854775807` does not fit in `i32` and needs a type annotation `` |
| `let value: i64 = 18446744073709551615;` | `` `18446744073709551615` does not fit in `i64` `` |
| `fn wrapper() -> Unit { return noop(); }` | `` a function without a return type cannot return a value `` |

同じ構文要素へ 2 件並べない。`return 42usize;` を `Unit` 関数に書いた場合は、優先順位 1 の
接尾辞の誤りだけを出す。一方、互いに独立した誤りは両方出す。戻り値型注釈が未定義で、かつ
値位置に `Unit` を置いた `fn bad() -> Missing { return noop(); }` は
`` undefined type name `Missing` `` と `` expected a value, found `Unit` `` の 2 件になる。

`as` の予約語化は公開構文の変更であり、requirements の人間承認をもって採用した非互換変更。
リポジトリの E2E 入力と examples に識別子としての `as` は無い。

### 受理へ変わったもの

`u64` を要求する文脈での wide リテラルは、宣言の初期値に限らず通るようになった。
以前は「直接の `u64` 注釈付き初期値」という形だけが通っていた。

| 入力 | 結果 |
|---|---|
| `fn f() -> u64 { return 18446744073709551615; }` | 受理。`UINT64_C(...)` で出力 |
| `take(18446744073709551615)`（仮引数 `u64`） | 受理 |
| `B { v: 18446744073709551615 }`（フィールド `u64`） | 受理 |
| `let values: [u64; 1] = [18446744073709551615];` | 受理 |
| `let value: u64 = 18446744073709551615 + 0;` | 受理 |

### 新しく書けるようになったもの

| 入力 | 結果 |
|---|---|
| `let x = 1.5;` | `f64` として推論 |
| `let x = true;` | `bool` として推論 |
| `let m: i32 = n as i32;` | 範囲検査付きヘルパ経由の C を生成 |

## numeric-literal-and-terminal-fidelity の再検証

同 spec の 16 ケース表を実バイナリで再実行し、16/16 一致を確認した
（Revalidation Trigger の履行）。emission の出所を numeric_context から型検査へ
切り替える前後のどちらでも 16/16。

## 暫定コードの痕跡

`撤去条件` / `暫定` / `TODO` / `FIXME` / `allow(dead_code)` の grep は 0 件。
残っている抑制は `LiteralEntry::ty` の `#[cfg_attr(not(test), allow(dead_code))]` 1 件だけで、
これは撤去予定ではない。型の列は生成が読まないが、期待型が式の奥のリテラルまで届いたことを
位置ごとに確かめられるのはこの列だけである。

## 値としての `if`

R7.1 は構文解析のカーソル規約を揃えることで満たした。`parse_block_statement` を 2 層に分け、
式としての `if` は閉じ `}` の上で止まり、文としての `if` だけが次の文へ進む。これで値位置の
`if` も構文木が完成し、型付けが未対応として拒否できるようになった。

| 入力 | 診断 |
|---|---|
| `let x: i32 = if true { 1; } else { 2; };` | `` `if` as a value is unsupported `` |
| `return if true { 1; } else { 2; };` | 同上 |
| `f(if true { 1; } else { 2; })` | 同上 |
| `y = if true { 1; } else { 2; };` | 同上 |
| `if true { return 1; } else { return 2; }`（文） | 受理 |
