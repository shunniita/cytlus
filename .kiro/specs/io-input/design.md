# 設計書

## 概要

同梱の `io` に、標準入力のバイト読み込み・行読み込みと、バイト列から固定幅整数への変換を加える。読み込みは呼び出し側の `&mut [u8]` に書き、EOF を `Ok(None)`、入力の失敗を専用のエラー型で返す。

利用者から見た形は次のとおり。

```cytlus
import io;

fn main() {
    let mut buf: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 0];
    let mut total: i64 = 0;
    while (true) {
        let r = io.read_line(&mut buf);
        let std.Result::Ok(line) = r else { return; };
        let std.Option::Some(n) = line else { break; };
        let v = io.parse_i64(&buf[0..n]);
        let std.Result::Ok(x) = v else { return; };
        total = total + x;
    }
    io.print(total);
}
```

### Goals

- `io.read` と `io.read_line` で、EOF・空行・失敗を区別して標準入力を読める（要件1〜3）。
- `io.parse_i8` 〜 `io.parse_u64` で、読み込んだ範囲を10進整数に変換できる（要件4）。
- 入力を使わないプログラムの生成 C とヘッダーを開始版と一致させる（要件5.6）。

### Non-Goals

- ファイル入力、浮動小数点への変換、書式付き入力（`scanf` 相当）。
- 任意のバイナリの出力（`io.print_bytes` の UTF-8 検証は変えない）。
- 外部 C が同じプロセスで `stdin` を `FILE` 経由で読む場合との順序の保証。

## Boundary Commitments

### This Spec Owns

- 公開の宣言 `io.ReadError`、`io.ParseIntError`、`io.read`、`io.read_line`、`io.parse_i8`〜`io.parse_u64` と、それらを参照するプログラムにだけ宣言を追加する仕組み。
- 標準入力を読む C の runtime（OS ごとの1バイト取得、先読み、EOF の記録）と、10進整数の解析。
- 言語仕様の「標準入力」の節と、io-input の試験・標準検証・CI への登録。

### Out of Boundary

- 既存の出力関数、`io.Error`、`io.printf`・`io.sprintf` の挙動と生成 C。
- `?` の型規則（エラー型の暗黙変換は追加しない）。
- freestanding とローカル `io.cyt` の解決規則（既存の分岐をそのまま使う）。

### Allowed Dependencies

- `src/io_format.rs` の `add_sprintf_error` と同じ、io モジュールへの宣言追加の方式。
- `src/modules/references.rs` の参照の網羅的な走査。
- 既存の可変スライス・部分スライスの引数規則と `let ... else`。

### Revalidation Triggers

- 参照の走査（`program_mentions`）の対象構文が変わったとき。
- `io_result` が payload 付きの `Err` を扱うよう変わったとき。
- 生成 C の対象構成（コンパイラ・C 規格）が増えたとき。

## アーキテクチャ

```mermaid
flowchart LR
    src[利用者の .cyt] --> load[modules.rs 読み込み]
    load --> add[io_input.rs<br/>参照があれば宣言を追加]
    add --> sem[semantic/io.rs<br/>入力の葉を照合]
    sem --> gen[codegen/io.rs<br/>葉の本体を C に置換]
    gen --> rt[io_runtime.c<br/>read_byte / parse_*]
```

宣言は Cytlus のソースで追加し、型付けは通常の関数呼び出しとして行う。io-printf のような専用の型付け（`Callee::Format`）は要らない。公開関数そのものが葉で、C 生成が本体を runtime の呼び出しに置き換える。

## File Structure Plan

