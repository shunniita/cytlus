# io-printf 技術設計

## 概要

[承認済み要件](requirements.md)の47基準を対象に、hosted の同梱モジュール `io` へ `io.printf` と `io.sprintf` を追加する。書式は C と同じで、書式と引数の対応はコンパイル時に検査する。整形は C ランタイムの書式関数を使わずに行い、OS・コンパイラ・ロケールによらず同じバイト列を作る。

```cytlus
import io;
fn report(name: str, count: i32, ratio: f64) -> std.Result<Unit, io.Error> {
    return io.printf("%-6s|%4d|%.2f\n", name, count, ratio);
}
fn label(buf: &mut [u8], id: u16) -> std.Result<i64, io.SprintfError> {
    return io.sprintf(buf, "item-%04x", id);
}
```

`report("abc", 7, 0.125)` は `abc   |   7|0.12` と LF を書く。`label` は9バイト以上のバッファに `item-000a`（`id` が10のとき）を書いて `Ok(9)` を返す。8バイトのバッファなら `Err(io.SprintfError::BufferTooSmall())` を返し、バッファを変えない。

## Boundary Commitments

### This Spec Owns

書式文字列の解析と検査、呼び出しの補助関数への差し替え、変換指定ごとの引数の型検査、`io.SprintfError` の条件付き追加、整数・文字列・浮動小数点の整形、標準出力とバッファへの書き込み、到達した書式処理に限った C 生成を扱う。

### Out of Boundary

標準エラーへの書式付き出力、利用者定義の可変長引数関数、文字列リテラル以外の書式、`*` による幅と精度、長さ修飾子、`%c`・`%p`・`%n`・`%a`・`%A`、`bool`・`&[u8]`・C の整数型・参照・型仮引数の型・利用者定義型の引数、NUL 終端付きの書き込みは扱わない。`src/stdlib/io.cyt`、既存の `io` 関数、`io.Error`、`float_digits` 区画の本文は変えない。

### Allowed Dependencies

既存の import 解決、同梱 `io` の由来情報、`checked_*` と同じ補助関数の合成方法、標準 Result、直接呼び出しの記録と評価計画、到達性、C 名管理、`cytlus_io_write_bytes` を使う。新たなアロケーター、Rust クレート、C ライブラリ、リンク対象は追加しない。

### Revalidation Triggers

書式の文法、引数の型の対応、補助関数の署名を変えたら、診断と型検査の試験を再実行する。runtime の区画、書き出し、浮動小数点の桁生成を変えたら、参照実装との比較と全構成の実行を再実行する。`io.cyt` やロード処理を変えたら、非利用プログラムの生成 C のバイト一致、ローカルの `io.cyt` の優先、freestanding を再検証する。

## アーキテクチャ

```mermaid
flowchart LR
    Loader --> Synthesis
    Synthesis --> Typing
    Typing --> Validated
    Validated --> Reachability
    Reachability --> Emission
    Emission --> Runtime
```

`checked_*` と同じく、型付けの前に呼び出しを走査し、書式ごとに補助関数を Cytlus のソースとして合成する（Synthesis）。型付けは `io.printf` と `io.sprintf` の呼び出しを補助関数への直接呼び出しに差し替え、引数を変換指定ごとに検査する。生成 C では補助関数の代役の本体を、書式から作った C の本体に置き換える。

## File Structure Plan

リポジトリルートからの相対パス。新規と記したファイル以外は既存。

