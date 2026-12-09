# 外部C参照の検証記録

**FEATURE_GO（ローカル）**。実装と掲載例の独立レビューを終え、統合レビューで対象版 `1462ca1` の16要件・7作業を確認した。ユーザーが確認した読み取り・書き戻しの両用途を含む。仕様各文書の人間による正式確認と公開は保留中である。

## 1.1 開始版

実装前のコンパイラは `b71f25b` と同じソースで検証済みの `edf3c69f8871c8b90eccaa98598444d6f595c02652a7e87c6a9971450b811ae9`。凍結した実行ファイルを `../value-if-runtime/candidates/<SHA-256>/cytlusc.exe` に保持した。

hostedとfreestandingで `read-c.cyt`、`write-c.cyt` は終了1、C出力0バイトで、どちらも宣言の参照に `references cannot be used at the external C boundary` と診断した。同じ読み書きを通常のCytlus関数に渡す例と、値渡しの外部C宣言は両プロファイルで終了0。すでにC99でリンクしたC中継関数の実行ファイル4本も再実行し、すべて終了12。コンパイル・リンクの元のコマンドは `../ffi-ref-discovery/adapter-results.json` に保存してある。

12コマンドの実行記録、9入力のSHA-256、CLIの標準出力・標準エラーは `target/extern-ref-baseline/` に保存した。既存入力の最終比較には `tests/postfix_propagation/compat.py <凍結版> <実装版> --postfix-stage stable` を用いる。新たに許す入力は同じファイルを新旧双方でコンパイルして個別に照合する。

## 1.2 宣言とモジュール

外部関数の仮引数では、無修飾・型引数なしの固定幅整数への読み取り専用参照と可変参照を受理した。新規8テストは変更前に6失敗（終了101）、変更後に全件成功。関連する4つのRust試験は139件すべて成功した。両プロファイルで8整数、対象外の型と診断位置、外部名のモジュール間統合・署名衝突・非公開・未使用宣言を検証した。

実装差分と証拠は `target/ffi-task12/{task12.diff,evidence.json}`。CLIのSHA-256は `58b3a0fe2e10a4d14859b61f9e8f97bdb71804027565ffd3f07496c8dc869bd6`。開始版で拒否された[利用例](brief.md)をこのCLIで変換し、独立ヘッダーと照合して実際の別翻訳単位のC関数とリンクした。中継なしでGCC・Clangのhosted・freestanding全4実行が終了12（`../ffi-ref-discovery/direct-check/green.json`）。独立レビューで要件1.1〜1.4を確認し、APPROVED。変更3ファイルは618関数、cccc解析エラー0。`parameter_type_syntax` の認知的複雑度は12から14、循環的複雑度は8から10となった。

## 1.3 呼び出しの借用検査

正常例8件と拒否例16件のそれぞれを、通常のCytlus関数と外部C宣言で、hosted・freestandingの双方へコンパイルした。拒否時は診断の件数・全文、該当箇所、呼び出し元での相対位置を照合した。公開テスト10件成功。診断の期待値を故意に変更した負対照は終了101。対象差分はRustテストのみで、独立レビューで要件2.1〜2.4を確認しAPPROVED。結果は `target/ffi-task13/results.txt` と同ディレクトリのログに保存した。

## 2.1 別翻訳単位のC実装と型互換

`python -B tests/extern_scalar_references/run_abi.py target/debug/cytlusc.exe` は終了0。GCC 16.2.0とClang 23.1.3で8整数×読み取り・書き戻しのC宣言を照合し、両プロファイルの計4実行で全値が一致した。MSYS2のWindows GNUターゲットを使用した。各構成で符号と指す型のconstを別々に変えたヘッダーは、合計8回コンパイル段階で拒否された。最小例が元の変数のアドレスを渡し、値渡しの対照と未定義シンボルが一致することも4構成すべてで確認した。

6入力のハッシュと各実行のコマンド・終了値・出力は `target/test-logs/extern-scalar-references/abi-ec1k4vxa/`、開始版での宣言拒否は `abi-chsa_mna/`。作成者と別のレビューで要件3.1、4.1、4.2の該当範囲を確認しAPPROVED。ccccはCとPythonの3ファイル・5関数、解析エラー0。Cytlusの入力は計測対象外。

## 2.2 アドレス・書き込みと評価順

