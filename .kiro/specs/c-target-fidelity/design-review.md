# 設計レビューは責務表の修正が必要

2026-09-12。gap分析と設計生成後、`kiro-review`、`interrogate`、`ponytail-review`、`mino-design-by-contract`、`mino-architecture-quality-strategy`を適用した。
総合判定は **REJECTED**。浮動小数の生成方式を覆す反例は出ていないが、契約の実現者と検証者を取り違えた責務表を、design承認前に修正する必要がある。

## Intent

承認済み49基準に従い、元の10進字面を型へ直接丸め、各演算後の丸め・特殊値・除算の評価順序と停止を標準Cへ保存する。
既存の型検査・診断・名前受理を保ち、括弧とUnit typedefを整理し、対応target構成を独立したproject工程で認定する。レビューはこの設計の実現可能性と検証可能性を対象とする。

対象は`design.md`、`research.md`、`design-probes/`、`spec.json`。requirementsと承認記録は入力として読み、変更していない。
review対象designのSHA-256は`E0CB0123783718DD824A368475742DD283CD6B374F3BF8D63F79D12D0C9AC777`。

## Reviewers

同じintent・対象・rubric・ソース証拠・実行ログを3モデルへ渡した。各モデルは独立に読み取り専用でレビューした。

| Reviewer | モデル | 判定 | 所見 |
|---|---|---|---|
| A | gpt-5.6-sol | REJECTED | 契約のenforcementとqualificationの責務混同1件 |
| B | gpt-5.6-terra | APPROVED | blocking findingなし |
| C | gpt-5.6-luna | REJECTED | no-FPU検証、契約coverageの粒度の2件と証拠範囲のFYI |

## Act On

### A1: 契約の実現者と認定runnerを分ける

- 重要度: Important。Aが指摘。親reviewで採用した。
- 場所: `design.md:146`、`:147`、`:161`、`:185`、`:318`、`:378`。
- 対象契約: 1.1、1.2、3.2、4.11。
- 問題: traceabilityの一部はcompilerが保証する数値・丸め・hosted停止までTargetQualificationへ割り当て、同じCIのauthorityを認定runnerと記述している。runnerが実現するのは適合検証と掲載可否であり、演算や停止そのものではない。
- 具体的な経路: 3.2の実現はFloatPlanからFloatCEmitterのvolatile保存・読み戻しを通って生成Cへ至る。4.11は除算loweringから既存のruntime trapを通ってprocess終了へ至る。runnerはその外側で結果を観測する。
- 影響: 後続tasksが表を根拠に責務を配ると、compiler側の必須保証が検証工程の仕事へ押し出される。本文の生成方式と表が一致していないため、contract subject_verdictの`sufficient`は維持できない。
- 必要な修正: compilerが実現するconditionと、target環境・検証・掲載のconditionを分離する。各conditionに一意なauthorityを割り当て、traceability、component表、CIのowner、T1/T5/T8のoracleを揃える。1.1/1.2の型の意味は型・生成境界、3.2の中間丸め生成はFloatCEmitter、4.11の停止生成は共有runtime入口への接続が担当し、認定runnerは環境適合・観測・掲載を担当する。

これは設計内の修正であり、requirementsの意味変更や新しい承認ゲートを必要とする指摘ではない。
今回の最終レビューでは指摘を記録し、設計への自動修正は行っていない。

## Consider

### C1: 契約testの行からfixtureへの対応を具体化する

CがT1/T8のoracle粒度と49/49の主張を指摘した。テスト実装時にfixtureと観測値を分ける提案は有用である。
特にT8の「非正常成功」は読みづらく、C compileの成功、子processの起動、trapによる停止、後続traceの不在を区別した表現へ直すとよい。

ただし設計にはQ-FORMATの具体項目、独立process、停止後の禁止遷移、traceとproduction trapの別検証が既にある。
T1/T8が複数契約を検証すること自体は欠陥ではない。49行は個別のCIに対応しており、設計が「個別IDを持たない」という部分は採用しない。
49/49は計画上の対応数として維持できるが、A1が残る間は契約の十分性を表す数として用いない。

## Noted

Cが候補helperの16構成成功をproduction実装の証拠へ昇格させないよう指摘した。`research.md`と`design.md`には既にその区別があり、実装後の契約testはplanned / not_run、0/49と記録されている。追加の不具合ではない。