| 境界 | ファイル | 担当 |
|---|---|---|
| Synthesis | `src/io_format.rs`（新規） | 呼び出しの走査、補助関数と `SprintfError` の合成、呼び出し位置の対応表 |
| Synthesis | `src/io_format/spec.rs`（新規） | 書式文字列の解析、`FormatPlan` と診断の生成、書式内の位置の計算 |
| Loader | `src/lib.rs`、`src/iterator_syntax.rs` | `checked_operations::attach` の後に合成を呼び、結果を解析へ渡す |
| Typing | `src/semantic/io.rs` | 対応表と `SprintfError` の解決、補助関数の署名の照合 |
| Typing | `src/semantic/typing.rs` | `resolve_qualified_callee` での差し替え、`type_format_call` による引数の検査 |
| Validated | `src/validated.rs` | 補助関数の `FormatPlan` を読み取り専用で公開 |
| Reachability | `src/reachability.rs` | 残った補助関数から必要な runtime の区画を集計 |
| Emission | `src/cnames/io.rs` | 書式用の runtime 名の予約 |
| Emission | `src/codegen/io.rs` | 補助関数の C 本体の生成、区画の取り出し |
| Runtime | `src/codegen/io_runtime.c` | `format_core`、`format_stream`、`format_int`、`format_text`、`format_float` の区画 |
| Verification | `tests/io_printf.rs`（新規） | 型検査・診断・生成物の試験 |
| Verification | `tests/io_printf/`（新規） | 参照実装との比較、C ドライバー、全構成の実行 |
| Verification | `tests/run_compact.ps1`、`.github/workflows/ci.yml` | 標準検証と CI への登録 |
| Verification | `docs/LANGUAGE_SPEC.md` | 使い方、書式の表、上限、C との違い |

## 処理の流れ

```mermaid
sequenceDiagram
    participant Caller
    participant Helper
    participant Runtime
    Caller->>Helper: 評価済みの引数（sprintf はバッファも）
    alt printf
        Helper->>Runtime: 断片を順に出力用の受け口へ
        Runtime->>Runtime: 512バイトごとに write_bytes
        Runtime-->>Helper: 残りを write_bytes して状態を返す
        Helper-->>Caller: Ok(()) または Err(Write/Flush)
    else sprintf
        Helper->>Runtime: 断片を数えるだけの受け口へ
        alt 長さがバッファを超える
            Helper-->>Caller: Err(BufferTooSmall)、バッファは不変
        else 収まる
            Helper->>Runtime: 同じ断片をバッファへ
            Helper-->>Caller: Ok(n)
        end
    end
```

## 要件対応表

| 基準 | 担当 | 検証内容 |
|---|---|---|
| 1.1, 1.2 | Synthesis, Typing | 0個から複数の引数、`sprintf` のバッファ、補助関数の共有 |
| 1.3, 1.4, 1.6 | Synthesis | 書式の形・個数・文法の診断と、書式内の位置 |
| 1.5, 1.7 | Typing | 型の対応の診断、接尾辞のないリテラルの範囲 |
| 1.8 | Typing | 呼び出し以外の参照と型引数の指定の拒否 |
| 1.9 | Typing, Emission | 左から1回ずつの評価、評価中のトラップで出力なし |
| 2.1–2.6 | Runtime | 各型の端点、NUL、`%%`、LF |
| 3.1–3.8 | Runtime | 参照実装との比較、ちょうど中間の丸め、特殊値、負のゼロ、`f32` |
| 4.1–4.5 | Runtime | フラグの組み合わせ、幅、精度、UTF-8 の切り位置 |
| 4.6, 4.7 | Synthesis | 無意味なフラグと上限超過の診断 |
| 5.1–5.4 | Emission, Runtime | 標準出力のバイト列、失敗の注入、`io.print` との順序、`?` |
| 6.1–6.6 | Emission, Runtime | ちょうど収まる・1バイト足りない・空、バッファの不変、出力なし、`printf` との一致 |
| 6.7 | Synthesis | `io.Error` の網羅 `match` が変更なしで通る |
| 7.1, 7.2 | Runtime | 全構成とロケールでの一致 |
| 7.3, 7.4 | Loader, Synthesis | freestanding、ローカルの `io.cyt` の優先 |
| 7.5, 7.6 | Synthesis, Reachability | 非利用プログラムの生成 C のバイト一致、既存 `io` 関数の結果 |

## コンポーネントとインターフェース

