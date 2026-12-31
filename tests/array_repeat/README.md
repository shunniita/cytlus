# 配列の繰り返しリテラルの固定比較と実行試験

## 固定比較

`compat.py` は公開版 v0.4.0（`f064fe5`）と比較する。期待値を書き出す機能は持たない。Windows と WSL Ubuntu でそれぞれ実行する。

```powershell
python3 tests/array_repeat/compat.py <compiler> --scratch <新しい作業フォルダー>
python3 tests/array_repeat/compat.py --self-test --scratch <別の新しい作業フォルダー>
```

作業先は未作成のパスを指定する。比較の処理と既存の5群のデータは `tests/generic_slices/compat.py` のものを使う。

| 群 | hosted / freestanding の観測数 |
|---|---:|
| 既存の5群 | 22,336 |
| `repeat`（今回加えた73入力） | 146 |
| 合計 | 22,482 |

全観測で終了値・標準出力・診断・ヘッダーの有無と全バイトを照合する。新しい構文を含む入力はないので、変更を許す観測はない。ジェネリックなスライスの公開で変わった22観測は、開始版の全バイトを `overrides` に持つ。

試験が実行時に組み立てる入力は含まない。それらは既存の Rust 試験が期待値を持つ。

## 文書の例

`docs.py` は、言語仕様の `<!-- array-repeat-example: 名前 -->` を付けた例を実行する。期待する終了コードは検査側の表に持ち、拒否例は診断の全文を比べる。

## 生成 C の実行試験

`tests/array_repeat.rs` は、組ごとの入力を CLI とライブラリの両方で C にし、1バイトまで同じことを確かめてから、固定した期待値で実行する。入口は `tests/owned_array/harness.rs`、実行器は `tests/owned_array/runtime.py`、共通の C は `tests/owned_array/common/` を使う。

`matrix.py` は、この試験を1回実行して残した C を、指定した全構成でもう一度実行する。

```powershell
$env:CYTLUS_ARRAY_REPEAT_RUN_ROOT = "<新しい作業フォルダー>"
cargo test --locked --test array_repeat
python3 tests/array_repeat/matrix.py --generated <その作業フォルダー> --output <別の新しい作業フォルダー> --cc "gcc -std=c99 -O2 -fstrict-aliasing" --cc "clang -std=c23 -O0"
```

| 組 | 確かめること |
|---|---|
| `listed` | 列挙リテラルの評価順序、入れ子、`?` による早期返却、代入先の範囲外での停止。ほかの組の順序の基準になる |
| `zero` | 初期化子だけでゼロにする場合に、すべての位置で全要素がゼロになること |
| `declared` | `let` で宣言した変数を埋める場合の、値の評価が1回であること、名前の衝突、`-0.0` の符号、停止と早期返却 |
| `temporary` | そのほかの位置で、入れ子を含む全要素の値と、値・実引数・代入先の評価順序 |

組の `expectations.json` は言語仕様から手で求めた。変えたときは、`runtime.py` に固定したハッシュも更新する。
