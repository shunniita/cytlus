# 再開メモ: tagged-unions

## 2026-11-16 Windows再検証でTask 8完了

Task 8は **VERIFIED / 技術的GO**。Linux記録で残ったWindows必須の標準セット（float 18/18・float-release 47/47を含む14段）、tagged-unions専用の契約・32構成・文書例、素の参照/move/defer/配列runner、Task 1元Windows証拠との40観測比較を、`a2d503a` のWindows機で全成功させた。詳細は[統合検証記録](verification/task-8.md)の「Windowsでの再検証」。全8タスク完了。

残るのは正式human承認とmerge判断のみ（いずれも未実施）。Linuxで素の既存4 runnerを動かすにはPR #63が要るが、tagged-unionsの範囲外。この会話で別に作ったTask 7のローカル実装は採用せず、ローカルbranch `backup/tagged-unions-task7-local-20261116` に退避した（未push）。

## 2026-11-16 Task 8の検証結果

Task 7.1〜7.3は独立レビューAPPROVED・完了。Task 8の[統合検証記録](verification/task-8.md)は **NOT_VERIFIED / NO-GO**。Linuxの標準セットはfloat適格性でexit 1、素の参照/move/defer/配列runnerも既存パス衝突で各exit 1。別worktreeの限定overlayでは8,752観測が成功したが、元branchの成功とは扱わない。開始版との代表非enum40観測は生byte/exit一致、ccccは変更Rust24→29ファイル・双方parse error 0。Windowsと正式human承認は保留し、Task 8チェックを付けていない。

CIには専用契約・32構成matrix・docs3モードを追加した。継続branchは `test/tagged-unions-completion-20261116`、元 `feat/tagged-unions` と参照修正PR #63は維持する。正確な公開head/tree/CIと復元成果は `target/test-evidence/tagged-unions-20261116/` のpublication/manifestを参照する。次は所有元のrunner修正とWindows float必須検証をそろえ、その版でTask 8を再検証する。

## 2026-11-16 クラウド継続

`feat/tagged-unions` の `4fce3c1` と既存PR #63を保持し、`test/tagged-unions-completion-20261116` でTask 7を進めた。Task 7.1と7.2はfresh native独立レビューAPPROVED。固定oracle44ケース、gcc/clang × C99/C11/C17/C23 × O0/O2 × 両profileの32構成・1,408観測が成功した。

利用ガイドの完全な受理4例・拒否9例は `tests/tagged_unions/docs.py` から文書自身をfixture化する。要件58基準の実在する検証入口は `acceptance-tests.md` と `tests/tagged_unions/coverage.json` に記録する。次の統合ゲートはTask 8。全体の技術的GO、Windows、正式承認・merge・releaseの完了とは扱わない。

再現環境はLinux、Rust/Cargo 1.100.0、GCC 14.2.0、Clang 19.1.7、PowerShell 7.5.4、Python 3.12.14、cccc 1.8.0。現在環境では `source /workspace/cytlus-toolchains/env.sh` でツールを選択する。原本は `target/tagged-unions/task-7.1/`、`task-7.2/` と `target/test-logs/tagged-unions/`。下記の旧作業先・Task 3.1再開指示は各記載日の履歴である。


## 2026-11-15の作業先整理

再開先はこのworktreeの`feat/tagged-unions`。性能改善・steering同期・検証スクリプト修正の`fc7e377`と、公開mainの`8143dad`をローカルで統合した。parserの回復処理はmain側の共通処理へenum対応を引き継ぎ、診断1件と後続enumの保持を8ケースで確認した。下記の2026-11-12の証拠は当時の入力版に対する記録として保持する。今回の統合版への検証結果は`verification/consolidation-20261115.md`を参照。

次の実装は引き続きTask 3.1。正式承認・FEATURE_GOの状態は変更していない。今回の整理をpush・リモートブランチ削除・公開先へのmergeとは扱わない。

2026-11-12 JST。利用者の「完成に向けて、作業を進めてください」により、要件工程のcheckpointから再開した。

## 現在の状態