### Synthesis

`io_format::attach(loaded, std)` は、`LoadedProgram.bundled_io_module` があり、`checked_operations::attach` を終えた後に呼ぶ。同梱の `io` を import しているモジュールの関数本体を、`checked_*` と同じ `dependency_expressions` で走査する。`<別名>.printf(...)` と `<別名>.sprintf(...)` で、別名が同梱の `io` に解決される呼び出しだけを対象にする。ローカルの `io.cyt` を読んだ場合は `bundled_io_module` が無いので何もしない（要件7.4）。freestanding でも同じ理由で何もしない（要件7.3）。

書式の位置にある実引数（`printf` は1番目、`sprintf` は2番目）が文字列リテラルなら、`FormatPlan` に解析する。

```rust
pub(crate) enum FormatKind { Print, Buffer }

pub(crate) struct FormatPlan {
    pub(crate) kind: FormatKind,
    pub(crate) pieces: Vec<Piece>,
}

pub(crate) enum Piece {
    Literal(Vec<u8>),            // `%%` は `%` として連結する
    Convert { argument: usize, spec: ConversionSpec },
}

pub(crate) struct ConversionSpec {
    pub(crate) conversion: Conversion,  // d i u x X o s f F e E g G
    pub(crate) flags: Flags,            // - + 空白 # 0 のビット集合
    pub(crate) width: Option<u16>,
    pub(crate) precision: Option<u16>,
}
```

文法は `%` の後に、フラグ（任意個、重複可）、幅（`0` 以外で始まる10進数）、精度（`.` と0桁以上の10進数。`.` だけなら0）、変換文字の順とする。幅と精度の上限はどちらも4095とする。C11 が1回の変換で保証を求める出力文字数の下限と同じ値である。

次の場合は補助関数を作らず、対応表に診断を記録する。診断は型付けが呼び出しに到達したときに報告し、到達しない呼び出しの診断が先に出ることはない。

| 条件 | 基準 | 診断の位置 |
|---|---|---|
| 書式が文字列リテラルでない | 1.3 | 書式の実引数 |
| 未知の変換文字、長さ修飾子、`*`、末尾で途切れた `%`、非対応の変換 | 1.6 | 書式内の該当箇所 |
| 変換と相容れないフラグ、`%%` へのフラグ・幅・精度 | 4.6 | 書式内の該当箇所 |
| 幅または精度が4095を超える | 4.7 | 書式内の該当箇所 |
| 引数の個数の不一致 | 1.4 | 呼び出し全体。期待する個数と実際の個数を示す |

相容れないフラグは、`d`・`i`・`u`・`s` への `#`、`s` への `0`、`u`・`x`・`X`・`o`・`s` への `+` と空白とする。書式内の位置は、リテラルの元の綴りをたどって求める。エスケープ（`\n`・`\r`・`\t`・`\\`・`\"`・`\0`）は、どれも元の綴りで2バイト、解釈後は1バイトになる。

補助関数は `(種類, 解釈後の書式のバイト列)` ごとに1つ作り、同じ書式の呼び出しで共有する。仮引数の型は変換の種類で決める。

| 変換 | 仮引数の型 |
|---|---|
| `d`、`i` | `i64` |
| `u`、`x`、`X`、`o` | `u64` |
| `s` | `str` |
| `f`、`F`、`e`、`E`、`g`、`G` | `f64` |

合成するソースの例を示す。代役の本体はすべての仮引数を使ったうえで失敗を返す。生成時に置き換わらないまま出力されることはない。

```cytlus
import std;
import io;
fn print_0(a0: str, a1: i64, a2: f64) -> std.Result<Unit, io.Error> {
    a0; a1; a2;
    return std.Result::<Unit, io.Error>::Err(io.Error::Write());
}
fn buffer_1(buffer: &mut [u8], a0: u64) -> std.Result<i64, io.SprintfError> {
    buffer.len; a0;
    return std.Result::<i64, io.SprintfError>::Err(io.SprintfError::BufferTooSmall());
}
```

