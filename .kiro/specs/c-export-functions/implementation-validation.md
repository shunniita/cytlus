# CからCyan関数を呼ぶexportの実装・検証

2026-11-01 JST。全7leaf taskの実装・実生成物の実行・独立レビューとcontrollerによる検証を完了した。判定はローカルFEATURE_GO。仕様の正式な利用者承認、merge、releaseは保留する。

## Validation Report

- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14検査は成功した13段の完全証拠と、修正後に再実行したfloat-release 47件の成功証拠を照合した。最初のcanonical command自体はexit 1であり、その失敗logも保持する。
  - TBD/TODO grep: CLEAN（追加コードの28ファイル1789行、blocked markerなし）。
  - Secrets grep: CLEAN（限定したliteral credentialパターンと実差分の確認。完全なsecurity auditの主張ではない）。
  - Smoke boot: PASS。未改変の生成Cと別TUのC mainを全16構成でbuild/link/runした。5ケース80実行、非復帰の原本16件と有限対照16件、文書の掲載3commandも成功した。
- INTEGRATION:
  - Cross-task contracts: PASS。属性Spanを通常ASTへ持たせ、既存のsignature/namespace/型検査、CNames、共通C生成へ接続した。
  - Shared state consistency: PASS。通常の本体・call・前方/直接/相互再帰・評価順序の経路を維持した。public ABI制限はlocalや通常calleeへ広げていない。
  - Boundary audit: PASS。固定名の31文字割当てを再利用し、予約名集合を拡張していない。header/DLL/visibility/module/reachability/library modeや独立plannerは追加していない。
- COVERAGE:
  - Requirements mapped: 40/40 AC、全6要件群。詳細は[対応表](verification/coverage.md)。
  - Coverage gaps: なし。負例・位置・回復・C不出力、実生成物と利用文書まで対応した。
- DESIGN:
  - Architecture drift: なし。FunctionEmissionの既存signature/bodyで足り、codegen.rsの変更は不要だった。
  - Dependency direction: 追加の逆依存なし。公開関数にも通常のFunctionId・型・call plannerを使う。
  - File Structure Plan vs actual: 一致。通常E2Eは既存sidecar、非復帰だけはcorpus外の専用probeとした。
- OWNERSHIP: LOCAL（統合判定）。
- UPSTREAM_SPEC: c-target-fidelity Task10で見つかったreaderのパス比較は481c82dで修正・再検証・独立レビュー済み。
- BLOCKED_TASKS: なし。全7leaf taskがVERIFIED。
- REMEDIATION: 必須なし。新規reviewer/別CLIの制約は既存native reviewerによる独立レビューで補い、context再利用の制約を残した。

## 検証した対象と原本

compilerと実行fixtureは8eb89afの時点で揃い、Cyan compilerのSHA-256は`57005ba2f3cbcdfdb38d659aba9c315ad9dab62e566c0250d3658df3d1c8548e`。最終統合レビューの対象HEADは`481c82dd379ea9fc4059ea35d32086a7f9c25706`、新規task2.4文書の差分は`8405f8aaf2136e47fa7e855953a8512e53d82266784de3c00492094a40fc214a`である。レビュー後の差分はこの完了記録・review転記・checkbox・spec/steeringの状態同期だけで、実行対象は変えていない。

環境はWindows X64、PowerShell7.6.9、rustc/cargo1.98.1、gcc16.2.0、clang23.1.3。完全version出力・argv・cwd・両stream・終了値・入力と成果物hashを各実行記録へ保存した。

| 検査 | 結果 | 完全証拠 |
|---|---|---|
| 標準入口の初回 | 13段PASS、float-releaseのみ失敗、exit 1 | target/c-export-validation/compact/、target/test-logs/20261101T140408632Z-6b557b472c394a2db4e923fa38e294c9/ |
| 上流reader修正後の最後の1段 | 47/47 PASS、exit 0、153.35秒で240秒枠内 | target/float-compiler-path-20261101/release.json、対応する両streamと下位record |
| Rust / snapshot / 算術 | 1013 / 117 / 9564 PASS | 標準入口の各完全stream |
| C11全E2E | gcc/clang × O0/O2、各117 PASS | 標準入口の4 lane |
| その他標準検査 | C23名前probe、出力契約、matrix契約140、float候補18 PASS | 標準入口の各完全stream |
| 評価順序 | 16構成・2208観測・2856契約検査 PASS | target/c-export-validation/order-rest/、標準C11の4構成。2つのmatrix.jsonはaudit.jsonに列挙 |
| exportの未改変CとC main | 16構成・80/80 PASS | target/c-export-task22/matrix-20261101T135839640Z/ |
| 非復帰の原本/対照 | 実timeout16、正常復帰16 PASS | target/test-logs/c-export-nonreturn/20261101T135917950Z-12068/ |
| 文書の生成/link/実行 | 3command全てexit 0 | target/c-export-task23/execution.json、原本・生成物・両stream |

標準/EOの338入力中、336は現在もbyte一致する。上流readerとそのtestの2入力だけは修正後の実行記録へ結び付けた。他13段はそのreaderに依存せず、float候補生成もRelease分岐だけがreaderを読み込む。入力・原本・compiler・設定が一致する完全証拠を再利用し、影響する最後の1段だけ再実行した。[上流修正の記録](../../../docs/float-compiler-path-20261101.md)を参照。

`target/c-export-controller/audit-final.py`は現在の入力と承認対象hash、EOの全観測・command stream・成果物、export/nonreturn/docの原本とhashを検査した。結果は`target/c-export-validation/audit.json`、限定した未完了/credential検索は`scan.json`。独立reviewerも元データから照合した。

## レビューと完了の境界

[taskごとの検証記録](verification/task-1.1.md)、[全体統合レビュー](verification/integration-review.md)を参照。1.1–1.3は実RED→GREEN、既に正しい経路の接続・文書は直接検証である。ccccは各taskで同じ版・対象を比較し、最終独立計測はRust/C 19ファイル867関数・解析エラー0。PowerShell/Cyanは未計測。

要件・設計・taskの工程進行は[委任記録](workflow-delegation.md)による仮決定であり、`human_reviewed=false`を保持した。新規native threadはホスト上限に達した。別CLIへの送信は、以前のextern送信承認が今回のexport payloadを含まないとして自動審査が実行前に拒否したため、文書・最終統合は作成者と独立した既存native reviewerで確認した。fresh contextによる最終レビューは行っていない。

ローカルGO、push、exact-head GitHub CI、正式承認、merge、releaseは別の事実である。本記録のローカル判定から、CI成功や正式な公開・release承認を推定しない。
