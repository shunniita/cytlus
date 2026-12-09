# 開始版の比較材料

基準は `713e880013258931a2c7fdb2bd6ed3847e8ff638`。同じソースからビルドしたCLIのSHA-256は `47dbcb485f1340a0a67035237f5745e0b915f5639f8bff69c3e37f44b7087993`。作業ツリー内の `target/option-spec/baseline.json` に実行引数・終了値・出力ハッシュ、同じディレクトリの `*.stdout` と `*.stderr` に完全な出力を保存した。

| 入力 | hosted・freestandingの開始版 |
|---|---|
| Optionから別の成功型のOptionへ伝播 | 各終了1、疑問符でResult入力を要求、C出力0バイト |
| 汎用Resultの伝播とerrdefer | 各終了0、C出力あり |
| `tests/postfix_propagation/postfix-valid.cyt` | 各終了0、C出力あり |
| `tests/postfix_propagation/type-error.cyt` | 各終了1、診断あり |
| `tests/postfix_propagation/question-text.cyt` | 各終了0、C出力あり |

開始版の実行は `tests/postfix_propagation/task6_1/run.py` で明示matchと後置Result、後始末・書込みの期待値をGCC・Clangの両プロファイルで照合し80観測成功。検証用作業ツリーのログは `target/test-logs/postfix-propagation/task6-1/20261128T125443961856Z`。

互換性は従来の `tests/postfix_propagation/compat.py` の `stage` で両コンパイラに同じ入力を用意し、既存の `observe` で各プロファイルの終了値・標準出力・標準エラーを比較する。既存Resultの正常例は生成Cのバイト列も比較する。非対応オペランドの型名を列挙する診断だけは新しい文言を別に検査する。

## 実装後の検証

実装は `02648dd`、公開例と比較器は `42b781f`。実測したWindows用CLIのSHA-256は `48686cbe2900e8631ca91c61b6f255079c12bb6ed58629af3c3434bd0da2928d`。要件・設計・タスクの記録ハッシュを本文から再計算して一致を確認した。

| 要件 | 検証 |
|---|---|
| 1.1、2.1、2.2 | `tests/postfix_option_propagation.rs` で成功型が異なるOption、入れ子、型仮引数、未使用ジェネリック、無名関数、類似型・ローカルstd、異なる組合せの診断位置を照合 |
| 1.2、1.3、2.3、3.2 | `tests/postfix_propagation/option/flow.cyt` の8入力をGCC・Clangの両プロファイルで実行。入力の一度評価、Noneになる内外の位置、飛ばす兄弟式・代入、deferの値と順序、短絡・繰返し・オペランド停止を固定期待値と照合 |
| 1.4、3.3 | 開始版と508組比較。受理470組・拒否36組で終了値・生成C・診断が全バイト一致、残る2組は非対応オペランドの診断にOptionを加えた部分だけが変化。Resultの基準例・後置式・複合境界も80観測成功 |
| 2.3、2.4、3.1 | 公開試験と `src/validated/postfix_propagation_tests.rs` でResult専用errdefer、後始末内禁止、無名関数の独立性、移動済み・部分move・defer保護・借用競合を確認 |
| 3.3 | ガイドから掲載例を抽出し、両プロファイルの受理・拒否と実行を計28観測。Optionの `Some(3)`・`Some(0)`・`None()` の12実行を含む |

### 再現とログ

- `python -B tests/postfix_propagation/task6_1/run.py target/debug/cytlusc.exe` は終了0、112観測。完全ログは `target/test-logs/postfix-propagation/task6-1/20261128T131122186915Z/`。
- `python -B tests/postfix_propagation/docs.py target/debug/cytlusc.exe` は終了0、28観測。完全ログは `target/test-logs/postfix-propagation/docs/20261128T131127216985Z/`。
- `python -B tests/postfix_propagation/compat.py <開始版CLI> target/debug/cytlusc.exe --postfix-stage option` は終了0。完全ログは `target/test-logs/postfix-propagation/task-1/20261128T131332173458Z/`。
- 受理境界の追加試験は変更前に4失敗（終了101）、実装後の公開試験は新規5件・既存14件成功。`cargo test --lib propagation` は29件成功。ログは `target/option-task12-*.log`。
- `cccc 1.8.0` は変更Rust 10ファイル・1231関数、Python 3ファイル・12関数を解析し、各群で終了0・解析エラー0。型検査 `type_propagation` の認知/循環複雑度は4/5から7/9、C生成 `evaluate_propagation_input` は0/1から1/3。入力・出力に対応する型の組合せとNoneの引数なし構築を追加した。
- 作成者とは別のレビュアーが型検査・C生成・ガイドと公開試験を各APPROVEDと判定した。実行試験とガイドの入力・CLIのハッシュ、合計246回のコマンド終了値を独立に照合した。

### 標準検証

`pwsh -NoProfile -File tests/run_compact.ps1` を一度通して実行し、全15群が終了0、失敗・無視・スキップ0だった。対象コードは `02648dd` と同じ。ログは `target/test-logs/20261128T131028639Z-f31b552510fa466796ba8c7e6392f09f/`、全体の標準出力・標準エラー・終了値は `target/option-spec/standard.{stdout.log,stderr.log,exit}` に保存した。

| グループ | 成功 |
|---|---|
| Rust / snapshot / 算術 | 2321 / 124 / 9564 |
| GCC / Clang、通常 / O2 | 各124 |
| GCC / Clang、C23 | 各1 |
| contract / order-contract / order | 1 / 142 / 4 |
| float / float-release / hosted-entry | 18 / 55 / 58 |

互換性比較器で標準出力1件を意図的に変えた負対照は `examples/array_test.cyt: stdout differs` で終了1。実入力・実装の変更は不要だった。

## 機能全体の判定

`FEATURE_GO`（ローカル）。Task 2.3の独立レビューでも508組の比較、負対照、標準検証15群・実行112観測・ガイド28観測のログと対象版を照合し、判定はAPPROVEDだった。5作業を完了し、11項目すべてに上記の証拠がある。タスクの完了印を正規化して再計算した仕様ハッシュも記録どおりである。

後置式の初版は、標準Resultでは同じエラー値、標準Optionでは返却先の型のNoneを同じ関数から返す。正式な仕様承認と公開は保留中である。