## Dismissed

### D1: no-FPU構成をreleaseの必須行列へ追加する

Cは1.2を満たすにはno-FPU/software targetの必須行列が必要とした。今回は採用しない。
1.2はhardwareの有無によってCyanの意味を変えない契約であり、1.6のrelease行列へ特定のhardware種別を追加する要求ではない。
既存の承認範囲はCのfloat/doubleで契約を満たすtargetで、software実装にも同じ形式・算術oracleを適用する。
初期Windows実験はno-FPU構成を検証していない。設計もその主張をしていない。
特定のno-FPU構成を対応一覧へ追加するときは、その構成自身の検証が必要である。

## Agreement Map

AとCは契約の十分性を問題にしたが、同じ欠陥を独立に指摘した合意ではない。Aはauthorityの誤配分、Cはtest粒度と検証対象を論点とした。
Bは全体の役割分担を十分と評価した。親reviewでは、生成方式自体の説明はある一方、CIの明示的な責務表にA1の不一致があることを確認し、修正必須と判断した。

3モデルとも、全式IR、新しい数値backend、不要な依存などの削除可能な過剰設計は指摘しなかった。ponytail-reviewの結果は`Lean already`。

## Mechanical Results

| 確認 | 結果と範囲 |
|---|---|
| 初期design gate | 49/49の数値ID、必須境界節、具体パス、component配置を確認。ローカル修正でsnapshot共有fixtureのパス、initializerの形、認定公開手順を整理してからdesignを保存 |
| 標準検証 | `pwsh -NoProfile -File tests/run_compact.ps1` exit 0。Rust576、snapshot56、arith544、gcc/clang O0/O2各56、C23各1、output contract1 |
| 最終設計probe | `pwsh -NoProfile -File .kiro/specs/c-target-fidelity/design-probes/run-probes.ps1` exit 0。16構成のconstant/runtime成功、Rust直接丸めの反例成功 |
| probeログ | `target/c-target-fidelity-design/probes-23036/probe-results.txt` |
| 標準検証ログ | `target/test-logs/20260911T154703753Z-e6db3e6c64b548dd946a5b3eaf1577d7/` |
| 既存ギャップの実測 | 現行Cyanのf32比較fixtureはgcc C11 O2でexit 1。2.6が求めるexit 0との違いを再現 |
| 静的確認 | `git diff --check`成功。新規probeのPowerShell構文、placeholder、具体的なsecret patternを確認して問題なし |
| 日本語 | 設計・調査文書のlint exit 0。設計の用語反復1件は契約名の一貫性のため保持、調査文書は0件 |
| 境界 | 既存10ファイルのhashを保存・照合。src・既存tests・Cargoへの変更0 |
| RED phase | N/A。compilerの実装とtask完了の審査は未依頼 |

標準testの成功は現コンパイラの基準状態である。候補helper実験はWindowsのgcc16.2.0/clang22.1.8での実現可能性を示す。
新方式のCyan production実装、生成Cに対する全契約、release認定は未実施。Linux/macOSの実行適合も確認していない。

## Review Verdict

- VERDICT: REJECTED
- TASK: `c-target-fidelity`の設計資料レビュー。実装taskの承認ではない。
- FINDINGS: Important 1件、Consider 1件。要件の追加を求める指摘1件は不採用。
- REMEDIATION: A1のauthorityと検証者の分離を設計へ反映し、該当CI・traceability・test計画を再レビューする。
- mino Contract subject_verdict: insufficient。Architecture subject_verdict: incomplete。問題はA1に限定する。
- decision: mode=review、status=pass、artifact_readiness=ready。依頼されたレビュー成果物は完成し、監査対象の設計には修正が必要。
- next_phase: design修正と再レビュー。人間によるdesign承認、tasks生成、実装、releaseは未実施。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: MCPのCLI接続復旧、gap分析・設計案の保存、独立3モデルによるレビューと所見の統合を実施した。
- EVIDENCE: MCPの再接続・検索・snippet照合、上記文書と実行ログ、3モデルの独立所見、変更境界とmetadata確認。
- GAPS: この検証は「設計が承認可能」「本機能が完成した」という主張を含まない。A1は未修正である。
- NOTES: `spec.json`はrequirements承認済み、design生成済み・未承認、tasks未生成、`ready_for_implementation=false`を維持する。
