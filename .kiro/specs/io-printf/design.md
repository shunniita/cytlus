# io-printf 技術設計

## 概要

[承認済み要件](requirements.md)の47基準を対象に、hosted の同梱モジュール `io` へ `io.printf` と `io.sprintf` を追加する。書式は C と同じで、書式と引数の対応はコンパイル時に検査する。整形は C ランタイムの書式関数を使わずに行い、OS・コンパイラ・ロケールによらず同じバイト列を作る。

```cytlus
import io;
fn report(name: str, count: i32, ratio: f64) -> std.Result<Unit, io.Error> {
    return io.printf("%-6s|%4d|%.2f\n", name, count, ratio);
}
fn label(buf: &mut [u8], id: u16) -> std.Result<i64, io.SprintfError> {
    return io.sprintf(&mut buf, "item-%04x", id);
}
```

`report("abc", 7, 0.125)` は `abc   |   7|0.12` と LF を書く。`label` は9バイト以上のバッファに `item-000a`（`id` が10のとき）を書いて `Ok(9)` を返す。8バイトのバッファなら `Err(io.SprintfError::BufferTooSmall())` を返し、バッファを変えない。

バッファは、既存の可変スライス引数と同じく `&mut buf` や `&mut arr[0..n]` で渡す。要件1.2の `io.sprintf(buf, ...)` の `buf` は、この渡し方を指すものとして扱う。

## Boundary Commitments

### This Spec Owns

書式文字列の解析と検査、呼び出しの補助関数への差し替え、変換指定ごとの引数の型検査、`io.SprintfError` の条件付き追加、整数・文字列・浮動小数点の整形、標準出力とバッファへの書き込み、到達した書式処理に限った C 生成を扱う。

### Out of Boundary

標準エラーへの書式付き出力、利用者定義の可変長引数関数、文字列リテラル以外の書式、`*` による幅と精度、長さ修飾子、`%c`・`%p`・`%n`・`%a`・`%A`、`bool`・`&[u8]`・C の整数型・参照・型仮引数の型・利用者定義型の引数、NUL 終端付きの書き込みは扱わない。`src/stdlib/io.cyt`、既存の `io` 関数、`io.Error`、既存の runtime 区画の本文、評価計画・伝播計画・通常の呼び出しの C 生成は変えない。

### Allowed Dependencies

既存の import 解決、同梱 `io` の由来情報、`checked_*` と同じ補助関数の合成方法、標準 Result、直接呼び出しの記録と評価計画、到達性、C 名管理、`cytlus_io_write_bytes` を使う。新たなアロケーター、Rust クレート、C ライブラリ、リンク対象は追加しない。

### Revalidation Triggers

書式の文法、引数の型の対応、補助関数の署名を変えたら、診断と型検査の試験を再実行する。runtime の区画、書き出し、浮動小数点の桁生成を変えたら、参照実装との比較と全構成の実行を再実行する。`io.cyt`、ロード処理、型の番号付けを変えたら、非利用プログラムの生成 C とヘッダーのバイト一致、ローカルの `io.cyt` の優先、freestanding を再検証する。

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

`checked_*` と同じく、型付けの前に呼び出しを走査し、書式ごとに補助関数を Cytlus のソースとして合成する（Synthesis）。型付けは `io.printf` と `io.sprintf` の呼び出しを補助関数への直接呼び出しに差し替え、引数を変換指定ごとに検査する。補助関数は書式の文字列も仮引数として受け取るので、実引数の数と位置は元の呼び出しと一致する。そのため評価計画・伝播計画・呼び出しの C 生成は通常の関数呼び出しと同じ経路を通る。生成 C では補助関数の代役の本体を、書式から作った C の本体に置き換える。

## File Structure Plan

リポジトリルートからの相対パス。新規と記したファイル以外は既存。

