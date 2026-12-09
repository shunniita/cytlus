# Task 7.1 固定期待値とテストランナー

開始時は `feat/generic-named-types` の `248465fa705d905968094f423b062db65ee829b1` で作業ツリーはクリーン。要件・設計・タスク計画のハッシュを `spec.json` と照合した。

## 何を検査したか

型引数付きの構築から生成したCを gcc/C11/O0/hosted で実行し、26ケースの値・副作用の順序・停止位置を固定CSVと照合した。たとえば配列のコピー後に元の要素と元変数を別々に書き換える例では、変更前のコピーも読み出して値 `8339` を要求する。上下限を越える読み書きは、境界検査までの記録と停止を要求する。期待値はCytlusのソースから導いた。[期待値](../../../../tests/generic_types/cases.csv)・[検査するプログラム](../../../../tests/generic_types/matrix.cyt)

契約テストは25件成功。異なる期待値、case・laneの欠落と重複、stdout・stderr・終了コードの不一致、起動失敗、タイムアウトを検出した。独立したコピーのCSVを実行中に変更すると、26ケースすべての出力が一致しても終了コード1になった。単一構成の結果は `complete=false` になる。[契約テスト](../../../../tests/generic_types/test_matrix.ps1)

## 再現と記録

- Windows、PowerShell 7.6.6。既存のCドライバーとランナーを共有した。既存の tagged-unions 契約33件、gcc/C11/O0/hosted と clang/C23/O2/freestanding 各44件も成功。
- 実行入口は `pwsh -NoProfile -File tests/generic_types/test_matrix.ps1`。原ログは `target/generic-named-types/task-7.1/` 配下の `red.json`、`contracts-final/`、`final-commands/`、`validation.json`。変更8ファイルのハッシュは `final-source-hashes.json`、各期待値の導出は `task-brief.md`。
- cccc 1.8.0 はCの2ファイル・3関数を解析し、解析エラー0。ドライバーの `main` は変更前後とも認知的複雑度5・循環的複雑度9。PowerShellとCytlusは対象外。

## Review Verdict

- VERDICT: APPROVED
- 独立レビュー担当が26件をソースから照合し、最終8ファイルのハッシュと177組のコマンド・出力記録を監査した。必須指摘なし。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 7.1 の専用ランナー、固定期待値、失敗判定。
- EVIDENCE: 実装前の終了コード1、契約25件、実行26件、共有ランナーの回帰、独立レビューと対象ファイルのハッシュ一致。
- GAPS: 全32構成の確認はTask 7.2。正式承認と公開は保留。
