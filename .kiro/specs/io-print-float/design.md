# io-print-float 技術設計

## 概要

[承認済み要件](requirements.md)の19基準を対象に、同梱 `io` の `Print` を `f32`・`f64` に実装する。値は読み戻すと同じ値になる最短の10進表記で出力し、出力先・改行・失敗の扱いは io-print のまま変えない。

```cytlus
import io;
fn main() -> i32 {
    let x: f32 = 0.1;
    let r = io.println(1.5);
    let s = io.println(x);
    let t = io.println(1e21);
    return 0;
}
```

標準出力は `1.5`、`0.1`、`1e21` の各行になる。

## Boundary Commitments

### This Spec Owns

`f32`・`f64` の `Print` 実装、その末端関数、ビット列から10進表記への変換、通常表記と指数表記の切り替え、特殊値の綴り、浮動小数点を出力したときに限る C 生成を扱う。

### Out of Boundary

桁数・幅・精度の指定、16進浮動小数点表記、文字列から浮動小数点への変換、ロケールに従う表記、新しい公開関数・型・エラーの種類は追加しない。出力先・改行・flush・失敗とトラップの扱いは io-print の設計をそのまま使う。

### Allowed Dependencies

io-print の `IoLeaf`、同梱 `io.cyt`、到達性、C 名管理、ランタイム区間の切り出しを使う。生成 C は C99 の整数型と共用体だけで変換し、浮動小数点演算、libm、ロケール依存の関数、新しいヘッダーを使わない。

### Revalidation Triggers

ランタイムの桁生成や整形を変えたら、参照実装との比較、端点の固定データ、f32 の総当たりを再実行する。指数表記の境界を変えたら言語仕様と全例を更新する。`IoLeaf` や到達性を変えたら、非利用時の生成 C を開始版と再比較する。

## アーキテクチャ

```mermaid
flowchart LR
    Library["io.cyt: impl Print for f32/f64"] --> Typing["semantic/io.rs: leaf_f32/leaf_f64 の登録"]
    Typing --> Reachability["reachability.rs: f32_fmt/f64_fmt"]
    Reachability --> Emission["codegen/io.rs: 末端本体"]
    Emission --> Runtime["io_runtime.c: write_f32/write_f64 → float_digits → write_bytes"]
```

io-print と同じく、組み込み処理は private な末端関数に閉じ込める。末端は値と出力先を受け取り、ランタイムの書き出し関数を呼んで同じ Result を返す。

## File Structure Plan

リポジトリルートからの相対パス。新規と記したファイル以外は既存。

| 境界 | ファイル | 担当 |
|---|---|---|
| Library | `src/stdlib/io.cyt` | `leaf_f32`・`leaf_f64` の宣言と `impl Print for f32`・`impl Print for f64` |
| Typing | `src/semantic/io.rs` | `IoLeaf::F32`・`IoLeaf::F64` の追加と、名前・署名による登録表の拡張（7→9） |
| Reachability | `src/reachability.rs` | `f32_fmt`・`f64_fmt` と共通の `float_digits` の依存を集計 |
| Emission | `src/cnames/io.rs` | `write_f32`・`write_f64`・`float_digits` の補助名の割当 |
| Emission | `src/codegen/io.rs` | 2種類の末端本体と、区間の出力順への追加 |
| Runtime | `src/codegen/io_runtime.c` | `float_digits`・`write_f32`・`write_f64` 区間 |
| Verification | `tests/io_print.rs` | 型の受理・推論・汎用関数・freestanding・非利用時の生成 C |
| Verification | `tests/io_print/float_reference.py`（新規） | f64 は `repr`、f32 は `fractions` による厳密な参照と固定データ |
| Verification | `tests/io_print/verify_float.py`（新規） | 全構成での実行とバイト比較、ロケール切り替え |
| Verification | `tests/io_print/float_exhaustive.c`（新規） | f32 全ビット列の読み戻しと最短性（Linux glibc、手動実行） |
| Verification | `tests/io_print/suite.py`、`.github/workflows/ci.yml` | 既存の io-print 段への組み込みと、Linux CI のロケール準備 |
| Docs | `docs/LANGUAGE_SPEC.md`、`docs/TRAITS.md` | 出力できる値・表記規則・指数表記の境界・例の更新 |

## 要件対応表

| 基準 | 担当 | 検証内容 |
|---|---|---|
| 1.1 | Library, Typing | `io.print(1.5)` の受理と f64 としての出力 |
| 1.2 | Library | 全出力関数×両出力先×f32・f64 |
| 1.3 | Library, Typing | `T: io.Print` の汎用関数に f32・f64 を渡す |
| 1.4 | Library, Runtime | io-print の改行・評価回数・失敗注入を浮動小数点でも観測 |
| 2.1, 2.2, 2.3 | Runtime | 参照実装との一致、f32 の総当たり |
| 2.4, 2.5, 2.6, 2.7 | Runtime | 整形規則の固定データ（境界の前後、`.0`、指数の綴り） |
| 2.8 | Runtime | 最大値・最小正規化数・最小非正規化数と符号反転 |
| 3.1, 3.2, 3.3 | Runtime | 符号・ペイロード違いの NaN、±無限大、±0 |
| 4.1 | Runtime, Verification | 全構成で本文のバイト列が一致 |
| 4.2 | Runtime, Verification | 小数点がカンマのロケールでの出力 |
| 5.1 | Typing | freestanding で `io` が未解決のまま |
| 5.2 | Reachability, Emission | 非利用時の生成 C が開始版とバイト一致 |

