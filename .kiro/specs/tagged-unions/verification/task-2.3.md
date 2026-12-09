# Task 2.3: enumのmove分類とC境界

2026-11-12 JST。開始版は 30d78059ae8ae532e2a197612e22be880cd40163、branch feat/tagged-unions。clean baselineをtarget/tagged-unions/task-2.3/baseline/へ固定した。

## 実装と範囲

要件6.1、6.2、7.5、9.3、10.1のTask 2.3部分を実装した。MoveKindsはenumの明示move属性と全variantのpayloadを分類し、struct/enumをまたいで固定点まで伝播する。型の有効性も葉から確定し、未知型・重複variant・循環を有効扱いしない。move型を含む配列は既存の各型位置の検査で拒否し、copy enum配列は有効とする。

C境界はmove性にかかわらずenumを拒否する。enumを含むrepr(C) structの連鎖では最内の不正fieldを診断し、外側の型・extern/export利用側へ同じ原因の診断を重ねない。既存のmove配列診断を優先し、C境界の診断を追加しない。enum自身のrepr(C)はTask 2.1のparser拒否を再利用する。

内部の本体検証で、enum型名描画の暫定unreachableへ到達するpanicを発見した。display_typeにenum schema表を渡し、全callerを移行した。実schema名を表示し、既存型の文面は維持する。公開compileのenum暫定拒否は維持している。constructor・match・C出力は今回の範囲に含めない。

## 証拠

- 差分5ファイル: target/tagged-unions/task-2.3/review.diff、SHA-256 628868f0942e4f6796190fd469334468ffd8429291c7712a50e477069c1c46b5。
- 506入力のmanifest SHA-256: e22a2f1bce9271abe391e7232534003df579beba7f5370d77dbd1792fb42c8b7。
- 候補compiler: target/tagged-unions/task-2.3/build/debug/cytlusc.exe、SHA-256 ea148ed4753fd97aad239b716f19605e1483d3ae7eb9b0061a47c8e4424f106d。
- 原本一覧はfinal-evidence.json。親と独立reviewerが5変更ファイル、全506入力、compiler実体を照合した。

Rust/Cargo 1.99.1、gcc16.2.0、clang23.1.3、cccc1.8.0。プロセス限定でC compiler PATHとCARGO_INCREMENTAL=0を設定した。以下の最終ログは同一入力hashに一致し、各JSONにcommand・環境・HEAD・時刻・exit、両streamに完全ログを保存した。

| 検証 | 結果 | ログ名 |
|---|---|---|
| cargo test --all-targets | exit0、1,404 passed、failed/ignored/filtered各0 | rust-final.* |
| cargo clippy --all-targets -- -D warnings | exit0 | clippy-verified.* |
| cargo fmt --all -- --check | exit0 | fmt-verified.* |
| 候補compiler build | exit0 | build-final.* |
| 非enum byte/exit比較 | exit0、40観測一致 | compatibility-final.* |
| cccc src全域 | exit0、39files・2,482functions・parse errors0 | cccc-after-final.* |
| cccc変更5files | exit0、963functions・parse errors0 | cccc-changed-final.*、cccc-table-final.* |

比較先はtarget/tagged-unions/task-1/compare-2026-11-11T22-27-05-028Z/。固定203artifact・12caseを再読込し、生成C・診断・gcc/clang compile・runtimeを比較した。Task 1 manifest SHA-256は8e6b36a8035e49c6ad54f40cdef2f8e075a617b8ac97f53043c4a477fa523324のまま。

cccc同一設定・versionのsrc全域は39→39files、2,464→2,482functions、parse errors0。認知的複雑度合計3,285→3,325、循環的複雑度合計5,373→5,421。最大71/53は不変。

変更関数の認知/循環はMoveKinds::ofが21/12、refresh_validityが15/11、contains_enumが2/4、display_typeが1/10。固定点の責務と診断の重複抑止を保ち、数値だけを下げる分割はしていない。

## REDと独立レビュー

move enum payload配列の公開compileが配列禁止でなく暫定拒否を返すRED（red.*、exit101）を保存し、実装後green.*で成功した。続いて内部の配列注釈・推論alias testがenum型名描画でpanicした（inference-check.*、exit101）。実schema名の描画へ修正し、inference-green.*と最終全検証が成功した。copy enum配列の注釈と推論aliasは受理、move配列は起点の注釈で1件だけ診断し、推論aliasから派生診断を増やさない。

fresh agentの起動上限により親がmanual fallbackで実装し、実装非担当の既存native agentが読み取り専用で独立レビューした。先行調査contextを再利用しておりfresh-contextではない。最終判定APPROVED、未解決の必須指摘なし。外部送信なし。審査原文はreview-verdict.md。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 2.3のmove分類・有効性・配列制約・C境界拒否。
- EVIDENCE: 同一506入力hashの1,404 tests、静的検査、40観測比較、RED/GREEN、独立APPROVED、親の原本照合。
- GAPS: Task 2.3の必須証拠に不足なし。全compact・32構成matrix・最終enum受理は後続タスク。
- NOTES: 次はTask 3.1。正式承認・FEATURE_GO・push・merge・releaseは未実施。