| ファイル | 種別 | 責務 |
|---|---|---|
| `src/stdlib/io_input.cyt` | 新規 | 追加する宣言（2つの enum と10個の関数の代役本体） |
| `src/io_input.rs` | 新規 | 参照の判定と、宣言の io モジュールへの追加（`add_input_declarations`） |
| `src/modules/references.rs` | 変更 | `program_needs_io_input` と、探索対象の名前（`ReadError`・`ParseIntError`・`read`・`read_line`・`parse_*`） |
| `src/io_format.rs` | 変更 | `attach`（199行付近）で、`add_sprintf_error` の隣に `add_input_declarations` の呼び出しを加える。`lib.rs` の `synthesize_helpers` から `checked_operations::attach` より前に呼ばれる位置 |
| `src/semantic/io.rs` | 変更 | `IoLeaf` に入力の葉を加え、入力の宣言があるときだけ署名を照合する欄 `input: Option<InputBindings>` を持つ |
| `src/reachability.rs` | 変更 | `IoRuntimeNeeds::add` の網羅的な `match` に入力の葉を加え、必要な区画（`read_byte`、`peek_byte`、`read`、`read_line`、`parse_*`）だけを立てる |
| `src/codegen/io.rs` | 変更 | `io_body` で入力の葉を `input_leaf_body` に分け、その本体を生成する |
| `src/codegen/io_runtime.c` | 変更 | 区画 `read_byte`、`peek_byte`、`read`、`read_line`、`parse_signed`、`parse_unsigned` |
| `src/cnames/io.rs` | 変更 | 入力の区画の識別子と静的状態の補助名の割り当て。`headers()` の `<io.h>`・`<fcntl.h>` の条件を「`write_bytes` または `read_byte`」に広げる。`io_header_conflict` の FUNCTIONS に `_read`・`_isatty` を加える |
| `src/cnames.rs`、`src/entry_point.rs` | 変更 | `write_bytes` を条件にしている名前の衝突回避（`cnames.rs:1496`、`entry_point.rs:159`）を、`read_byte` を使う場合にも効かせる。同梱の `read` が C の `read` と衝突しないようにするため |
| `docs/LANGUAGE_SPEC.md` | 変更 | 「標準入力」の節。4599行付近の「標準入力は扱いません」を書き換える |
| `tests/io_input.rs` | 新規 | 型付け・診断・freestanding・ローカル `io.cyt` の試験 |
| `tests/io_input/suite.py` ほか | 新規 | 生成した実行ファイルに標準入力を流す試験と、全構成での実行 |
| `tests/run_compact.ps1`、`.github/workflows/ci.yml` | 変更 | io-input の段とジョブの登録 |

## 公開の宣言

`src/stdlib/io_input.cyt` の内容（本体は代役で、C 生成が置き換える）。

```cytlus
pub enum ReadError { EmptyBuffer, Read, LineTooLong }
pub enum ParseIntError { Invalid, OutOfRange }

pub fn read(buffer: &mut [u8]) -> std.Result<std.Option<i64>, ReadError> { ... }
pub fn read_line(buffer: &mut [u8]) -> std.Result<std.Option<i64>, ReadError> { ... }
pub fn parse_i8(text: &[u8]) -> std.Result<i8, ParseIntError> { ... }
// parse_i16, parse_i32, parse_i64, parse_u8, parse_u16, parse_u32, parse_u64 も同じ形
```

| 結果 | `read` | `read_line` |
|---|---|---|
| `Ok(Some(n))` | `1 <= n <= buffer.len` のバイトを格納 | 改行を除いた本文 `0 <= n <= buffer.len` を格納 |
| `Ok(None)` | EOF | EOF（その行に1バイトも無い） |
| `Err(EmptyBuffer)` | `buffer.len == 0`。入力を消費しない | 同左 |
| `Err(Read)` | 入出力エラー。バッファと消費量は保証しない | 同左（読み捨て中のエラーも含む） |
| `Err(LineTooLong)` | 返さない | 本文が容量を超えた。行末まで読み捨て済み |

| 結果 | `parse_*` |
|---|---|
| `Ok(v)` | 要件4.2の書式を満たし、範囲内 |
| `Err(Invalid)` | 書式の誤り（符号なしの型への `-` を含む） |
| `Err(OutOfRange)` | 書式は正しいが範囲外 |

名前の判断:

- 長さは既存の慣習（`xs.len`、`io.sprintf` の成功値）に合わせて `i64` にする。
- 入出力エラーは `io.Error::Write` と対になる `Read` とする。`io.Error` には variant を足さない（要件5.6）。
- 戻り型からの型引数の推論はない（`docs/LANGUAGE_SPEC.md:63`）ので、汎用の `parse<T>` ではなく型ごとの関数にする。

## 宣言の追加

`add_input_declarations(loaded)` は `add_sprintf_error` と同じ手順を取る。

1. `loaded.bundled_io_module` が `None`（freestanding、ローカル `io.cyt`）なら何もしない（要件5.4、5.5）。
2. `program_needs_io_input` が、io の別名に続く上記の名前の参照（式・型注記・パターン、`program_needs_sprintf_error` と同じ網羅範囲）を探す。無ければ何もしない。
3. `io_input.cyt` を `<cytlus:io-input>` として解析し、enum と関数の `module` を io に付け替えて追加する。