`python -B tests/extern_scalar_references/run_effects.py target/debug/cytlusc.exe` は終了0。C側で同一場所のポインターは等しく、同じ値を持つ別変数のポインターは異なった。配列 `[31, 7, 43]` の中央だけが14に変わった。引数の印は順に各1回出力され、添字内のNone、アドレス取得後のNone、添字の境界違反では外部関数の印が出なかった。境界違反時はhostedの中断ハンドラーが43、freestandingのトラップハンドラーが42を返した。

GCC・Clang、C99/O2の両プロファイルで5ケースずつ、計20実行。独立レビューで7入力のハッシュ、全実行の出力・終了値を照合しAPPROVED。原本は `target/test-logs/extern-scalar-references/effects-1pauvukc/`。stdoutの期待値を変えた対照は終了1（`target/ffi-verify/effects-control.log`）。

## 2.3 掲載例

[ガイド](../../../docs/LANGUAGE_SPEC.md#整数を参照で渡す)のヘッダー、C実装、Cytlus呼び出しを `run_guide.py` が抽出する。GCC・Clangのstrict C11で生成CとC実装を別翻訳単位としてコンパイル・リンクし、hosted・freestandingで計4回、初期値7に対し終了値12となった。期待値を13にした負対照は実測12との不一致を検出して終了1。旧来の参照のガイド試験も成功した。実行記録は `target/test-logs/extern-scalar-references/guide-zgzyezyj/`、負対照は `guide-te92ndjx/`、既存例は `target/test-logs/reference-docs/20261128T160300544334Z/`。独立レビューで掲載例の一致、C側の同期借用の契約、現行の説明を確認しAPPROVED。

## 2.4 互換性と機能全体

対象は `1462ca1`。コンパイラは `94f966e` と同じ。仕様3文書の正規化ハッシュ、実装・試験12ファイル、CLIのSHA-256、専用試験の入力ハッシュを `target/ffi-verify/final-inputs.json` に記録した。

統合レビューでは両プロファイルで比較した508組の終了値、標準出力・標準エラー計1016ファイル、専用試験の全コマンドの終了値、標準15群と評価順16構成の保存ログを独立に照合した。変更のある対応言語の9ファイル・636関数を `cccc 1.8.0 --no-cache` で解析し、解析エラーは0だった。

| 要件 | 照合した結果 |
|---|---|
| 1.1、1.2、1.3、1.4 | 1.2の8整数×両権限、範囲外の診断と位置、外部名の共有・衝突・可視性・到達可能性。 |
| 2.1、2.2、2.3、2.4 | 1.3の8正常・16拒否入力を両プロファイルで通常の参照と比較。診断本文と位置が一致。 |
| 2.5、3.2、3.3 | 2.2のアドレス同値、配列の中央要素と隣接値、評価順、境界停止・None時の後続引数とC呼び出しの省略。 |
| 3.1、4.1、4.2 | 2.1の独立ヘッダー、別翻訳単位の実行、符号・constの負対照、追加外部依存の有無と2.2の実行観測。 |
| 3.4 | 2.3の掲載コードを4構成で実行し、同期借用の条件とC実装の責任を確認。 |
| 4.3 | 凍結した既存254入力を両プロファイルで開始版と照合。全508組の終了値・標準出力・標準エラーがバイト一致。 |

- `pwsh -NoProfile -File tests/run_compact.ps1` は全15群で終了0。Rust 2364、snapshot 124、算術9564、4つのGCC・Clang E2Eで各124、C23が各1、contract 1、order-contract 142、order 4、float 18、float-release 55、hosted-entry 58。失敗・スキップ0。完全ログは `target/test-logs/20261128T155026287Z-5e0e5b930d0d42b6a322daabfa2df6ce/`。標準検証とは別に実行した専用試験とガイドは、それぞれ2.1〜2.3のコマンドで最終版を検証した。
- `pwsh -NoProfile -File tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23` はGCC・Clang × O0・O2の全16構成で終了0、失敗・スキップ0。ログは `target/test-logs/evaluation-order/matrix-20261128T154120021Z-45288/`。
- `python -B tests/postfix_propagation/compat.py <凍結版> target/debug/cytlusc.exe --postfix-stage stable` は終了0。292ファイル、受理470組・拒否38組、除外0。ログは `target/test-logs/postfix-propagation/task-1/20261128T160824691908Z/`。同じコマンドの `--negative-control stdout` は `examples/array_test.cyt|hosted` の差を検出し終了1。新たに受理する利用例は1.2で個別に照合した。
