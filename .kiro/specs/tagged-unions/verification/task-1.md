# Task 1: 検証環境と互換性baseline

2026-11-12 JST。開始版`37ecfff78f217d7b720e66e789221faabe2691c9`、branch `feat/tagged-unions`。開始時のtracked/untracked変更はなく、`target/tagged-unions/task-1/baseline/`にHEAD・status・staged/unstaged差分を保存した。開始版の内容は同commitから再構成できる。

## 成果と対象版

[受入対応表](../acceptance-tests.md)で58基準を受理・拒否・実行と後続担当へ対応付けた。Task 1は環境と既存programの比較基準を固定する単位であり、enum/matchの実装済み判定ではない。

- 対応表のUTF-8 LF SHA-256: `de1ca808296dca4f204a1151981e72c454ffde3b4685ce83892a3d101eeeb9b8`。
- task-only diff: `target/tagged-unions/task-1/review.diff`、SHA-256 `632fb313af7ebfda2b00949285aca1ddea4ec496a5b679a4b4bdefc136246ada`。対応表とローカルscript・brief・reportの追加を含む。controllerの開始版記録と以前の設計実験は除外した。
- manifest: `target/tagged-unions/task-1/manifest.json`、SHA-256 `8e6b36a8035e49c6ad54f40cdef2f8e075a617b8ac97f53043c4a477fa523324`。
- 開始版compiler: `cargo build --offline --locked --bin cytlusc --target-dir <Task 1>/build`、exit 0。39個のCargo/source入力を前後照合した。保存compilerのSHA-256は`7a8667dca6d77edb4ae6046dd5afc4cea888c455c00dbdc2ba8a3f8ac91330ba`。
- 検証scriptのSHA-256: `b1f5e0947b21af5707e0d86a158babe643d40ec7b91ade00f4bc137f9f2d20af`。最終版の対象hash一覧は`target/tagged-unions/task-1/final-evidence.json`に保存した。

## 実測

Rust/Cargo 1.99.1、PowerShell 7.7.0、gcc 16.2.0、clang 23.1.3、cccc 1.8.0の実体・versionを保存した。PowerShellから既存compact runnerを`-LibraryOnly`で読み込み、既存CapturedCommand helperでNodeを起動してexit 0を確認した。これはrunnerの起動確認であり、Rust library testの実行ではない。

正常7件・異常5件について、生成12・C compile 14・runtime 14の計40観測を保存し、同一入力の再比較で生stdout/stderr・exitが一致した。snapshotの加算/struct、module、参照、move、defer、条件中の通常関数`match`を含む。異常入力はmove再使用、共有参照更新、defer内return、予約名enum、colon欠落。入力・driver・oracleを含む203artifactをhashで再読込した。C実行はhosted/C11/O0、gcc/clang各一構成である。

`verify`・`compare`・`self-test`・`audit-map`は全exit 0。負対照7件と、既存manifestの上書き拒否（期待exit 1、前後hash一致）を確認した。ccccの最新JSONは1file/30functions/parse_error_count 0、`executeCases`は認知的複雑度10・循環的複雑度7。PowerShellは対応外で未計測。Rust変更はない。

完全なcommand・stdout/stderr・exitは`target/tagged-unions/task-1/verification-2026-11-11T19-52-26-083Z/`とmanifestの参照先にある。初回のPowerShell EPERMとsnapshot末尾LF差の失敗ログも保持した。後者は既存snapshot runnerのTrimEnd契約へ比較側を合わせ、将来のbaseline比較には生byte列を使う。

## 独立レビューと完了確認

実装担当とは別のfresh-context native reviewerが`kiro-review`を適用し、**APPROVED**。必須指摘なし。reviewerは58基準と40観測のcommand/streamを監査し、`verify`を再実行して203artifactを照合した。cccc・差分・変更境界・未完了marker・秘密情報検索も確認した。保存済みの比較と負対照は再利用している。補助監査の初回引用エラーはstdin方式で解消した。

親は承認済みの要件・設計・Task 1の範囲、成果物hash、実際の検証ログを読み、review endpointと一致することを確認した。完了チェックとmetadataだけを追加し、実測の対象を変更していない。

## Verification Result
- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: tagged-unions Task 1の環境起動、代表非enum互換baseline、58基準の受入対応表が完了した。
- EVIDENCE: 上記の対象版・hash・完全ログ、独立レビューAPPROVED、親の版とログ照合。
- GAPS: Task 1の必須証拠に不足なし。全compact・32構成matrix・全既存program比較・新enum受理は本単位の対象外で未実行。
- NOTES: Task 2.1へ進む。正式承認・FEATURE_GO・merge・releaseは未実施。
