# ジェネリックなスライスの固定比較と実行試験

## 固定比較

`compat.py` は実装前の開始版 `1860f99` と比較する。期待値を書き出す機能は持たない。Windows と WSL Ubuntu でそれぞれ実行する。

```powershell
python3 tests/generic_slices/compat.py <compiler> --through 1.2 --scratch <新しい作業フォルダー>
python3 tests/generic_slices/compat.py --self-test --scratch <別の新しい作業フォルダー>
```

作業先は未作成のパスを指定する。比較と実行の処理は `tests/owned_array/compat.py` と `tests/owned_string/compat.py` を再利用し、既存4群のデータは変更しない。

| 群 | 入力数 | hosted / freestanding の観測数 |
|---|---:|---:|
| 既存の4群（`frozen`・`allocator`・`owned`・`array`） | 10,879 | 21,758 |
| `slices`（今回） | 289 | 578 |
| 合計 | 11,168 | 22,336 |

全観測で終了値・標準出力・診断・ヘッダーの有無と全バイトを照合し、除外はない。所有配列の公開で変わった6観測は、開始版の全バイトを `overrides` に持つ。追加した289入力は、所有配列の比較を固定した後に加わった286入力と、変更後の判定に使う3入力である。採取元は `start.json.gz` の `origins` にある。

試験が実行時に組み立てる入力は含まない。それらは既存の Rust 試験が期待値を持つ。

### 変更を許す段階

| `--through` | 変更を許す記録 | 変更後の判定 |
|---|---|---|
| `1.2` | なし | 全記録の完全一致 |
| `2.2` | スライスを走査する3入力×2プロファイル | `slice_foreach.cyt` は、走査を除いた入力の開始版の出力と全バイト一致。残る2入力は拒否のままで、開始版の診断からスライスの1件だけを除いた全バイトと一致 |
| `3.1` | さらに、依存する要素型を宣言する8入力×2プロファイル | 未使用の宣言7入力は、未使用の汎用関数だけを持つ入力の開始版の出力と全バイト一致。`generic.cyt` は生成 C を実行して要素数2を確かめ、公開ヘッダーは同じ署名の入力から開始版で得たものと全バイト一致 |

2.1 までは `--through 1.2`、2.2 と 2.3 は `--through 2.2`、3.1 以降は `--through 3.1` を使う。一覧にない入力の差は失敗とする。測定結果から期待値や段階を書き換えない。

## 文書の例

`docs.py` は、言語仕様の `<!-- generic-slice-example: 名前 -->` を付けた例を実行する。期待する終了コードは検査側の表に持ち、拒否例は診断の全文を比べる。この仕様より前の制限を書いた文が残っていないことも確かめる。所有配列も使う例は `tests/owned_array/docs.py` が実行する。

## 生成 C の実行試験

`tests/generic_slices.rs` は、組ごとの入力を CLI とライブラリの両方で C にし、1バイトまで同じことを確かめてから、固定した期待値で実行する。入口は `tests/owned_array/harness.rs`、実行器は `tests/owned_array/runtime.py`、共通の C は `tests/owned_array/common/` を使う。

`matrix.py` は、この試験を1回実行して残した C を、指定した全構成でもう一度実行する。

```powershell
$env:CYTLUS_GENERIC_SLICES_RUN_ROOT = "<新しい作業フォルダー>"
cargo test --locked --test generic_slices
python3 tests/generic_slices/matrix.py --generated <その作業フォルダー> --output <別の新しい作業フォルダー> --cc "gcc -std=c99 -O2 -fstrict-aliasing" --cc "clang -std=c23 -O0"
```

| 組 | 確かめること |
|---|---|
| `concrete` | 具体的なスライスの添字での読み書き、範囲、空の範囲での停止 |
| `foreach` | スライスの走査の順序と後始末が固定長配列の走査と一致すること、要素の種類、空の範囲、入れ子、走査中の停止 |
| `generic` | 汎用関数と、要素型を書いた関数の結果・評価順・停止が一致すること、要素の種類、所有配列・`alloc.Block`・文字列のバイト列とその範囲、ヒープの確保回数 |
