# Cから呼ばれる関数のスライスと参照の固定比較と実行試験

## 固定比較

`compat.py` は、構築子の型引数の省略を完了した版（`d130da0`）と比較する。期待値を書き出す機能は持たない。Windows と WSL Ubuntu でそれぞれ実行する。

```powershell
python3 tests/export_buffers/compat.py <compiler> --through 1.2 --scratch <新しい作業フォルダー>
python3 tests/export_buffers/compat.py --self-test --scratch <別の新しい作業フォルダー>
```

| 群 | hosted / freestanding の観測数 |
|---|---:|
| 既存の7群 | 22,606 |
| `export`（今回加えた105入力） | 210 |
| 合計 | 22,816 |

全観測で終了値・標準出力・診断・ヘッダーの有無と全バイトを照合し、除外はない。変更を許すのは、`compat.py` の `CHANGED` にある15入力（30観測）だけである。`--through` で段階を選ぶと、その段階の診断と全バイトを比べる。受理した後の入力では、ヘッダーの宣言と、生成 C に公開関数の定義が1つあることを確かめる。動作は実行試験で確かめる。

## C から呼ぶ実行試験

`tests/export_buffers.rs` は、組ごとの `entry.cyt` を生成 C とヘッダーにする。`runtime.py` は、生成ヘッダーを最初に取り込む C の呼び出し側（`caller.c`）を、生成 C とは別にコンパイルしてリンクし、固定した期待値で実行する。入口は `tests/owned_array/harness.rs`、実行器は `tests/owned_array/runtime.py`、共通の C は `tests/owned_array/common/driver.c` を使う。

警告はエラーにする。GCC の構成に限り、`-Wtype-limits` を外す。C の整数型を変換する既存の補助関数が、型によっては必ず偽になる比較を含むためである。

`matrix.py` は、この試験を1回実行して残した C とヘッダーを、指定した全構成でもう一度実行する。

```powershell
$env:CYTLUS_EXPORT_BUFFERS_RUN_ROOT = "<新しい作業フォルダー>"
cargo test --locked --test export_buffers
python3 tests/export_buffers/matrix.py --generated <その作業フォルダー> --output <別の新しい作業フォルダー> --cc "gcc -std=c99 -O2 -fstrict-aliasing" --cc "clang -std=c23 -O0"
```

| 組 | 確かめること |
|---|---|
| `values` | 値渡しだけの公開関数。固定幅整数、C の整数型、`bool`、`#[repr(C)]` 構造体と、停止 |
| `minimal` | 本体に停止する処理がない関数。停止の入口は、C からの入口だけが使う |
| `slices` | スライスの動作。同じ領域が届くこと、長さ0と NULL、書き込み、2つのスライス、再帰、Cytlus からの呼び出し、名前の衝突、停止 |
| `types` | 要素の型9種×可変性2種、長さの型20種、参照先の整数20種。長さの型ごとに、正常な値と、停止する値を渡す |
| `references` | 整数、構造体、不透明型への参照。書き込み、外部 C 関数への再借用、初期化していない出力先、停止の順序 |
| `handles` | 不透明型のタグと、利用者のライブラリの `typedef` を、両方の順序で一緒に取り込めること |

構造体のない組では、生成 C に生成ヘッダーを先に取り込ませ、宣言と定義の不一致を C コンパイラに調べさせる。組に `before_header.c` を置くと、そのヘッダーより前に入る。

組の `expectations.json` は手で求めた。変えたときは、`runtime.py` に固定したハッシュも更新する。
