# for-statements 検証記録

日付: 2026-10-28 JST。判定: **GO**（委任範囲のローカルfeature検証）。
対象コード・テスト: `1ca7bdc70ddb843fbe837387f321cf5ad53993ca`。
これ以降の変更は文書・メタデータのみとし、実行証拠との同一性を確認する。

## 結果

C形式の3節for、節の省略、局所scopeを実装した。for-each、区間、break/continueは含めない。
要件・設計・タスクの工程進行は[委任](workflow-delegation.md)に基づく仮許可であり、
人間の正式承認、既存PRのmerge、公開、release認定は保留している。

| 検証 | 結果 | 完全ログ・記録 |
|---|---|---|
| Rust全件 | 953 pass、exit 0 | `target/for-rust-repaired.log` |
| snapshot全件 | 100 pass、exit 0 | `target/for-snapshot-repaired.log` |
| 算術 | 9564 pass、exit 0 | 標準runの`arith.stdout.log` |
| gcc/clang全corpus、C11×O0/O2 | 各100 pass、exit 0 | 標準runの各E2E stdout/stderr |
| for E2E | 5ケース×16構成＝80実行、全成功 | `target/for-e2e-matrix.json`、各lane完全ログ |
| 評価順序 | 61ケース×2版×16構成＝1952観測、全成功 | 下記2matrixと各laneのrecord/contracts/log |
| 評価harness契約 | 2856検査成功、matrix集約契約140成功 | `target/for-evidence-summary.json`、標準run |
| 浮動小数・release検査 | 18/18、43/43、exit 0 | 標準runのfloat/float-release stdout/stderr |
| fmt / clippy | exit 0、warnings 0 | `target/for-clippy.log`、taskレビュー記録 |
| 複雑度 | 対応するRust/Cのparse errors 0 | [task記録](verification/tasks.md) |

標準runは`pwsh -NoProfile -File tests/run_compact.ps1`で、
`target/test-logs/20261027T164325946Z-244f14cc8f6e4d58b8bd3f57cba0e1ab/`に完全ログを保存した。
**初回の終了コードは1**。新規snapshotの末尾改行が2個あり、Rust段の書式検査が検出した。
LF1個へ修正後、Rust953件とsnapshot100件を再実行して成功した。他13段はexit 0の完全証拠を
再利用する。標準14段の各検査は確認済みだが、単一の一括runがexit 0だったとは主張しない。

## 16構成と同一性

対象はgcc/clang × C99/C11/C17/C23 × O0/O2。

- C11の4構成: `target/test-logs/evaluation-order/matrix-20261027T164832341Z-39268/matrix.json`。
- 残12構成: `target/test-logs/evaluation-order/for-extra-20261028/matrix.json`。
- いずれもcomplete=true。全16slotの重複・欠落がないこと、各61ケースの計測/未改変版、
  正対照・負対照、各commandのstdout/stderr完全一致を確認した。
- `python target/for-evidence-check.py`はexit 0。285対象ファイルのhash、入力コピーと原本、
  driver/runner/support、コンパイラ版、cyanc、生成Cの同一性をassertした。
- cyanc SHA-256: `a74fdce0328f794e531d4ad21ac69da6b65ffbad336222310ae1619c9d346747`。
- EO生成C SHA-256: `32ab3080a73d08a9ab315f0a69f9c3dc61f95e3d9385d82f15bb3f0238fa9094`。
- manifest: `target/for-tested-manifest.json`、SHA-256 `6d1990b18b7916ba3cab17d9427a866f2d5dcc70211a04abbe97ed89a5b0b003`。
  後続のREADME等の文書変更は実行コードから区別して最終差分を確認する。

## 要件対応

`F`は`tests/for_statements.rs`。実行fixtureは`tests/e2e/cases/for_*.cyan`。
`cf_for_*`は既存の評価順序harnessに追加した入口。