| 境界 | ファイル | 担当 |
|---|---|---|
| Synthesis | `src/io_format.rs`（新規） | 呼び出しの走査、補助関数と `SprintfError` の合成、呼び出し位置の対応表 |
| Synthesis | `src/io_format/spec.rs`（新規） | 書式文字列の解析、`FormatPlan` と診断の生成、書式内の位置の計算 |
| Loader | `src/lib.rs`、`src/iterator_syntax.rs` | `checked_operations::attach` の後に合成を呼び、結果を解析へ渡す。生成前の未置換検査に補助関数を加える |
| Typing | `src/semantic.rs`、`src/semantic/generic_types/functions.rs`、`src/semantic/traits.rs` | 合成結果を `ResolvedGlobals` と `TypingContext` へ、汎用関数の本体検査と `IoBindings::resolve` の呼び出し元を含めて配線する |
| Typing | `src/semantic/io.rs` | 対応表と `SprintfError` の解決、補助関数の署名の照合 |
| Typing | `src/semantic/typing.rs` | `resolve_qualified_callee` での差し替え、`type_format_call` による引数の検査 |
| Validated | `src/validated.rs` | 補助関数の `FormatPlan` を読み取り専用で公開 |
| Reachability | `src/reachability.rs` | 残った補助関数から必要な runtime の区画を集計 |
| Emission | `src/cnames/io.rs` | 書式用の runtime の全ファイルスコープ識別子の予約と置換 |
| Emission | `src/codegen/io.rs` | 補助関数の C 本体の生成、Result の組み立て、区画の取り出し |
| Runtime | `src/codegen/io_runtime.c` | `format_core`、`format_put`、`format_pad`、`format_stream`、`format_int`、`format_text`、`format_float` の区画 |
| Verification | `tests/io_printf.rs`（新規） | 型検査・診断・生成物の試験 |
| Verification | `tests/io_printf/`（新規） | 期待値生成器、C ドライバー、全構成の実行 |
| Verification | `tests/run_compact.ps1`、`.github/workflows/ci.yml` | 標準検証と CI への登録 |
| Verification | `docs/LANGUAGE_SPEC.md` | 使い方、書式の表、上限、C との違い |

## 処理の流れ

```mermaid
sequenceDiagram
    participant Caller
    participant Helper
    participant Runtime
    Caller->>Helper: 評価済みの引数（書式、sprintf はバッファも）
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
| 1.8 | Synthesis, Typing | 呼び出し以外の参照と型引数の指定の拒否 |
| 1.9 | Typing | 左から1回ずつの評価、評価中のトラップや早期 return で出力なし |
| 2.1–2.6 | Runtime | 各型の端点、NUL、`%%`、LF |
| 3.1–3.8 | Runtime | 期待値との比較、ちょうど中間の丸め、特殊値、ゼロ、`f32` |
| 4.1–4.5 | Runtime | フラグの組み合わせ、幅、精度、UTF-8 の切り位置 |
| 4.6, 4.7 | Synthesis | 無意味なフラグと上限超過の診断 |
| 5.1–5.4 | Emission, Runtime | 標準出力のバイト列、失敗の注入、`io.print` との順序、`?` |
| 6.1–6.6 | Emission, Runtime | ちょうど収まる・1バイト足りない・空、バッファの不変、出力なし、`printf` との一致 |
| 6.7 | Synthesis | `io.Error` の網羅 `match` が変更なしで通る |
| 7.1, 7.2 | Runtime | 全構成とロケールでの一致 |
| 7.3, 7.4 | Loader, Synthesis | freestanding、ローカルの `io.cyt` の優先 |
| 7.5, 7.6 | Synthesis, Reachability | 非利用プログラムの生成 C とヘッダーのバイト一致、既存 `io` 関数の結果 |

## コンポーネントとインターフェース

### Synthesis

`io_format::attach(loaded, std, checked)` は、`LoadedProgram.bundled_io_module` があるときだけ、`checked_operations::attach` の後に呼ぶ。同梱の `io` を import しているモジュールの関数本体を `dependency_expressions` で走査する。`<別名>.printf(...)` と `<別名>.sprintf(...)` で、別名が同梱の `io` に解決される呼び出しを、型引数の有無にかかわらずすべて対象にする。ローカルの `io.cyt` を読んだ場合と freestanding では `bundled_io_module` が無いので何もしない（要件7.3、7.4）。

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

次の場合は補助関数を作らず、対応表に診断を記録する。

| 条件 | 基準 | 診断の位置 |
|---|---|---|
| 型引数を指定した | 1.8 | 型引数 |
| 書式の実引数が無い（`io.printf()`、`io.sprintf(&mut b)` など） | 1.4 | 呼び出し全体 |
| 書式が文字列リテラルでない | 1.3 | 書式の実引数 |
| 未知の変換文字、長さ修飾子、`*`、末尾で途切れた `%`、非対応の変換 | 1.6 | 書式内の該当箇所 |
| 変換と相容れないフラグ、`%%` へのフラグ・幅・精度 | 4.6 | 書式内の該当箇所 |
| 幅または精度が4095を超える | 4.7 | 書式内の該当箇所 |
| 引数の個数の不一致 | 1.4 | 呼び出し全体。期待する個数と実際の個数を示す |

相容れないフラグは、`d`・`i`・`u`・`s` への `#`、`s` への `0`、`u`・`x`・`X`・`o`・`s` への `+` と空白とする。書式内の位置は、リテラルの元の綴りをたどって求める。エスケープ（`\n`・`\r`・`\t`・`\\`・`\"`・`\0`）は、どれも元の綴りで2バイト、解釈後は1バイトになる。