参照の有無で宣言を出し分けるので、入力を使わないプログラムの生成 C は変わらない。追加したプログラムでは、型引数を持つ enum の具体化の番号がずれる（io-printf と同じ扱い）。

`program_needs_io_input` が見逃すと、利用者は「`io.read` が無い」という通常の未定義の診断を受ける。走査の網羅性は試験で押さえる。

## 意味解析

`IoBindings` に `input: Option<InputBindings>` を加える。`InputBindings::resolve` は、追加した宣言がある場合だけ2つの enum の variant と10個の関数の署名を厳密に照合し、食い違えば既存と同じ内部エラー `inconsistent bundled io declarations` を出す。`IoLeaf` に次を加える。

```rust
Read,
ReadLine,
ParseSigned { min: i64, max: i64 },
ParseUnsigned { max: u64 },
```

`parse_i8` は `ParseSigned { min: -128, max: 127 }` のように、関数名から境界を決める。既存の `leaves: [_; 9]` は変えない。

## C 生成と runtime

### 葉の本体

既存の `io_leaf_body` は `io.Error` の variant と、最後の仮引数が `Stream` であることを前提にしているので、入力の葉には使わない。`io_body` の段階で入力の葉を `input_leaf_body` に分ける。`buffer` は既存の `sprintf` と同じくスライス構造体の `data`・`len` メンバーで渡す。

`Ok(Some(n))` と `Ok(None)` は、関数の戻り型の `Ok` の payload から `std.Option` の EnumId を取り出し、`render_enum_value` で組み立てた文字列を `io_result(id, Ok(..))` に渡して作る。`Err` は戻り型の `Err` の enum（`ReadError` または `ParseIntError`）の variant 名で引く。

| 葉 | runtime の呼び出し | 戻り値の対応 |
|---|---|---|
| `Read` | `read(data, len, &n)` | 0 `Ok(Some(n))`、5 `Ok(None)`、6 `Err(EmptyBuffer)`、7 `Err(Read)` |
| `ReadLine` | `read_line(data, len, &n)` | 上に加えて 8 `Err(LineTooLong)` |
| `ParseSigned` | `parse_signed(data, len, min, max, &v)` | 0 `Ok((T)v)`、1 `Err(Invalid)`、2 `Err(OutOfRange)` |
| `ParseUnsigned` | `parse_unsigned(data, len, max, &v)` | 同上 |

`switch` の `default` は既存の葉（`default: return` 最後の Err）に倣い、`read`・`read_line` は `Err(Read)`、`parse_*` は `Err(Invalid)` を返す。runtime がこれ以外の値を返すことはない。

### 1バイトの取得（区画 `read_byte`・`peek_byte`）

`static int read_byte(int *out)` は 0 で1バイト、5 で EOF、7 で入出力エラーを返す。`static int peek_byte(int *out)` は消費しない先読みで、行読み込みの CRLF の判定だけに使う。`peek_byte` は独立した区画にし、`read_line` を使うときだけ埋め込む（`read` だけのプログラムで未使用の static 関数が警告にならないように）。

`read_byte` と `peek_byte` のどちらで EOF を見ても、静的な `eof` 印を立てる。印が立った後はどちらも読まずに EOF を返す（要件1.3。端末で `abc\r` の後に EOF を入れた場合も、次の呼び出しで待たない）。

静的状態（`eof` 印、行頭かどうか、Windows の 4096 バイトのバッファと位置・残量、複製した記述子）の名前は、`float_digits_aux` と同じく `CNames.io` が補助名として割り当てる。

| OS | 取得 | 先読み |
|---|---|---|
| POSIX | `getc(stdin)`。`EOF` なら `ferror(stdin)` で EOF と失敗を分ける | `getc` の後に `ungetc` |
| Windows | 初回に `_fileno(stdin)` が負なら 7 を返す（既存の `write_bytes` と同じ検査。MSVC で無効な記述子を `_dup` に渡すと異常終了するため）。それ以外は `_dup(_fileno(stdin))` し、複製だけを `_setmode(_O_BINARY)` にする。静的な 4096 バイトのバッファへ `_read` し、そこから1バイトずつ返す | バッファの先頭を見る（空なら `_read` で補充） |