| ID | 確認した契約と証拠 |
|---|---|
| 1.1 | F: all_eight_header_omission_combinations_are_accepted、for_basics |
| 1.2 | F: 同省略8通り、expression_initializer_and_adjacent_loops_keep_following_statements |
| 1.3 | F: 省略8通り、for_basicsの無条件loopとreturn |
| 1.4 | F: malformed_headers_reject_and_recover_at_the_next_function（exact Span、C拒否、後続関数） |
| 1.5 | F: for予約、header if値位置拒否、return/let/++等の不正header拒否 |
| 2.1 | cf_for_sequence、cf_for_false（初期化を含む完全trace） |
| 2.2 | cf_for_sequence（`@IIRQLPBIRQLPBIRQC`、結果11） |
| 2.3 | cf_for_false、for_basics（初回false、更新抑止） |
| 2.4 | cf_for_return、cf_for_update_trap、cf_for_condition_trap/spin、for_return |
| 2.5 | F: 全節のcapture、非終了保護、cf_for_*の短絡・停止、既存55ケースを含む全16構成 |
| 3.1 | F: header_binding_is_local_and_body_binding_does_not_reach_update、for_basicsの外側shadow |
| 3.2 | F: 更新からのbody local拒否、for_basics/for_aggregatesのbody shadowと更新 |
| 3.3 | F: initializer_uses_existing_self_reference_and_mutability_rules、既存ScopeStack規則とRust回帰 |
| 3.4 | F: condition_is_bool_and_loop_return_is_not_a_total_return、各節の既存typing呼出しとRust回帰 |
| 3.5 | F: 同return経路検査、保守的なreturns visitorの独立レビュー |
| 4.1 | for_aggregates（配列/struct/wrapping/for/while/if）と全16構成 |
| 4.2 | F: all_sections_receive_evaluation_storage_and_safe_names、for_aggregatesの衝突名 |
| 4.3 | 標準14段の各検査、for/EOの全16構成、fmt/clippy |

## 独立レビューと境界

task 1.1、1.2、2.1、2.2はnative reviewerがAPPROVED。
新規threadのhost上限に達した後は同じreadonly reviewerを再利用し、実装者との独立性を保った。
各比較元・差分・完全証拠は[task記録](verification/tasks.md)にある。
全taskの完了、未解決の必須指摘なし、全18基準、実測と最終文書差分をcontrollerが確認し、
kiro-validate-implとkiro-verify-completionのfeature証拠ゲートを通過した。

AST→意味解析→評価計画→ValidatedProgram→生成器の方向を保ち、全visitorを接続した。
更新はbody scopeを閉じた後に実行し、whileとforで非終了保護を共有する。
型・算術・代入・名前安全化の規則と既存55行のoracleは変更していない。

## 文書と実装・記録の差分

- product.mdの「残り」だった可変性・配列引数・ビット演算は実装済み。完了欄へ同期した。
  77ケースの記載は開始時点でも95ケースと異なっており、今回の実測100へ更新した。
- tech.mdとEO READMEの現況件数をRust943→953、snapshot/E2E95→100、EO55→61へ同期した。
  過去の日付付き実測は履歴として区別した。
  techの言語機能概要が所有権・境界チェック等の未実装方針を含むことも明示した。
- LANGUAGE_SPECの「for未サポート」「文字列/forはPhase 4」を修正した。
  同文書のif/while条件の括弧必須という記載も、既存parserの任意という規則へ合わせた。
- spec-001/002のDraft表示は履歴資料と明示した。spec-002のmut導入前のfield代入例等は
  当時の草案として保持し、現行guide/tech/feature specへ誘導した。過去の承認は作成していない。
- roadmap冒頭の旧更新日・残検証の説明を、今回の実測と承認保留の状態へ同期した。
- `array-parameter-semantics/spec.json`はtasks-generatedのまま、実装とroadmapは検証GO。
  この既存差分はPR #33（head `4624599`）の修正待ちとして残し、重複編集しなかった。

## 残る作業と制約

人間レビュー・正式承認、既存PR #31/#34/#35/#33/#32/#37/#38のmerge、新branchのpush/PR公開は未実施。
次の実装対象は文字列型。String/byte列型の境界を仮決定して要件から進める。
Phase 3〜6は未実装であり、今回のGOの対象ではない。

再現環境はWindows x64。GCCの内部cc1が既定PATHで`0xc0000139`となったため、実行時だけ
UCRT64 binをPATH先頭にした。共有設定は変更していない。DLL個体の特定は未実施。
通常Cargo targetの古い成果物はpackage clean後に再buildした。詳細はtask記録を参照。
Linuxのfloat認定、Cyan/PowerShellのCCCC計測、release認定は対象外。
完全ログと一時検証scriptはignoredな`target/`へ保存し、Gitには含めていない。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: for-statementsの委任範囲全体
- EVIDENCE: 上記の実測・全18基準対応・task独立レビュー
- GAPS: なし（本featureの委任範囲）
- NOTES: 人間の承認・merge・releaseとは別の判定