- branch: `feat/tagged-unions`。今回の開始版は`181ed2300ccbe9a55ca8376746f7c06ac101f282`。
- [要件](requirements.md): 10要件・58受入基準。native独立レビューは一回の修正後PASS。Geminiの読解指摘3件も反映済み。[審査記録](verification/requirements.md)を参照。
- 要件のUTF-8 LF SHA-256: `6680bbcaca6fe9857b127297625079e993275c90c615cc4481820b5f88eac643`。
- [設計](design.md): 独立レビューPASS。hash `0c4029b568aa41aba50eb09ef757e3bd59c6e26e096f58707d15ffe8eb679a6d`。[審査記録](verification/design.md)と[調査](research.md)を参照。
- [タスク](tasks.md): 初回2件を修正し、再レビューPASS。8大項目・18実行単位、直列実装。審査版hash `dc56f703b48f46d68ae18c6e55d8cbf65039184e3e4c07fc0f707919aa2f3ef3`。[審査記録](verification/tasks.md)を参照。
- Task 1は独立レビューAPPROVED・完了証拠VERIFIED。[記録](verification/task-1.md)と[58基準の受入対応表](acceptance-tests.md)を保存した。
- Task 2.1は初回独立レビューの1件を修正し、Rust 1,390件・既存40観測比較・独立再審査が通過した。完了判定VERIFIED。[記録](verification/task-2.1.md)を参照。Task 2.1の開始版は`538ab2ebf9052a886b3937e2bc3966ef1c8d4de7`。
- Task 2.2は名前付き型解決・包含循環・完全型順を実装し、独立レビューの診断位置1件を修正した。Rust 1,398件、40観測比較、独立再審査APPROVED、完了判定VERIFIED。[記録](verification/task-2.2.md)を参照。開始版は`0079a9b4a43d89c343c899041b57217e04521526`。
- Task 2.3も完了。enumのmove分類・型有効性・配列禁止・C境界を実装し、内部型名描画のpanicも修正した。Rust 1,404件・40観測比較・独立レビューAPPROVED。記録は[task-2.3.md](verification/task-2.3.md)。
- [spec.json](spec.json): `implementation-in-progress`、`ready_for_implementation=true`。各工程の承認は[委任](workflow-delegation.md)による仮許可のみで、全て`human_reviewed=false`。
- move-typesは先の`bc19e044c0b5420e667f67bce08f2341111d820c`でローカルFEATURE_GO。今回はTask 2.1〜2.3のcompiler source・testを変更した。Cargo設定は変更していない。move-typesの検証を今回のenum検証として扱わない。
- 正式承認、push、merge、releaseは行っていない。Task 2.1の修正再審査では、利用者が明示承認した限定資料をOpenAIのgpt-6.1-sol highへ送信した。以前の要件工程では、利用者が個別に許可したGeminiへの読み取りレビューを行っている。

## 決まった範囲

引数なし/複数payloadのenum、`Type::Variant(...)`による構築、値を返す式matchと文blockを持つ文matchを実装する方針。対象の括弧とarm間commaを要求し、module修飾は既存の`.`を使う。`match`という既存の識別子を保持する。

所有matchはcopy型をコピーし、move型のenum全体を消費する。観察matchは`&place`または参照仮引数からcopy payloadを取り出し、move payloadは`_`だけにする。参照の保存・payloadの借用束縛・一般のblock値式・generics・組込Option/Result・C ABI公開・自動解放は今回に含めない。

## 次の作業

次はTask 3.1のC型定義・内部名・保持。goal継続指示を受けてTask 2.3まで進め、約40分の目安に合わせて検証済みcheckpointを残した。Task 3.1には未着手。enum/constructorの公開compileは暫定拒否のままで、最終受理とは扱わない。

Task 2.1の限定資料だけを明示承認後に外部再審査へ送信した。Task 2.2/2.3は親がmanual fallbackで実装し、既存native agentが読み取り専用で独立レビューした。fresh-contextではない制約を各審査記録に残した。

再開時はHEAD/clean状態とtasks.mdを確認し、Task 3.1独自のbaselineを固定する。正式承認・公開状態は変更していない。

## 証拠と制約

ローカル証拠は`target/tagged-unions/requirements/`、`design/`、`task-1/`、`task-2.1/`、`task-2.2/`、`task-2.3/`、追跡対象の要約は`verification/`にある。Task 2.1の修正前ログは`repair-round-1/`で保持した。手書きCの32構成は全成功だが、enumの実生成C受入matrixは未実行。Task 1のhosted/C11/O0比較と混同しない。

Nodeは`C:/build/AppData/Local/mise/installs/node/24.21.0/node.exe`を使う。PATHのshimは現在使えない。gcc/clangは`C:/msys64/ucrt64/bin/`、gcc実行時はプロセスPATHの先頭にもこのディレクトリが必要。

PowerShellの現在の実体は`C:/Program Files/WindowsApps/Microsoft.PowerShell_7.7.0.0_x64__8wekyb3d8bbwe/pwsh.exe`。sandbox外のversion確認は成功。sandbox内では起動権限がないため、必要な検証commandを通常の承認機構で実行する。古い7.6.9のpathは存在しない。ユーザー共通設定や恒久的な実行policyは変更していない。

native設計初回レビューはfresh context、設計のpath訂正とタスク再審査は同じタスクreviewerのcontextを利用した。実装の受入検証とFEATURE_GOは未完了である。