対応表は読み取り専用とし、型付けが呼び出しに到達したときに診断を報告する。汎用関数の事前検査は同じ本体を複数回走査するので、報告で項目を消費しない。到達しない呼び出しの診断が先に出ることはない。

補助関数は `(種類, 解釈後の書式のバイト列)` ごとに1つ作り、同じ書式の呼び出しで共有する。仮引数は元の呼び出しと同じ並びにし、書式の位置には `str` の仮引数を置く。値の仮引数の型は変換の種類で決める。

| 変換 | 仮引数の型 |
|---|---|
| `d`、`i` | `i64` |
| `u`、`x`、`X`、`o` | `u64` |
| `s` | `str` |
| `f`、`F`、`e`、`E`、`g`、`G` | `f64` |

合成するソースの例を示す。代役の本体はすべての仮引数を使ったうえで失敗を返す。

```cytlus
import std;
import io;
fn print_0(format: str, a0: str, a1: i64, a2: f64) -> std.Result<Unit, io.Error> {
    format; a0; a1; a2;
    return std.Result::<Unit, io.Error>::Err(io.Error::Write());
}
fn buffer_1(buffer: &mut [u8], format: str, a0: u64) -> std.Result<i64, io.SprintfError> {
    buffer.len; format; a0;
    return std.Result::<i64, io.SprintfError>::Err(io.SprintfError::BufferTooSmall());
}
```

補助モジュールの ID は `checked.helper_module.map_or(std.next_module, |id| ModuleId(id.0 + 1))` とし、表示パスは `<cytlus:io-format>` とする。`import std;` は `std.module` に、`import io;` は `bundled_io_module` に結び付ける。

`pub enum SprintfError { BufferTooSmall }` は、利用者のコードが参照するときだけ、同梱の `io` モジュールの宣言として追加する。参照の検出は `program_needs_bundled_std` と同じ網羅的な走査で行い、式・型の注記（関数と extern 関数の署名、`let`・`const`、フィールド、enum の payload、trait の署名、impl のヘッダー、関数リテラル、キャスト、入れ子の型引数）・パターンの中の `<別名>.SprintfError` と、`<別名>.sprintf` の呼び出しを対象にする。enum を追加したプログラムでは、型引数を持つ enum の具体化の番号がずれる。非利用プログラムでは宣言・補助関数・予約名を一切増やさないので、生成 C とヘッダーは開始版と一致する（要件6.7、7.5）。

### Typing

`resolve_qualified_callee` で、対象モジュールが同梱の `io` で名前が `printf` か `sprintf` のときは、通常の関数探索より前に対応表を引く。項目があれば `Callee::Format` を返し、`type_call` は `type_format_call` に進む。

`type_format_call` は `type_checked_operation` と同じ形で、次を行う。

