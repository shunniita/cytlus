# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮決定。正式な利用者承認は保留する。作業ツリーの編集担当は常に1つとし、重い検証も1担当が直列実行する。gccを使う検証はBashツールから`pwsh`で起動する。

- [x] 1. deferの受理と生成
- [x] 1.1 予約語・構文・意味解析・診断を加える（生成は未接続）
  - designのDeferSyntax・DeferSemantics・DeferNamesのとおり、`TokenType::Defer`、`Statement::Defer { token, body: DeferBody }`、`parse_defer_statement`、`analyze_statements`での解析（defer文の位置のscope、中の`return`・`defer`の診断、deferした処理の中で`check_returned_value`を呼ばないこと、要件1.9のshadowingの診断）、`returns.rs`、`EvaluationPlanner::statement`、`body_expressions`、`cnames.rs`の式と宣言の収集を加える。codegenの`Statement::Defer`は何も出さない（1.2で接続する）。1.1の間、defer文を含む入力の生成Cは検証しない。
  - 受理の3つの形、`defer;`・`defer let`・`defer while`の構文の診断、5つの宣言位置の`defer`（名前の位置に1件）、値を返す関数と`Unit`の関数の`defer { return 1; }`、`defer if (c) { return 1; }`、入れ子の`defer`と`return`、要件1.9の同じblock・入れ子のblock・関数名の後からの宣言と、誤りにならないdefer内の`let`を、診断の位置・件数・C不出力で確かめる（REDを保存）。deferを含まない入力のsnapshotは変わらない。
  - _Boundary: DeferSyntax, DeferSemantics, DeferNames, ContractTests_
  - _Requirements: 1.1–1.9, 4.2（走査点）, 6.1_

- [x] 1.2 deferした処理の生成を接続する
  - designのDeferCodegenのとおり、`emit_block_body`ごとのframe、defer文の位置での1回の描画（出力先の差し替え、相対indent）、blockの終わりへの貼り付け（最後の文が`return`のblockを除く）、`return`での`cytlus_return`（`CExprContext::AssignmentValue`の値、`c_declarator`、`const`なし）と内側からの貼り付けを加え、`cnames.rs`で`cytlus_return`の名前を割り当てる。
  - 複数のdeferの逆順、入れ子のframe、`if`/`else`の連鎖、`while`・`for`の本体（forは更新より前）、`return`の一時領域、評価計画を持つdeferした処理を複数の`return`へ貼っても`PlanLedger`が通ること、`return`の後の到達しないdefer・`return [1, 2];`・`return x + 1;`の関数のgcc `-Wall -Wextra -Werror`でのcompile、`import`したmoduleの関数をdeferだけから呼ぶときの保持を確かめる（REDを保存）。deferを含まない入力の生成Cは変わらない。
  - _Boundary: DeferCodegen, DeferNames, ContractTests_
  - _Depends: 1.1_
  - _Requirements: 2.1–2.8, 3.1–3.4, 4.1–4.3_

- [x] 2. 検証・文書
- [x] 2.1 実行の順序・回数・停止の検証を追加する
  - `tests/defer/`に、export関数だけの`defer.cyt`、argvで関数を選ぶ`harness.c`（hostedは`SIGABRT`を印と終了コード43に変える）、`record.c`、case表`cases.csv`（id・関数・期待の戻り値か停止・記録の列）、`run_matrix.ps1`を置く。runnerは`tests/array_bounds/run_matrix.ps1`の形（case数の定数、各profileの観測数の照合、stderrが空）に従い、hostedとfreestanding（`tests/freestanding/handler.c`）を16構成で`-Wall -Wextra -Werror -pedantic-errors`を付けて実行する。
  - 同じblockの複数のdefer、入れ子のblock、`if`・`else`の枝、`while`・`for`の反復、`return`の経路（戻り値の評価がdeferより先）、到達しないdefer、defer文の後の変数の変更、deferより前と中のtrap（前の出力が残り、後が出ない）、外部Cの非復帰（harnessの関数が印を出して`exit`）を確かめる。証拠は`target/test-logs/defer/<run-id>/`に残す。
  - _Boundary: DeferMatrix_
  - _Depends: 1.2_
  - _Requirements: 6.2–6.5_

- [x] 2.2 利用手順を文書化する
  - `docs/LANGUAGE_SPEC.md`へdefer文の構文、中に書けないもの、実行の時点と順序、`return`との順序、停止と非復帰で実行しないこと、要件1.9の制限、予約語、対象外を加え、例を実際に実行する。README 2本とsteeringを同期する。
  - _Boundary: UsageAndEvidence_
  - _Depends: 1.2_
  - _Requirements: 5.1–5.5_

- [x] 2.3 全体回帰と統合検証を完了する（統合task）
  - 標準検証の14段、`tests/evaluation_order/run_matrix.ps1 -Standards c99,c11,c17,c23`、2.1のrunner、`tests/array_bounds/run_matrix.ps1`、module・freestanding・repr(C)・reachabilityのlane、fmt・clippy・変更Rustファイルのccccを1担当が単独で直列実行する。既存の全E2Eを、変更前のbinary（`b2a2c2e`）と比べて終了コード・標準出力の一致を確かめる。そのうえで全ACの対応付けと統合レビューを行い、`implementation-validation.md`を作る。
  - _Boundary: DeferSyntax, DeferSemantics, DeferNames, DeferCodegen, ContractTests, DeferMatrix, UsageAndEvidence_
  - _Depends: 1.1, 1.2, 2.1, 2.2_
  - _Requirements: 6.6, 6.7_

## Implementation Notes

- 1.1は生成を接続しない。1.1と1.2の間、defer文を含む入力の生成Cは後始末を含まない。
- snapshotの更新は意図した出力の変更だけで、deferを含まない入力のsnapshotは変えない。