Windows で `stdin` の `FILE` を使わないのは、text モードでの CRLF→LF の変換と `0x1A` の終端扱いを避けるため（要件2.2）。元の `stdin` のモードは変えない。記述子がコンソールのとき（`_isatty`）に限り、行の先頭の `0x1A` を EOF として扱い、`eof` 印を立てる（要件2.5）。binary ではコンソールの Ctrl+Z が `0x1A` のまま届き、EOF を入力する手段がなくなるためで、パイプとファイルは `0x1A` を保つ（要件2.2）。「行の先頭」は、最初の読み込み、または直前に取得したバイトが LF の位置を指し、静的な印で追う。コンソールで行頭の Ctrl+Z を `_read` が既に0バイト（EOF）として返すかは確認できていない。実装の最初に手で確かめ、0バイトで返るなら `_isatty` の分岐は入れず、その0バイトで要件2.5を満たす。

### バイト読み込み（区画 `read`）

1. `len == 0` なら 6。
2. `read_byte` を繰り返して格納する。容量に達した、LF を格納した、EOF または失敗になった、のいずれかで止まる。
3. 1バイトも格納せずに EOF なら 5、失敗なら 7。格納後に失敗したときも 7（要件1.5で内容は保証しない）。1バイト以上格納して EOF なら、格納分を成功として返し、EOF は次の呼び出しで返る。

LF で止めるのは、端末から1行ずつ返すためで、要件2.1（1バイト以上、容量以下）の範囲内にある。

### 行読み込み（区画 `read_line`）

```
len == 0 → return 6
n = 0; any = false; over = false
loop:
  r = read_byte(&c)
  r == 7 → return 7
  r == 5 → any ? 終わり : return 5
  any = true
  c == LF → 終わり
  c == CR かつ peek_byte が LF → LF を消費して終わり
  n < len ? buf[n++] = c : over = true
終わり: over ? return 8 : (*out = n, return 0)
```

- CR の判定を格納より先に行うので、本文が容量ちょうどの `abc\r\n` は成功する（要件3.4）。
- 超過後も行末まで読み続ける（要件3.5、3.6）。超過時は先頭 `len` バイトを書いた状態で、内容は保証しない。
- 先読みで失敗したときは 7 を返す。

### 整数の解析（区画 `parse_signed`・`parse_unsigned`）

1. 前後の ASCII 空白（0x20、0x09〜0x0D）を除く。
2. 省略可能な `+` または `-` を1個読む。符号なしで `-` なら 1。
3. 1桁以上の `0`〜`9` が範囲の終わりまで続かなければ 1。
4. 値を `uint64_t` で積む。途中で `UINT64_MAX` を超えても書式の検査は最後まで続け、超過の印だけ立てる（書式の誤りを優先する。要件4.6）。
5. 超過、または符号と大きさが `min`〜`max` に入らなければ 2。`-9223372036854775808` は大きさ `2^63` を `uint64_t` で比べてから変換する。

ロケールに依存する `strtoll` と `isspace` は使わない。

## 処理の流れ

```mermaid
sequenceDiagram
    participant U as 利用者のコード
    participant L as read_line（生成 C）
    participant B as read_byte
    U->>L: io.read_line(&mut buf)
    alt buf.len == 0
        L-->>U: Err(EmptyBuffer)
    else
        loop 行末まで
            L->>B: 1バイト
            B-->>L: バイト / EOF / 失敗
        end
        L-->>U: Ok(Some(n)) / Ok(None) / Err(Read) / Err(LineTooLong)
    end
```

## 要件対応表

| 要件 | 対応する設計 |
|---|---|
| 1.1 | 公開の宣言（`&mut [u8]`）。既存の可変部分スライスの規則 |
| 1.2、1.7 | `read`・`read_line` は `buffer[0..n]` だけに書き、NUL を足さない |
| 1.3 | `read_byte` の `eof` 印 |
| 1.4 | `len == 0` の検査を `read_byte` より先に行う |
| 1.5 | 戻り値 7 と `Err(Read)` |
| 1.6 | 静的なバッファだけを使い、`malloc` を呼ばない |
| 1.8 | 既存の出力は成功時点で flush 済み（`cytlus_io_write_bytes`）。入力側で追加の処理は不要 |
| 2.1〜2.4 | `read` の手順。両関数が同じ `read_byte` を使い、先読みは消費しない |
| 2.2 | Windows の binary の複製記述子、POSIX の `getc` |
| 2.5 | Windows のコンソール（`_isatty`）での行頭の `0x1A` の扱い（手で確認） |
| 3.1〜3.6 | `read_line` の手順 |
| 4.1 | 型ごとの8関数 |
| 4.2〜4.6 | `parse_signed`・`parse_unsigned` |
| 5.1 | 戻り型が `std.Result<_, io.ReadError>` などの関数で `?` が使える。既存の `?` と `errdefer` の規則のまま |
| 5.2、5.3 | 言語仕様の実行例と、suite の echo・合計のプログラム |
| 5.4、5.5 | `bundled_io_module` が `None` のとき宣言を追加しない |
| 5.6 | `io.Error` と既存の宣言を変えない。非利用プログラムの生成 C の一致を試験 |