補助関数のモジュール ID には、`checked_*` の補助モジュールの次の未使用の ID を使う。表示パスは `<cytlus:io-format>` とする。

`pub enum SprintfError { BufferTooSmall }` は、走査で `<別名>.sprintf` の呼び出しか、式または型の注記（関数の署名、`let` の型、フィールドの型）に `<別名>.SprintfError` を見つけたときだけ、同梱の `io` モジュールの宣言として追加する。既存の enum の後ろに追加するので、既存の型の番号と生成 C は変わらない（要件6.7、7.5）。

### Typing

`resolve_qualified_callee` で、対象モジュールが同梱の `io` で名前が `printf` か `sprintf` のときは、通常の関数探索より前に対応表を引く。呼び出し位置の項目があれば `Callee::Format` を返し、`type_call` は `type_format_call` に進む。

`type_format_call` は `type_checked_operation` と同じ形で、次を行う。

1. 型引数が指定されていれば、`` `io.printf` takes no type arguments `` と診断する（要件1.8）。
2. 対応表の項目が診断なら、それを報告し、実引数をそれぞれ独立に型付けして、引数自体の誤りも報告する。
3. `sprintf` のバッファは、`&mut [u8]` の仮引数に渡す通常の参照の実引数として検査する。可変借用の規則は既存の検査に任せる。
4. 値の実引数は `Expectation::AnyValue` で型付けする。接尾辞のない整数リテラルには、符号付きの変換なら `i64`、符号なしの変換なら `u64` を与え、範囲の検査は既存の確定処理に任せる（要件1.7）。
5. 型が変換の受け付ける型でなければ、`` `%d` expects a signed integer, found `u32` `` のように、変換と型を示して実引数の位置で診断する（要件1.5）。受け付ける型は、`d`・`i` が `i8`〜`i64`、`u`・`x`・`X`・`o` が `u8`〜`u64`、`s` が `str`、浮動小数点の変換が `f32` と `f64` である。
6. `record_direct_call` で補助関数を記録し、`ValueCandidate::Call` を左から順の実引数で積む。戻り型は補助関数の戻り型とする。

`io.printf` を呼び出し以外で参照した場合は、`io.cyt` に宣言が無いので既存の未定義の診断になる（要件1.8）。

実引数の型と仮引数の型が違う場合（`i32` を `i64` に渡すなど）は、値を変えない拡幅である。生成 C では既存の `as` と同じ変換補助（`cytlus_cast_*`）を通して渡し、C の暗黙の変換には頼らない。

### Reachability と Emission

`IoRuntimeNeeds` に、残った補助関数の `FormatPlan` から必要な区画を加える。

| 区画 | 必要になる条件 | 依存 |
|---|---|---|
| `format_core` | 補助関数が1つでも残る | なし |
| `format_stream` | `printf` の補助関数が残る | `format_core`、`write_bytes` |
| `format_int` | 整数の変換がある | `format_core` |
| `format_text` | `%s` がある | `format_core` |
| `format_float` | 浮動小数点の変換がある | `format_core` |

補助関数の本体は書式から生成する。リテラルの断片は既存の文字列リテラルのエスケープで C の文字列にする。`sprintf` は同じ断片の列を、数えるだけの受け口とバッファの受け口で2回実行する。`printf` は出力用の受け口で1回実行する。runtime の返り値から `Result` を作る処理は、既存の末端関数と同じ生成器を使う。

## データモデルと Runtime

### 受け口

```c
typedef struct cytlus_io_fmt_sink {
    unsigned char *buf;   /* NULL なら数えるだけ */
    size_t len;           /* これまでに作ったバイト数 */
    int (*drain)(struct cytlus_io_fmt_sink *);  /* printf だけが設定する */
    int stream;
    int status;           /* 0 成功、2 書き込み失敗、3 flush 失敗 */
    size_t used;
    unsigned char chunk[512];
} cytlus_io_fmt_sink;
```

