# 値ifの開始版と実行期待値

基準CLIのソースはローカル統合 `743e9a3`（Option実装 `02648dd` と同一）。CLIのSHA-256は `48686cbe2900e8631ca91c61b6f255079c12bb6ed58629af3c3434bd0da2928d`。以降はこのコンパイラに同じ入力を渡して生成Cと診断を比較できる。

| 入力 | hosted・freestandingでの開始版の結果 |
|---|---|
| `direct.cyt` | 値位置に単一式の枝を持つif。両方とも終了1、C出力0バイト |
| `let-in.cyt` | 局所束縛の初期値にOptionの伝播を含む。両方とも終了1、C出力0バイト |
| `reference.cyt` | 通常の文if、汎用関数、式match、for-each、`in` という関数・フィールドを組み合わせた等価な処理。両方とも終了0、生成Cあり |

`reference.cyt` は `tests/postfix_propagation/task5_1/harness.c` でGCC・Clangと結合し、`cases.json` の3入力を各プロファイルで実行した。12ケースで固定期待値と標準出力・終了値が一致した。正常な真の枝、偽の枝、初期値でNoneを返した場合を区別し、通常のdeferの順序も確認できる。

コンパイル時の生出力、CLIのSHA-256、実行コマンド・結果は値ifの作業ツリーの `target/if-spec/baseline/` に保存した。CLIで使った入力のパスは同ディレクトリの `reference.cyt`、`let-in.cyt`、`direct.cyt`。本ディレクトリにはそれと同じバイト列を収録している。
