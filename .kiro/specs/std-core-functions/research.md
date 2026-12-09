# Research: std-core-functions

## Summary

調査対象は `spec/std-core-functions` の HEAD `7f1b651b2af8b2950990c2b11bf6588732e5094d`。コードはこのチェックアウトを読み、プローブは既存の `target/debug/cytlusc.exe`（SHA-256 `256a3e09e91237b70e53a4efa4adb74b3e287f8bf6f84f7bf151829f1ea1f890`）で実行した。バイナリの出所はこのハッシュで識別する。コード索引の照会は承認ポリシーで拒否されたため、ローダー・型検査・到達可能性はソースを直接確認した。

## Research Log

### 同梱モジュールと名前解決

- `src/modules.rs` の `STANDARD_MODULE` は `pub enum Option<T> { None, Some(T) }` と `pub enum Result<T, E> { Ok(T), Err(E) }` を含むソース文字列。`BundledStd` を `<cytlus:std>` として読み込む。同梱 `bytes` は `include_str!("stdlib/bytes.cyt")` で実行ファイルに取り込まれ、Cytlus で書かれた `find` が `std.Option<i64>` を返す。`std.unwrap_or` は未提供で、既存ガイドの `unwrap_or` は利用者が定義する例である。 [ローダー](../../../src/modules.rs)・[bytes](../../../src/stdlib/bytes.cyt)・[汎用関数の利用ガイド](../../../docs/GENERIC_FUNCTIONS.md)
- ローダーは root ファイルと同じディレクトリの完全一致する `std.cyt` を優先し、無ければ同梱版を選ぶ。`std` のモジュール名と `min` などのメンバー名は別に解決される。`std` という名前のローカル変数は、どちらの版でも `import std;` との衝突で拒否された。利用者側の `min` や `max` はその制約の対象にならない。 [標準OptionとResult](../../../docs/LANGUAGE_SPEC.md#標準optionとresult)・[型検査](../../../src/semantic/typing.rs)・[名前の衝突検査](../../../src/semantic/scopes.rs)

### 署名と境界条件

| 関数 | 既存機能で確認したことと要件での選択 |
| --- | --- |
| `min`、`max` | `Copy + Ord` で値を返す分岐に既存の `<` を使える。符号付きと符号なしの整数、`f64`、外側の汎用関数からの `::<T>` の転送を実行した。比較が false の場合は第1引数を返すので、等値と NaN の場合も結果を定義できる。 |
| `clamp` | 逆順の境界では `lo` を返す。たとえば `clamp::<i32>(0, 7, 2)` と `clamp::<i32>(20, 7, 2)` はどちらも7を返した。順序が逆の入力も比較と返却だけで処理できるため、trap、呼び出し側の事前条件、ランタイムの追加が不要になる。`Ord` は既存の浮動小数点比較も許すため、NaN を含む場合も比較順で結果が決まる。 |
| `swap` | 無境界の `T` で参照先全体を読み書きすると、move 値の取り出しと置換の両方が拒否される。`T: Copy` にすると `i32` と copy 型の `Cell<i32>` の交換を実行できた。`#[move]` 型と同一場所を2回渡す呼び出しは、それぞれ既存の境界検査と参照の重なり検査で拒否された。 |
| `is_some`、`is_none` | `&Option<T>` に対して `Option::Some(_)` と `Option::None()` を観察 match できる。ペイロードの取り出しが不要なので、`Copy` の境界を付けずに両方の状態を判定できる。判定後の `Option<#[move] 型>` を変換に渡せた。 |
| `is_ok`、`is_err` | `&Result<T, E>` の `Ok(_)` と `Err(_)` も同じ観察 match で判定できる。`T` と `E` の両方が move 型の例で、判定した後に成功値を `ok` に渡し、失敗値を所有 match できた。 |
| `unwrap_or` | `Option<T>` を値で受け、所有 match で `Some` のペイロードか `None` のときの既定値を返す。型 `T` への操作は値の受け渡しだけで、move 型でも両分岐を使えた。既定値の式は通常の関数引数として評価される。 |
| `ok_or` | 不在に呼び出し側のエラーを付け、`Option<T>` から `Result<T, E>` に変換する。所有 match と `Result::<T, E>::Ok`・`Err` の構築で両分岐を表現できる。`T` と `E` とも無境界のまま move 型を渡せた。 |
| `ok` | 成功値だけが必要な場合に `Result<T, E>` から `Option<T>` に変換する。既存の所有 match と `Option::<T>::Some`・`None` の構築で実現できる。`ok_or` が補うエラー情報を捨てる別方向の操作なので、両方を含める。 |

組み込み `Ord` の対象は8つの固定幅整数と `f32`・`f64` で、浮動小数点に全順序は導入しない。比較の確認では、NaN、無限大とゼロを扱った。ゼロの符号自体は実行時の比較で区別していない。 [組み込み境界の要件](../builtin-bounds/requirements.md)・[具体型の判定](../../../src/semantic/typing.rs)

次の拒否試験では CLI が1で終了した。`reject_without_copy.cyt` では表の2種類の診断がそれぞれ2回出た。

| 入力 | 診断 |
| --- | --- |
| `reject_without_copy.cyt` | `cannot move a value through a reference parameter`、`cannot replace a move value through a reference parameter` |
| `reject_move_swap.cyt` | `` `Ticket` does not satisfy built-in bound `Copy` `` |
| `reject_overlap.cyt` | `overlapping reference arguments are not allowed when either is mutable` |
| `reject_ord.cyt` | `` `bool` does not satisfy built-in bound `Ord` `` |
| `reject_inference.cyt` | `generic function requires explicit type arguments` |

### 導入例の実行確認

`target/probe/sc/demo/main.cyt` は要件書の導入例と同じソース。候補の11関数と `Option`・`Result` の宣言を同じディレクトリの `std.cyt` に置いた。既存のモジュール探索でこのファイルを選ぶため、例の呼び出し構文も関数本体も通常の Cytlus として検証できる。同じ例を `std.cyt` の無い `target/probe/sc/baseline/` で変換すると、両プロファイルで `swap`、`clamp`、`unwrap_or` の `undefined function` が出て CLI は1で終了した。

```powershell
cmd /d /c "target\debug\cytlusc.exe target/probe/sc/demo/main.cyt > target/probe/sc/demo/intro.c"
C:/msys64/ucrt64/bin/gcc.exe -std=c11 -Wall -Wextra -Werror -pedantic-errors target/probe/sc/demo/intro.c -o target/probe/sc/demo/intro.exe
./target/probe/sc/demo/intro.exe
$LASTEXITCODE
```

`/c/msys64/ucrt64/bin/gcc`（GCC 16.2.0）で C コンパイルは0、プログラムは42で終了した。`target/probe/sc/run.py` でも同じ導入例、`operators.cyt`、`payloads.cyt` を hosted と freestanding で各1回実行した。GCC の `-std=c11 -O2 -Wall -Wextra -Werror -pedantic-errors` で6件とも警告なしでコンパイルでき、終了値はすべて42だった。freestanding では `-ffreestanding -fno-builtin` で生成Cを個別にオブジェクト化した。Windows の起動処理を持つ実行用 harness と分けるため、そのコンパイル時だけ生成Cの `main` をマクロで改名した。3つの生成Cオブジェクトは `nm -u` で未定義シンボルが0件だった。実装後は同梱版で統合検証し、要件7のコンパイラ・規格・最適化の組み合わせを確認する。 [要件書](requirements.md#introduction)・[freestanding 出力](../../../docs/LANGUAGE_SPEC.md#freestanding向けの出力)

### 到達可能性と互換性

- `KeepSet::compute` は root の通常の関数定義と export を起点に直接呼び出しを追う。公開されているだけの import 先の関数や汎用関数の実体化は起点にならない。候補版では hosted と freestanding とも、導入例の `swap`・`clamp`・`unwrap_or` の実体化だけが出力された。`unreachable.cyt` が読み込む `proxy.cyt` の公開関数内の `std.min` は、宣言も定義も生成されなかった。`reachable.cyt` でその公開関数を呼ぶと、`std.min` の実体化が1件出力された。 [到達可能性の実装](../../../src/reachability.rs)
- `compat.cyt` は `std.Option` に加えて、利用者側の関数 `min`、変数 `max`、汎用関数 `identity` を使う。現行の同梱版と候補のローカル版で生成Cはバイト一致した。未定義の `missing()` と無修飾の `min(1, 2)` の診断も、入力パスをそろえるとバイト一致した。いずれも両プロファイルで確認した。
- `import std; fn main() { std.min; }` は両版で拒否される。現行の同梱版の診断は `` undefined name `min` in module `std` ``、候補版は `` `min` is a function, not a value `` だった。追加名を `std` のメンバーとして明示的に参照する古い不正コードには、呼び出しを伴わない場合も通常の関数の診断が出る。要件7はこの場合の名前解決を明記している。 [型検査](../../../src/semantic/typing.rs)
- `std.cyt` によるプローブは関数の実現性と既存の出力規則を確かめるためのもの。同梱 `std` 固有の型識別を使う `?`、`errdefer`、`checked_*`、イテレータや既存の `bytes` を含む回帰検証は、同梱版に追加してから実施する。