`format_core` は、バイト列を受け取る `put` と、同じバイトを n 個並べる `pad` を持つ。`status` が0でなくなった後の書き込みは何もしない。`format_stream` の `drain` は `chunk` を `cytlus_io_write_bytes` に渡す。最後の `drain` は残りが0バイトでも呼び、`io.print("")` と同じく flush の成否を返す。`format_core` は `drain` を関数ポインター経由でだけ呼ぶので、`sprintf` だけのプログラムに `write_bytes` は含まれない。

長さの合計は `size_t` で数え、溢れる前に上限で止める。`sprintf` は合計がバッファの長さ以下のときだけ2回目を実行する。

### 整数（要件2.1–2.3、4.1–4.3）

値は `int64_t` か `uint64_t` で受け取り、絶対値を `uint64_t` で求める（最小値を反転しない）。基数8・10・16の数字を24バイトの局所領域に下位桁から詰める。精度は最小の桁数で、精度0かつ値0なら数字を作らない。`%#o` は先頭が `0` になるまで精度を上げる。`%#x` と `%#X` は値が0でないときだけ `0x` か `0X` を付ける。`0` フラグは、精度も `-` も無いときだけ符号と接頭辞の後をゼロで埋める。幅の残りは `pad` で埋め、長い詰め物を局所領域に置かない。

### 文字列（要件2.4、4.2、4.4）

精度があれば長さを精度で切り、切った位置の次のバイトが継続バイト（`10xxxxxx`）である間は1バイトずつ戻す。NUL も1バイトとして数える。幅は空白で埋め、`-` なら右側を埋める。

### 浮動小数点（要件3.1–3.8、4.5）

`f64` のビット列を共用体で読み、符号、指数、仮数に分ける。`f32` は呼び出し側で `f64` に広げてあるので同じ処理になる。浮動小数点の演算、libm、ロケールは使わない。

- **NaN・無限大**：小文字の変換では `nan` と `inf`、大文字の変換では `NAN` と `INF` と書く。NaN には符号を付けず、無限大は負なら `-` を付ける。`+` と空白のフラグは非負として適用する。`0` フラグでも空白で埋める。
- **桁の生成**：値を `f × 2^e` とし、多倍長整数 `r` と `s` で `r / s` が値になるよう置く。10進指数 `k`（`10^k ≤ v < 10^(k+1)`）を仮数のビット長から整数演算で見積もり、比較で補正する。`k` が負なら `r` に `10^(-k)`、正なら `s` に `10^k` を掛ける。以後は `r` を10倍して `s` で割った商（0〜9、引き算の繰り返し）を1桁ずつ得る。
- **丸めの位置**：`%f` は小数第 P 位、`%e` は有効数字 P+1 桁、`%g` は有効数字 P 桁（0なら1）で止める。止めた時点の余り `2r` と `s` を比べ、大きければ切り上げ、等しければ最後の桁が奇数のときだけ切り上げる。余りが0になれば以降の桁はすべて0なので生成を止める。切り上げの繰り上がりは桁の列をさかのぼり、先頭を越えたら `1` を足して `k` を1増やす。最初の有効桁より上の位置で止まる場合（`%.0f` の `0.5` など）は、最後の桁を0として同じ規則を適用する。例えば `0.5` は `0`、`1.5` と `2.5` は `2` になる。
- **桁の保持**：0でない桁は、正確な展開でも高々767桁である。800桁の局所領域に置き、精度がそれを超える部分は暗黙の0として `pad` で書く。
- **容量**：`k ≥ 0` かつ `e ≥ 0` なら、`r < 2^1024`、`s ≤ 10^308` である。`e < 0` で `v ≥ 1` なら `e ≥ -52` なので、`s < 2^102` である。`k < 0` なら、`s = 2^(-e) ≤ 2^1074`、`r < 10s` である。いずれの場合も途中の `10r` は `2^1082` 未満であり、32ビット×40語（1280ビット）に収まる。
- **整形**：`%e` は指数を符号付きの2桁以上で書く。`%g` は C11 の規則どおり、丸め後の指数 X と P について `P > X ≥ -4` なら `%f` 形式（精度 P-1-X）、それ以外は `%e` 形式（精度 P-1）とし、`#` が無ければ小数部の末尾の0と不要な小数点を除く。負のゼロと、丸めて0になる負の値には `-` を付ける。全体の長さを先に求めてから、幅・符号・ゼロ埋め・桁の順に書く。