1. 対応表の項目が診断なら、それを報告する。`sprintf` の1番目の実引数があれば、それだけは `&mut [u8]` の仮引数として通常の参照の実引数の検査にかけ、検査で積んだ参照の記録は回復後に取り除く。残りの実引数は独立に型付けする。こうして `&mut buf` や `&mut arr[0..4]` に余計な診断を出さず、診断を書式の誤りの1件にとどめる。
2. `sprintf` のバッファは、`&mut [u8]` の仮引数に渡す通常の参照の実引数として検査する。可変借用の規則は既存の検査に任せる。
3. 書式の実引数は、通常の `str` の値として型付けする。文字列リテラルの使用の記録も通常どおり行う。
4. 値の実引数は `type_checked_operation` と同じ2段階で型付けする。まず `&x` などの参照の実引数を、要件1.5の形（`` `%d` expects a signed integer, found `&i32` ``）で拒否する。次に式を `Expectation::AnyValue` で型付けし、型が確定していればそれを使う。保留中の整数・浮動小数点（接尾辞のないリテラルや、それだけからなる式）のときだけ、符号付きの変換なら `i64`、符号なしの変換なら `u64`、浮動小数点の変換なら `f64` を `finalize_operand` に与えて確定し、範囲を検査する（要件1.7）。仮引数の型を期待型として式の中へ降ろさないので、`if c { x } else { 0 }` や `(1 + 2) + x`（`x: i32`）は `i32` のまま受理される。
5. 型が変換の受け付ける型でなければ、`` `%d` expects a signed integer, found `u32` `` のように、変換と型を示して実引数の位置で診断する（要件1.5）。受け付ける型は、`d`・`i` が `i8`〜`i64`、`u`・`x`・`X`・`o` が `u8`〜`u64`、`s` が `str`、浮動小数点の変換が `f32` と `f64` である。
6. `record_direct_call` で補助関数を記録し、`ValueCandidate::Call` を元の呼び出しの全実引数（書式を含む）で左から順に積む。戻り型は補助関数の戻り型とする。

`io.printf` を呼び出し以外で参照した場合は、`io.cyt` に宣言が無いので既存の未定義の診断になる（要件1.8）。

実引数の型が仮引数より狭い場合（`i32` を `i64` に、`f32` を `f64` に渡すなど）は、値を変えない拡幅である。生成 C は補助関数のプロトタイプを先に宣言するので、C11 6.5.2.2 の規定により、実引数は仮引数の型へ代入と同じく変換される。符号付き同士・符号なし同士・`float` から `double` への変換だけが起きるので値は変わらず、`-Wall -Wextra` と MSVC の `/W4` でも警告は出ない。呼び出しの C 生成と変換計画（`CastPlan`）は変更しない。評価計画とmove検査が値の実引数の型と仮引数の型の一致を要求しないことは、レビューで確認済みである（`src/semantic/evaluation.rs` の候補登録と `src/semantic/moves/flow.rs` の呼び出しの検査）。

### Reachability と Emission

`IoRuntimeNeeds` に、残った補助関数の `FormatPlan` から必要な区画を加える。

| 区画 | 必要になる条件 | 依存 |
|---|---|---|
| `format_core` | 補助関数が1つでも残る | なし |
| `format_put` | 断片か変換を含む書式がある | `format_core` |
| `format_pad` | 変換を含む書式がある | `format_core` |
| `format_stream` | `printf` の補助関数が残る | `format_core`、`write_bytes` |
| `format_int` | 整数の変換がある | `format_put`、`format_pad` |
| `format_text` | `%s` がある | `format_put`、`format_pad` |
| `format_float` | 浮動小数点の変換がある | `format_put`、`format_pad` |

新しい区画は既存の `float_digits` と同じく `#ifdef` で囲み、ファイル全体を include する既存の試験ドライバーに影響させない。区画内のファイルスコープ識別子（関数、型、多倍長整数の補助関数）はすべて `cnames/io.rs` で予約し、割り当てた名前に置換する。

補助関数の本体は書式から生成し、書式の仮引数は `(void)` で使用済みにする。リテラルの断片は既存の文字列リテラルのエスケープで C の文字列にする。`sprintf` は同じ断片の列を、数えるだけの受け口とバッファの受け口で2回実行する。`printf` は出力用の受け口で1回実行する。Result の組み立てでは既存の `render_enum_value` を共有し、`printf`（`Ok(())` と `io.Error`）と `sprintf`（`Ok(n)` と `io.SprintfError`）でそれぞれ組み立てる。出力先の `Stream` の仮引数は持たない。代役の本体が置き換わらないまま出力されないよう、`lib.rs` の生成前の検査に補助関数を加える。