## エラー処理

- 入力と出力のエラー型は別で、`?` は暗黙に変換しない。両方を扱う関数では、利用者が `match` で自分のエラー型に写す。言語仕様の例で示す。
- `parse_*` の失敗は入力を変更しない。
- runtime の戻り値に想定外の値が来ることはない。生成 C の `switch` の `default` は「C 生成と runtime」の節のとおり。

## テスト戦略

| 層 | 内容 | 要件 |
|---|---|---|
| `tests/io_input.rs` | 型付けの受理（配列全体、部分スライス、`?`、`let ... else`）と拒否（`&[u8]` を `read` に渡す、`parse_u8` の結果を `i8` に入れる等）。freestanding とローカル `io.cyt` で宣言が追加されないこと | 1.1、4.1、5.1、5.4、5.5 |
| 参照の走査の単体試験 | 型注記・パターン・入れ子の型引数での参照を検出し、無関係な `read` という名前では追加しないこと | 5.6 |
| 標準入力の試験（suite） | Python から実行ファイルに入力のバイト列を渡し、出力と終了コードを照合する。不正な UTF-8、NUL、CR 単独、`0x1A`、容量ちょうど、容量+1、`\n\r\n`、最終行の改行なし、空入力、EOF 後の再読み込み、`read` と `read_line` の交互 | 1.2〜1.5、1.7、2.1〜2.4、3.1〜3.6 |
| 入出力エラー | 読めない標準入力で `Err(Read)` を返すこと。POSIX は `sh -c 'exec 0<&-; ./prog'` で閉じる。Windows は書き込み専用で開いたファイルを標準入力に渡し（`subprocess` の `stdin=open(path, "wb")`）、`_read` を失敗させる | 1.5 |
| 長さ0のバッファ | `&mut buf[0..0]` で `EmptyBuffer` を返し、続く読み込みが先頭から読むこと | 1.4 |
| 整数の解析 | 8型それぞれについて、上下限、上下限±1、先頭の0の連続、空白の6種類、`+`、`-0`、要件4.3の失敗例、100桁の9。期待値の生成器は、要件4.2の書式（ASCII 空白6種類、符号1個、ASCII 数字1桁以上）を正規表現 `[ \t\n\v\f\r]*[+-]?[0-9]+[ \t\n\v\f\r]*` の完全一致と、符号なしの `-` の拒否で独立に判定する。Python の `int` は、この判定を通った文字列の値の計算にだけ使う。`int` は `1_000`、全角数字、前後の Unicode 空白を受理するため、書式の判定には使わない | 4.2〜4.6 |
| echo と合計 | 要件5.2の入力を1バイトずつの容量でも読み、未完の UTF-8 を持ち越す echo。要件5.3の合計 | 5.2、5.3 |
| `?` と `errdefer` | 読み込み失敗・解析失敗を `?` で伝播し、後続が実行されず `errdefer`・`defer` が順に動くこと | 5.1 |
| 互換性 | 開始版との比較で、入力を使わない全入力の生成 C とヘッダーが一致すること | 5.6 |
| 構成 | Windows の GCC・Clang・MSVC、Linux の GCC・Clang の全構成で suite を実行する（io-printf と同じ34構成） | 全体 |

Windows のコンソールでの Ctrl+Z（要件2.5）は自動試験にできないため、行頭の Ctrl+Z で EOF になること、行の途中の Ctrl+Z がバイトとして残ることを手で確認して記録する。

## 導入順

1. runtime の区画と C 生成（葉の本体）。
2. 宣言の追加と意味解析の照合。
3. 試験（suite と Rust）、言語仕様、標準検証と CI への登録。
