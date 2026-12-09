# Task 2.2: 名前付き型と値包含

2026-11-12 JST。開始版は `0079a9b4a43d89c343c899041b57217e04521526`、branchは `feat/tagged-unions`。開始時cleanのbaselineを `target/tagged-unions/task-2.2/baseline/` に固定した。

## 対象と実装

要件1.2、1.3、1.4、1.5、9.1、9.2、9.7、10.1のTask 2.2型・schema部分を実装した。EnumIdとVariantId、NamedTypeId、解決済みenum・payload型を追加し、既存StructIdを保ったまま型名検索を共通化した。全宣言の収集後に型を解決するため、宣言順によらずstruct/enumを参照できる。module公開性、public宣言からの非公開型漏洩、名前衝突、拒否済み名と未定義名の区別を接続した。

全variantのpayload、struct field、配列要素を横断して循環を拒否し、依存型と配列wrapperを包含側より前に並べる。混在型はloaderのglobal spanで元の宣言順を復元し、enumなしの順序は既存のままにした。payload型位置を型記録へ保存する。enum名と同名の仮引数は許す。

有効なenumの公開compileは引き続き暫定拒否する。型・循環の違反がある入力は、暫定拒否に置き換えず本来の診断を返す。constructor・matchの意味検査、move分類、C ABIの間接包含、enumのC出力は後続タスクの範囲である。

## 対象版と実測

- source差分10ファイル: `target/tagged-unions/task-2.2/review.diff`、SHA-256 `ce1cead829b7253f1267c09777a3058756dc670837ec43d2b428e4482c6e80f9`。
- src/tests/Cargoの506入力: SHA-256 `1a06ea84b2614e25c721f187bb041a0dcea01fe49f2befb43768e09e1c860929`。
- 候補compiler: `target/tagged-unions/task-2.2/build/debug/cytlusc.exe`、SHA-256 `4142d2dcce1aba9330ff03ad99fd9a6eddbe3796cb1688f105935bb1e2ca31b5`。
- 完全証拠一覧: 同directoryの `final-evidence.json`。親が6最終commandの入力一覧と現ファイル、候補binary、固定baseline manifestを照合した。

Rust/Cargo 1.99.1、gcc 16.2.0、clang 23.1.3、cccc 1.8.0。C compilerのPATHとCARGO_INCREMENTAL=0はプロセス限定。以下のcommandは全て同じ506入力に対応し、JSONに引数・環境・時刻・HEAD・hash・exit、両streamに完全ログを保存した。

| 検証 | 結果 | ログ名 |
|---|---|---|
| cargo test --all-targets | exit 0、1,398 passed、failed/ignored/filtered各0 | rust-final.* |
| cargo clippy --all-targets -- -D warnings | exit 0 | clippy-final.* |
| cargo fmt --all -- --check | exit 0 | fmt-check.* |
| 候補compiler build | exit 0 | build-candidate.* |
| 固定baselineとのbyte/exit比較 | exit 0、40観測一致 | compatibility.* |
| cccc src全域 | exit 0、39 files、2,464 functions、parse errors 0 | cccc-after.* |
| cccc変更Rust 10ファイル | exit 0、1,579 functions、parse errors 0 | cccc-changed.*、cccc-changed-table.* |

互換比較はTask 1の203artifact・12case・40観測を再読込した。生成C、診断、gcc/clang compile、runtimeの結果は `target/tagged-unions/task-1/compare-2026-11-11T22-10-42-421Z/`。Task 1固定manifestのhash `8e6b36a8035e49c6ad54f40cdef2f8e075a617b8ac97f53043c4a477fa523324` は変更していない。

同一cccc version・設定によるsrc全域の前後は38→39 files、2,420→2,464 functions、parse errors 0→0。認知的複雑度合計3,220→3,285、循環的複雑度合計5,259→5,373、最大値71/53は不変。新しいcollect_enumsは15/9、from_schemasは10/7、visitは4/5（認知/循環）。数値だけのための分割はしていない。

## REDと独立レビュー

最初のREDは `enum Choice { Value(Missing) }` の公開compile。期待する未定義型診断に対して暫定enum拒否が返り、testはexit 101となった（red.*）。接続後は同じtestがGREENになった。途中のenum追加による網羅match不足、test helperの&&str型不一致も元ログに残し、修正した。

fresh native agentの起動はホストのthread上限で失敗したため、kiro-implのmanual fallbackを用いて親が実装した。既存のTask 2.1実装agentを読み取り専用の助言・独立レビューに利用した。このagentはTask 2.2を編集していないが、名前解決の事前調査contextを再利用しており、fresh-context reviewではない。Task 2.2の外部送信は行っていない。

独立レビューは混在循環の位置について必須修正1件を指摘した。structから先にDFSするとfield名へ診断が出るため、enumを含む閉路では閉路内のpayload型位置を選び、純struct循環の既存位置を保つように直した。追加testの修正前失敗は `cycle-span-red.*`（6 passed、1 failed、exit 101）に保存した。宣言順の両方、配列、空variant、閉路外enumを持つ純struct循環を検証し、修正後の全検証が成功した。最終独立判定はAPPROVED。原文は `review-verdict.md`。

## 文書との食い違い

対象の既存コメントに「包含グラフはTask 4.12まで意味解析へ未接続」とあったが、実コードは既に接続済みだったため修正した。また型解決の前提を「構造体名表だけ」とするコメントを、struct/enumの型名表へ同期した。その他の以前からの資料差はresearch.mdに記録済み。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 2.2の名前付き型解決・schema・値包含検査・安定定義順。
- EVIDENCE: 506入力の同一hashに対応する1,398 tests、静的検査、40観測比較、RED/GREEN、独立レビュー修正とAPPROVED、親の原本・hash照合。
- GAPS: Task 2.2の必須証拠に不足なし。最終enum受理、全compact、実生成Cの32構成matrixは後続タスクで未確認。
- NOTES: 次はTask 2.3。正式承認、FEATURE_GO、push、merge、releaseは未実施。