## コンポーネントとインターフェース

### Library と Typing

`io.cyt` に既存の整数と同じ形で追加する。

```cytlus
fn leaf_f32(value: f32, dest: Stream) -> std.Result<Unit, Error> { /* 代役本体 */ }
fn leaf_f64(value: f64, dest: Stream) -> std.Result<Unit, Error> { /* 代役本体 */ }
impl Print for f32 {
    fn write(value: &Self, dest: Stream) -> std.Result<Unit, Error> { return leaf_f32(value, dest); }
}
impl Print for f64 {
    fn write(value: &Self, dest: Stream) -> std.Result<Unit, Error> { return leaf_f64(value, dest); }
}
```

代役本体（引数を使ってから `Err(Error::Write())` を返す）と値の渡し方は既存の `leaf_signed` と `impl Print for i64` に合わせる。`semantic/io.rs` の `IoLeaf::signature` に `("leaf_f32", f32)`・`("leaf_f64", f64)` を足し、登録表を9要素にする。登録漏れ・署名違いは既存と同じ内部整合性エラーになる。型推論・trait 境界・出力関数の規則は変更しない。

### Reachability と Emission

`IoRuntimeNeeds` に `f32_fmt`・`f64_fmt` を加える。どちらかが立てば `float_digits` と `write_bytes` も必要にする。`IoNames` は `cytlus_io_write_f32`・`cytlus_io_write_f64`・`cytlus_io_float_digits` を必要なときだけ割り当てる。`codegen/io.rs` の区間の出力順は `write_bytes` → … → `float_digits` → `write_f32` → `write_f64` とし、呼ばれる側を先に置く。末端本体は `write_f32(stream, value)` の結果を既存の整数末端と同じ Result 変換に通す。

## データモデルと Runtime

### 区間

| 区間 | 入力 | 処理 |
|---|---|---|
| `write_f32` | `float` | 共用体で `uint32_t` に読み替え、符号・指数8ビット・仮数23ビットに分ける。特殊値を処理し、有限値は `float_digits(符号, 仮数, 2進指数, 下側が狭いか)` へ渡す |
| `write_f64` | `double` | 同じく `uint64_t`、指数11ビット・仮数52ビット |
| `float_digits` | 符号、`uint64_t` 仮数、`int` 2進指数、下側が狭いか、出力先 | 最短の桁と10進指数を求め、整形して `write_bytes` で1回送る |

正規化数は暗黙の1を仮数に加え、非正規化数は指数を最小値に固定する。下側が狭いのは、仮数が最小の正規化仮数（暗黙の1だけ）で、指数が最小でない場合に限る。

### 特殊値（要件3）

指数が全ビット1で仮数が0でなければ `NaN`（符号を見ない）、仮数が0なら符号に応じて `inf`／`-inf`。指数と仮数がともに0なら `0.0`／`-0.0`。

### 桁生成（要件2.1–2.3）

Burger & Dybvig の自由形式出力を、32ビット語・固定長40語の多倍長整数で行う。値 v = f × 2^e について、r／s = v、m+／s と m-／s を丸め区間の上下の半幅とする。最近接偶数丸めで読み戻すため、仮数が偶数なら区間の両端を含み、奇数なら含まない。

初期値は Burger & Dybvig の自由形式出力のとおりとする。e ≥ 0 なら r = f·2^(e+1)、s = 2、m+ = m- = 2^e（下側が狭いときは r と s を2倍し、m+ = 2^(e+1)）。e < 0 なら r = 2f、s = 2^(1-e)、m+ = m- = 1（下側が狭いときは r と s を2倍し、m+ = 2）。

1. 10進指数 k を `e` と仮数のビット長から整数演算で推定する。k ≥ 0 なら s に 10^k を、k < 0 なら r・m+・m- に 10^-k を掛け、上端（r + m+ と s の比較）で ±1 を補正する。
2. 各桁で r・m+・m- をそれぞれ10倍し、r を s で割った商（0〜9、引き算で求める）を次の桁、剰余を新しい r とする。丸め区間の幅 m± も毎回10倍するので、区間は常に同じ尺度で比較される。
3. 剰余が下端に達したか（low）、剰余＋m+ が上端に達したか（high）で終了を判定する。両方なら 2r と s を比べ、小さければ切り捨て、大きければ切り上げ、等しければ最後の桁が偶数になる方を選ぶ。
4. 切り上げで最後の桁が10になったら、0にして1つ前の桁へ繰り上げ、0になった末尾の桁を落とす。先頭まで繰り上がったら桁列を `1` にして10進指数に1を足す。