## エラー処理

| 発生点 | 呼び出し側に見える結果 |
|---|---|
| 書式・個数・型・フラグ・上限の誤り | コンパイル時の診断。生成 C は出力しない |
| `printf` の書き込み失敗 | `Err(io.Error::Write())`。それまでに送った部分は取り消さない |
| `printf` の flush 失敗 | `Err(io.Error::Flush())` |
| `sprintf` の容量不足 | `Err(io.SprintfError::BufferTooSmall())`。バッファは1バイトも変わらない |
| 実引数の評価中のトラップや早期 return | 補助関数を呼ばないので何も書かない |

## テスト戦略

1. **書式と型の診断（1.3–1.8、4.6、4.7）**：誤りの種類ごとに、診断の文面・位置・件数と、生成 C が出ないことを照合する。エスケープの後ろにある誤りで、書式内の位置がずれないことを確かめる。接尾辞のないリテラルは、`i64` と `u64` の端点と1つ外側の値、負の値を `%u` に渡す場合を試す。
2. **整形の比較（2.x、3.x、4.1–4.5）**：変換・フラグ・幅・精度の組み合わせを機械的に列挙し、値は各整数型の端点、0、1、`f64` と `f32` の境界値、ちょうど中間の値、乱択の値とする。Python の `%` 書式を参照にし、`%#o` と `%s` の精度の2点は試験側で補正する。Linux では glibc の `snprintf` とも比較し、NaN の符号だけを補正する。`sprintf` の結果と `printf` のバイト列が一致することも確かめる。
3. **`sprintf` のバッファ（6.1–6.5）**：ちょうど収まる、1バイト足りない、空の結果、長さ0のバッファを試す。呼び出しの前後でバッファ全体を比べ、書いた範囲より後ろと失敗時の内容が変わらないこと、NUL を足さないこと、標準出力と標準エラーが空であることを確かめる。
4. **`printf` の出力と失敗（5.x）**：512バイトを超える出力、`io.print` との交互の出力、`?` の伝播を試す。io-print の C ドライバーで書き込み失敗と flush 失敗を注入する。成功の直後にトラップさせ、出力全体が残ることを確かめる。
5. **互換性（6.7、7.3–7.6）**：開始版 `23c932d` で通る非利用の入力について、生成 C をバイト単位で比べる。`io` を使う既存の試験入力も含める。`io.Error` を網羅する `match` を含むプログラムがそのまま通ること、ローカルの `io.cyt` と freestanding の振る舞いも確かめる。
6. **構成**：io-print-float と同じ34構成（Linux と Windows の GCC・Clang、C99/C11/C17/C23 × O0/O2、MSVC の C11 × Od/O2）で実行し、ロケールを `de_DE.UTF-8` などにした実行も含める。標準検証は単独で実行する。

## 導入順

まず書式の解析と `FormatPlan`、診断を単体で作る。次に runtime の整数・文字列・浮動小数点の区画を C のドライバーと参照実装で固める。その後、合成・型付け・生成をつなぎ、`printf`、`sprintf`、`SprintfError` の順に有効にする。最後に非利用プログラムのバイト一致、全構成、文書を確かめる。runtime の区画と書式の解析は並行して進められるが、型付けと生成への組み込みは直列にする。

[調査記録](research.md)に既存の仕組みと判断の理由を示す。