## データモデルと Runtime

### 受け口

```c
typedef struct cytlus_io_fmt_sink {
    unsigned char *buf;   /* NULL なら数えるだけ */
    size_t len;           /* これまでに作ったバイト数 */
    int (*drain)(struct cytlus_io_fmt_sink *);  /* printf だけが設定する */
    int stream;
    int status;           /* 0 成功、2 書き込み失敗、3 flush 失敗、4 長さの溢れ */
    size_t used;
    unsigned char chunk[512];
} cytlus_io_fmt_sink;
```

`format_core` は受け口の型だけを持つ。バイト列を受け取る `put` は `format_put`、同じバイトを n 個並べる `pad` は `format_pad` の区画に分ける。`put` は断片か変換が1つでもあるとき、`pad` は変換が1つでもあるときだけ出力し、使わない static 関数を残さない（`-Werror=unused` と MSVC の C4505）。どちらも `<string.h>` を使わず、1バイトずつのループで書く。生成 C の標準ヘッダーは増やさない。n が0なら何もせず、ポインターの加算や参照もしない。

長さの溢れの検査は、`drain` を持たない受け口（`sprintf` の計数とバッファ）だけで行い、加算の前に `n > SIZE_MAX - len` なら `status` を4にする。`printf` の受け口は `used` と書き込みの結果だけを管理し、累積の長さで止まらない。`status` が0でなくなった後は、`put`・`pad`・`drain` のどれも何もしない。最初の失敗の値を保持し、後の処理で上書きしない。

`format_stream` の `drain` は `chunk` を `cytlus_io_write_bytes` に渡す。最後の `drain` は残りが0バイトでも呼び、`io.print("")` と同じく flush の成否を返す。受け口の処理は `drain` を関数ポインター経由でだけ呼ぶので、`sprintf` だけのプログラムに `write_bytes` は含まれない。

`sprintf` は1回目の後、`status == 0` かつ `len` がバッファの長さ以下のときだけ2回目を実行する。

### 整数（要件2.1–2.3、4.1–4.3）

値は `int64_t` か `uint64_t` で受け取り、絶対値を `uint64_t` で求める（最小値を反転しない）。基数8・10・16の数字を24バイトの局所領域に下位桁から詰める。精度は最小の桁数で、精度0かつ値0なら数字を作らない。`%#o` は先頭が `0` になるまで精度を上げる。`%#x` と `%#X` は値が0でないときだけ `0x` か `0X` を付ける。`0` フラグは、精度も `-` も無いときだけ符号と接頭辞の後をゼロで埋める。幅の残りは `pad` で埋め、長い詰め物を局所領域に置かない。

### 文字列（要件2.4、4.2、4.4）

精度があれば、切る長さ `cut` を `min(len, 精度)` とする。`0 < cut < len` の間だけ `s[cut]` を調べ、継続バイト（`10xxxxxx`）なら `cut` を1減らすことを繰り返す。NUL も1バイトとして数える。幅は空白で埋め、`-` なら右側を埋める。

### 浮動小数点（要件3.1–3.8、4.5）

`f64` のビット列を共用体で読み、符号、指数、仮数に分ける。`f32` は呼び出しで `f64` に広がっているので同じ処理になる。浮動小数点の演算、libm、ロケールは使わない。

