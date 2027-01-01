# C互換構造体のスライスの試験

## 固定比較

`compat.py` は、v0.5.0（`ab40c3a`）の公開配布物と比較する。期待値を書き出す機能は持たない。Windows と WSL Ubuntu でそれぞれ実行する。

```powershell
python3 tests/repr_c_slices/compat.py <compiler> --through 2.1 --scratch <新しい作業フォルダー>
python3 tests/repr_c_slices/compat.py --self-test --scratch <別の新しい作業フォルダー>
```

`tests/export_buffers/compat.py` の22,816観測を最終段階の期待値で引き継ぎ、62入力・124観測（`struct`）を加えて、22,940観測とする。前の比較が宣言だけを固定していた10観測は、全バイトで固定し直した。

変更を許すのは、`CHANGED` にある12入力（24観測）だけである。拒否を続ける入力は診断の全バイトを、受理する入力は宣言を照合する。受理した後の動作は、実行試験で確かめる。

## 実行試験

`tests/repr_c_slices.rs` は、組ごとの `entry.cyt` を生成 C とヘッダーにする。`runtime.py` は `tests/export_buffers/runtime.py` を再利用し、生成ヘッダーを最初に取り込む C の呼び出し側（`caller.c`）を、生成 C とは別にコンパイルしてリンクする。期待値は手で求め、ハッシュで固定する。

| 組 | 確かめること |
|---|---|
| `state` | C が保持する配列を複数回の呼び出しで更新する例と、固定長配列を外部 C 関数へ貸す例 |
| `borrow` | C から借りたスライス。長さ0と NULL、要素とフィールドの更新、状態の保持、外部 C 関数への貸し直し、初期化していない配列、停止 |
| `lend` | 外部 C 関数へ貸すスライス。固定長配列と所有配列の全体・部分範囲・空の範囲、C の書き込み、評価の順序、長さの型のあふれ |
| `minimal` | 本体に停止する処理がない関数。`returning.py` は、停止処理から戻っても続きを実行しないことを確かめる |

診断、宣言の統合、生成 C とヘッダーの宣言は、`tests/repr_c_slices.rs` が手で書いた期待値と照合する。`generated/fields.c` は、`fields.cyt` の入口と本体の生成 C の全文である。ソースに書いた以外の読み取りやコピーがないことを、目で確かめてから固定した。生成 C の形を変えたときは、同じ確認をしてから更新する。

`matrix.py` は、この試験を1回実行して残した C とヘッダーを、指定した全構成でもう一度実行する。

```powershell
$env:CYTLUS_REPR_C_SLICES_RUN_ROOT = "<新しい作業フォルダー>"
cargo test --locked --test repr_c_slices
python3 tests/repr_c_slices/matrix.py --generated <その作業フォルダー> --output <別の新しい作業フォルダー> --cc "gcc -std=c99 -O2 -fstrict-aliasing" --cc "clang -std=c23 -O0"
```
