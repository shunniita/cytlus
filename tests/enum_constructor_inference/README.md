# 列挙型の構築子の固定比較と実行試験

## 固定比較

`compat.py` は、配列の繰り返しリテラルを完了した版（`7fab6b8`）と比較する。期待値を書き出す機能は持たない。Windows と WSL Ubuntu でそれぞれ実行する。

```powershell
python3 tests/enum_constructor_inference/compat.py <compiler> --through 1.2 --scratch <新しい作業フォルダー>
python3 tests/enum_constructor_inference/compat.py --self-test --scratch <別の新しい作業フォルダー>
```

作業先は未作成のパスを指定する。比較の処理と既存の6群のデータは `tests/array_repeat/compat.py` のものを使う。

| 群 | hosted / freestanding の観測数 |
|---|---:|
| 既存の6群 | 22,482 |
| `constructor`（今回加えた62入力） | 124 |
| 合計 | 22,606 |

全観測で終了値・標準出力・診断・ヘッダーの有無と全バイトを照合し、除外はない。

| `--through` | 変更を許す観測 | 変更後の判定 |
|---|---|---|
| `1.2` | なし | 全観測の完全一致 |
| `2.2` | 型引数を省略した `Maybe::Some(1)` を含む3入力×2プロファイル | 開始版の診断の文言だけを、`compat.py` の `NEW` に置き換えた全バイトと一致 |

試験が実行時に組み立てる入力は含まない。それらは既存の Rust 試験が期待値を持つ。

## 生成 C の実行試験

`tests/enum_constructor_inference.rs` は、組ごとの入力を CLI とライブラリの両方で C にし、1バイトまで同じことを確かめてから、固定した期待値で実行する。入口は `tests/owned_array/harness.rs`、実行器は `tests/owned_array/runtime.py`、共通の C は `tests/owned_array/common/` を使う。組に `lib.cyt` を置くと、`import lib;` で読み込める。

`matrix.py` は、この試験を1回実行して残した C を、指定した全構成でもう一度実行する。

```powershell
$env:CYTLUS_ENUM_CONSTRUCTOR_INFERENCE_RUN_ROOT = "<新しい作業フォルダー>"
cargo test --locked --test enum_constructor_inference
python3 tests/enum_constructor_inference/matrix.py --generated <その作業フォルダー> --output <別の新しい作業フォルダー> --cc "gcc -std=c99 -O2 -fstrict-aliasing" --cc "clang -std=c23 -O0"
```

| 組 | 確かめること |
|---|---|
| `explicit` | 型引数を明示した構築子の結果。構築子は、すべて期待型のある位置に置く。省略した場合の生成 C を比べる基準になる |
| `omitted` | 型引数を書かずに書いたプログラムの結果。推論の後に型が決まる実引数、入れ子、評価の順序、停止を含む |

組の `expectations.json` は言語仕様から手で求めた。変えたときは、`runtime.py` に固定したハッシュも更新する。