- **NaN・無限大**：小文字の変換では `nan` と `inf`、大文字の変換では `NAN` と `INF` と書く。NaN には符号を付けず、無限大は負なら `-` を付ける。`+` と空白のフラグは非負として適用する。`0` フラグでも空白で埋める。
- **ゼロ**：指数の見積もりより前に分ける。有効桁は無く、10進指数は0として扱う。`%f` は `0.000000`、`%e` は `0.000000e+00`、`%g` は `0` になる。`%#g` は `0.00000`、`%#.0g` は `0.` になる。負のゼロには `-` を付ける。
- **正規化**：値を `f × 2^e` とし、多倍長整数 `r` と `s` で `r / s` が値になるよう置く。`10^k ≤ v < 10^(k+1)` を満たす10進指数 `k` を、仮数のビット長から整数演算で見積もり、比較で補正する。そのうえで、`k+1` が負なら `r` に `10^(-(k+1))`、正なら `s` に `10^(k+1)` を掛け、`0.1 ≤ r/s < 1` に揃える。既存の `float_digits` 区画と同じ規約である。
- **桁の生成**：`r` を10倍して `s` で割った商（0〜9、引き算の繰り返し）を1桁ずつ得る。余りが0になれば、以降の桁はすべて0なので生成を止める。
- **丸めの位置**：生成する桁数 N を、`%f` は `k + 1 + P`、`%e` は `P + 1`、`%g` は P（0なら1）とする。
  - N > 0：N 桁を作った時点の余りで `2r` と `s` を比べる。大きければ切り上げ、等しければ最後の桁が奇数のときだけ切り上げる。
  - N = 0（`%f` で丸め位置が先頭の有効桁のちょうど1つ上）：`r/s` は丸め位置の単位に対する値の比である。`2r > s` のときだけ切り上げ、等しければ直前の桁を偶数の0とみなして切り捨てる。例えば `%.0f` で `0.5` は `0`、`0.51` は `1`、`0.49` は `0` になる。
  - N < 0（2つ以上上）：値は丸め位置の単位の0.1倍未満なので、常に0に丸める。例えば `%.0f` で `0.06` は `0` になる。
  - 切り上げの繰り上がりは桁の列をさかのぼり、先頭を越えたら桁の列を `1` にして `k` を1増やす。`%.0f` で `1.5` と `2.5` はどちらも `2`、`%.2f` で `0.125` は `0.12` になる。
- **桁の保持**：先頭の0でない桁から末尾の0でない桁までの有効数字の列は、正確な展開でも高々767桁である。これを800桁の局所領域に置く。`%f` の小数点の直後に並ぶ先頭の0と、精度が有効数字を超える部分の末尾の0は、領域に入れずに `pad` で書く。
- **容量**：`k ≥ 0` かつ `e ≥ 0` なら、`r < 2^1024`、`s ≤ 10^309` である。`e < 0` で `v ≥ 1` なら `e ≥ -52` なので、`s < 2^106` である。`k < 0` なら、`s = 2^(-e) ≤ 2^1074`、`r < s` である。見積もりの補正中の1桁のずれを含めても、途中の `10r` は `2^1082` 未満であり、32ビット×40語（1280ビット）に収まる。
- **整形**：`%e` は指数を符号付きの2桁以上で書く。`%g` は C11 の規則どおり、丸め後の指数 X と P について `P > X ≥ -4` なら `%f` 形式（精度 P-1-X）、それ以外は `%e` 形式（精度 P-1）とし、`#` が無ければ小数部の末尾の0と不要な小数点を除く。`#` があれば `%.0f`・`%.0e` でも小数点を書く。負のゼロと、丸めて0になる負の値には `-` を付ける。全体の長さを先に求めてから、幅・符号・ゼロ埋め・桁の順に書く。

## エラー処理

| 発生点 | 呼び出し側に見える結果 |
|---|---|
| 書式・個数・型・フラグ・上限の誤り | コンパイル時の診断。生成 C は出力しない |
| `printf` の書き込み失敗 | `Err(io.Error::Write())`。それまでに送った部分は取り消さず、以後は書かない |
| `printf` の flush 失敗 | `Err(io.Error::Flush())` |
| `sprintf` の容量不足または長さの溢れ | `Err(io.SprintfError::BufferTooSmall())`。バッファは1バイトも変わらない |
| 実引数の評価中のトラップや早期 return | 補助関数を呼ばないので何も書かない |

## テスト戦略

