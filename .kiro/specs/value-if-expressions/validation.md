# 値を返すifの統合検証

**FEATURE_GO（ローカル）**。独立レビューで24要件と8タスクの証拠を照合した。追加の評価順行列では、16構成それぞれで138観測、計2,208観測がすべて成功した。

検証対象は `796157e`。コンパイラの実装は `e1b4c3d`、公開ガイドは `167a36a`。検証したCLIのSHA-256は `edf3c69f8871c8b90eccaa98598444d6f595c02652a7e87c6a9971450b811ae9` である。

## 要件と観測

| 要件 | 確認した動作と根拠 |
|---|---|
| 1.1、1.2、1.3 | `src/parser/value_if_tests.rs` で条件、else if、入れ子の式・束縛、空枝・文列・欠落elseの診断位置を確認。公開ガイドの文列はセミコロンで診断される。 |
| 1.4、1.5 | 無名関数の本体内の文・明示returnを受理。`bindings.cyt` で無名関数だけから早期返却する。従来の文if・式matchを使うTask 1.1の対照例は両プロファイルで生成Cが開始版と一致。 |
| 2.1、2.2、2.3 | `pure.cyt` の連続した同名束縛は外側の値を初期値で読み、副作用を順に一度ずつ記録する。`callable.cyt` で作成時の捕捉先を区別。反対の枝の名前はガイドの正確な使用位置で拒否。 |
| 2.4、2.5 | `src/semantic/value_if_tests.rs` で初期値の独立推論、本体への期待型、Unit・不可変性・関数値とスライスの位置制限、スコープ終了を検査。不完全な局所束縛は構文試験とCLIで位置を確認。 |
| 3.1、3.2 | 両枝に期待型を渡し、一致を要求する。型注釈なしの `1u8` と `2` は、掲載例の第2枝で型不一致。条件が定数でも両枝を検査。 |
| 3.3、3.4 | `aggregates.cyt` はタプル・enum・固定長配列・汎用関数のstrと浮動小数の実体を使用。`bindings.cyt` はmove構造体を選択。`value_if_evaluation_tests.rs` と `pure.cyt` でUnit、値の破棄、親子の結果領域の共有を確認。 |
| 3.5、3.6 | `tests/value_if_expressions.rs` で両枝の排他的なmove、合流後の再使用、部分move、defer保護と外側の借用競合を検査。値ifの結果は代入先・借用元にできない。合法な借用とスライスの添字は `access.cyt` で実行。 |
| 4.1、4.2 | `order.cyt` と `pure.cyt` の固定トレースで条件・枝、先行する実引数と代入先、選ばれない短絡右辺、ループ条件の再評価を照合。後置演算子がない関数にも適用。 |
| 4.3、4.4 | ResultのErrで未完の代入を飛ばし、元の配列要素をdeferが読む。OptionのNoneでは現在の無名関数を抜ける。外部の非復帰呼び出しは終了44、選んだ枝でのゼロ除算はhosted終了43・freestanding終了42で、停止後の出力がない。`cleanup.cyt` はdefer・errdeferに含まれる値ifを退出時に評価。 |
| 4.5 | 未選択枝・未使用汎用宣言・具体化の名前・型・所有権、無名関数自身の本体IDを意味検査と公開CLIで確認。 |
| 5.1、5.2、5.3 | GCC・Clangで標準C99を実行。関数内の型付き領域とブロック局所のconst宣言で結果を受け渡す。既存入力・ガイドの結果は以下の通り。 |

## 再現コマンド

- `pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23` は終了0。GCC・Clangの各規格でO0・O2の全16構成が成功し、失敗・スキップは0。各構成の入力、結果、コマンドは `target/test-logs/evaluation-order/matrix-20261128T150547952Z-19864/` に保存した。
- `pwsh -NoProfile -File tests/run_compact.ps1` は15群すべて終了0、失敗・スキップ0。Rust 2354、snapshot 124、算術9564、GCC・Clangの通常とO2は各124、C23は各1、contract 1、order-contract 142、order 4、float 18、float-release 55、hosted-entry 58。完全ログは `target/test-logs/20261128T144541566Z-a28a092efee94bbbb953d454c26824a6/`。標準検証の開始後に追加したガイド、Pythonの比較器、専用入力は下記の専用コマンドで最終版を検証した。
- `python -B tests/value_if_expressions/run.py target/debug/cytlusc.exe` は終了0。両プロファイル・両Cコンパイラで124実行、ガイドの位置付き拒否6件。入力のハッシュ、コマンド、標準出力・標準エラー・終了値は `target/test-logs/value-if-expressions/20261128T150032910555Z/`。期待する出力に1バイト加える `--negative-control stdout` は差を検出して終了1。
- `python -B tests/postfix_propagation/compat.py <開始版CLI> target/debug/cytlusc.exe --postfix-stage stable` は終了0。開始版CLIは [Task 1.1](verification/baseline.md) と同一。凍結した292ファイル・254入力を使い、受理470組と拒否38組の全508組で終了状態・標準出力・標準エラーがバイト一致した。除外0件。完全ログは `target/test-logs/postfix-propagation/task-1/20261128T145902151417Z/`。比較結果のstdoutを変える負対照は `examples/array_test.cyt|hosted` で終了1。

従来の値if拒否から、値を決める1式と不変の局所束縛を扱う仕様に更新した。比較用の新構文2入力は両プロファイルで意図どおり受理された。型・所有権・評価計画・C生成・ガイドの各段階の検証記録は [verification](verification/) にある。要件・設計・タスクの承認は仮承認で、具体記法を含め人間による正式確認は保留中である。

行列の完了後、構文テストの「値ifは未対応」という旧コメントを削除した。`cargo test --lib an_if_in_a_value_position_parses_as_a_cast_free_expression` は1件成功し、`cargo fmt --check` は終了0。`src/parser.rs` の認知的複雑度の合計は前後とも378、循環的複雑度の合計は542で、185関数を解析できた。