**容量**　補正後は r + m+ ≤ 10s が成り立ち、ループ中の各値は 10s 未満に収まる。s の最大は e < 0 側の 2^(2-e) ≤ 2^1076（f64 の最小非正規化数）と、e ≥ 0 側の 4·10^309 < 2^1029 の大きい方なので、すべての中間値は 2^1080 未満、つまり 32ビット語で34語に収まる。固定長は余裕を見て40語とする。f32 は最大でも 2^155 未満で、同じ領域を使う。

必要な演算は、小さな整数との乗算、加算、減算、比較、左シフトだけ。浮動小数点演算・libm・ロケール依存の関数は使わない（要件4.1、4.2）。

### 整形（要件2.4–2.7）

桁列 d1…dn（n ≤ 17）と、v = d1.d2…dn × 10^E となる E から次の規則で組み立てる。負の値は先頭に `-` を付ける。

| 条件 | 形 | 例 |
|---|---|---|
| 0 ≤ E ≤ 15 | 桁を E+1 桁目の後ろで区切る。足りなければ0を補い、小数部がなければ `.0` | `1.0`、`123.5`、`100.0` |
| -5 ≤ E < 0 | `0.` の後に (-E-1) 個の0と桁 | `0.001`、`0.00001` |
| E < -5 または E > 15 | d1、n > 1 なら `.` と残りの桁、`e`、負なら `-`、|E| の10進 | `1e21`、`1.5e-7`、`1e16` |

E は値そのものではなく、桁生成で得た最短表記の10進指数とする。例えば f32 の `1e-5` は内部では約 `9.999999747e-6` だが、最短表記は `1`・E = -5 なので `0.00001` と書く。通常表記の範囲 `10^-5 ≤ |v| < 10^16` は、この E が -5 以上 15 以下であることとして言語仕様に記載する。CPython の `repr` とは境界が異なる（`repr` は `1e-05`・`1e+16` と書く）。最長は符号込み24バイトで、固定長32バイトの領域に組み立ててから1回で送る。

## エラー処理

変換は失敗しない。書き出しの失敗は io-print の `write_bytes` がそのまま `Err(Write)` または `Err(Flush)` を返す。本文を1回で送るため、改行付き出力の「本文が成功したときだけ改行」の規則も既存どおり働く。

## テスト戦略

1. **型（1.1–1.3、5.1）**　`tests/io_print.rs` で `io.print(1.5)`、f32 変数、`print_ref`・`println_with`・`eprint` の各関数、`T: io.Print` の汎用関数を受理し、freestanding の `io.print(1.5)` は既存の未解決診断のままであることを確認する。
2. **値（2.1–2.8、3.1–3.3）**　`float_reference.py` が固定データと乱択データ（各型1万件、乱数の種を記録）の期待文字列を作る。f64 の期待値は `repr` を要件の綴りに直したもの、f32 は `fractions` で丸め区間を厳密に求め、最短桁の候補を総当たりした結果とする。固定データには、各通常表記の境界の前後（`9.999…e15`、`1e16`、`1e-5`、`9.99…e-6`）、整数値、2^53 前後、最大値、最小正規化数、最小非正規化数、その符号反転、符号とペイロードの違う NaN、±無限大、±0 を含める。
3. **全構成（1.4、4.1）**　`verify_float.py` が io-print と同じ34構成で同じ入力を実行し、標準出力・標準エラーのバイト列を期待値と比較する。改行付き出力と、io-print の障害注入で本文の書き込みを失敗させたときに改行が出ないことも確認する。
4. **ロケール（4.2）**　C ドライバーで小数点がカンマのロケール（Windows は `German`、Linux は `de_DE.UTF-8`）に切り替えてから Cytlus の出力を呼び、期待値と一致することを確認する。Linux CI ではロケールを生成する手順を足し、切り替えに失敗したら未実行として失敗に数える。
5. **総当たり（2.1–2.2）**　`float_exhaustive.c` で f32 の全 2^32 ビット列を種類ごとに確認する。有限値は、出力を glibc の `strtof` で読み戻してビット列まで一致すること（±0 も符号を含む）と、1桁少ない最近接の2候補がどちらも読み戻せないこと（最短性）。NaN はビット列にかかわらず出力が `NaN` であること。無限大は符号に応じて `inf`／`-inf` であること。CI には入れず、Linux で1回実行して検証記録に残す。
6. **互換性（5.2）**　開始版 `84a3dbb` と、io-print の検証入力（整数・文字列・バイト列）と既存の非利用入力について、生成 C をバイト単位で比較する。
7. **性能の記録**　f64 を1万回出力する時間を io-print の整数と同じ条件で計測し、検証記録に残す。目標値は設けない。

## 導入順

まずランタイムの3区間と、参照実装との単体比較を作る（C だけで閉じ、コンパイラの変更に依存しない）。次に `IoLeaf`・登録表・到達性・補助名・末端本体を接続し、`io.cyt` の実装を足して公開する。最後に全構成の検証、ロケール、総当たり、文書を整える。

[調査記録](research.md)に算法の比較と境界の根拠を示す。