1. **書式と型の診断（1.3–1.8、4.6、4.7）**：誤りの種類ごとに、診断の文面・位置・件数と、生成 C が出ないことを照合する。型引数の指定、`io.printf()` と `io.sprintf(&mut b)` の引数不足、`io.printf("%d", &x)`、エスケープの後ろにある誤りの位置を含める。接尾辞のないリテラルは、`i64` と `u64` の端点と1つ外側の値、負の値を `%u` に渡す場合を試す。汎用関数の中の呼び出しで診断が1回だけ出ることも確かめる。スライスの仮引数 `&mut buf` と部分スライス `&mut arr[0..4]` に書式の誤りがあるとき、診断が1件であることを確かめる。型仮引数の値を渡す場合と `const` の文脈での呼び出しも拒否されることを確かめる。
2. **呼び出しの経路（1.1、1.2、1.9、5.4）**：`%s` を使わない書式で `io.printf("%d", fallible()?)`、狭い型の伝播一時変数（`io.printf("%d %f", narrow_i32(), narrow_f32()?)`）、狭い型を含む複合式（`if c { x } else { 0 }`、`(1 + 2) + x`）、`as` 式の実引数、汎用関数の中の呼び出し、副作用を記録する複数の実引数、部分スライスのバッファを試す。実引数の評価中の早期 return とトラップで、何も出力されないことを確かめる。
3. **整形の比較（2.x、3.x、4.1–4.5）**：変換・フラグ・幅・精度の組み合わせを機械的に列挙する。値は各整数型の端点、0、1、`f64` と `f32` の境界値、ちょうど中間の値、乱択の値とする。期待値は試験側の独立した生成器で作る。浮動小数点の桁は Python の `decimal` で正確な値から丸める。`Decimal.from_float`、`ROUND_HALF_EVEN`、4500桁の文脈精度を使い、`f32` は先に binary32 へ確定させてから求める。整数・文字列・特殊値は C11 の規則を書き下した生成器で作る。Python の `%` 書式と glibc の `snprintf` は互換範囲の確認に使う。Python とは `%#o`、`%.0d` の0、`%#x` の0、`%08.3d`、`%08f` の無限大、`%s` の幅と精度が、glibc とは NaN の符号、埋め込み NUL、UTF-8 の途中の切断が違う。`%.0f` の `0.06`・`0.5`・`0.51`、`%#.0g` の `0.0` を固定の例として含める。`sprintf` の結果と `printf` のバイト列の一致も確かめる。
4. **`sprintf` のバッファ（6.1–6.5）**：ちょうど収まる、1バイト足りない、空の結果、長さ0のバッファを試す。呼び出しの前後でバッファ全体を比べ、書いた範囲より後ろと失敗時の内容が変わらないこと、NUL を足さないこと、標準出力と標準エラーが空であることを確かめる。
5. **`printf` の出力と失敗（5.x）**：空の書式、リテラルだけ、整数だけの書式と、`sprintf` だけのプログラムを、それぞれ独立した翻訳単位として全構成でコンパイルする。511、512、513バイトと、それより長い出力を試す。`io.print` と交互に出力して順序を確かめる。io-print の C ドライバーで、途中の書き込み失敗と flush 失敗を注入し、最初の失敗が返ること、以後に書き込みも再送もしないことを確かめる。成功の直後にトラップさせ、出力全体が残ることも確かめる。
6. **互換性（6.7、7.3–7.6）**：開始版 `23c932d` で通る非利用の入力について、生成 C と公開ヘッダーをバイト単位で比べる。`io` を使う既存の試験入力も含める。`io.sprintf` を呼ばずに enum の payload やパターンで `io.SprintfError` だけを使うプログラム、`io.Error` を網羅する `match`、ローカルの `io.cyt`、freestanding を試す。公開ヘッダーに書式用の内部名や補助関数名が出ないことも確かめる。
7. **構成**：io-print-float と同じ34構成（Linux と Windows の GCC・Clang、C99/C11/C17/C23 × O0/O2、MSVC の C11 × Od/O2）で実行し、ロケールを `de_DE.UTF-8` などにした実行も含める。標準検証は単独で実行する。

## 導入順

まず書式の解析と `FormatPlan`、診断を単体で作る。次に runtime の整数・文字列・浮動小数点の区画を C のドライバーと期待値生成器で固める。その後、合成・型付け・生成をつなぎ、`printf`、`sprintf`、`SprintfError` の順に有効にする。最後に非利用プログラムのバイト一致、全構成、文書を確かめる。runtime の区画と書式の解析は並行して進められるが、型付けと生成への組み込みは直列にする。

[調査記録](research.md)に既存の仕組みと判断の理由を示す。
