# 参照テストの追加検証（2026-11-10 JST）

## 範囲

[Codex作業レビュー](codex-work-review-20261110.md)の指摘4・6を、既存テストの期待値やCSV既存行を変えず、新しいケースの追加で補った。指摘5に関連する非重複fieldと共有参照の受理も実行で確認したが、利用文書の受理例追加は未実施。

対象は`445f536c38bb715b2b862a0a789247b9b74b7ea0`に本記録と同じcommitのテスト差分を加えた作業ツリー。compiler source・Cargo設定・既存60ケースの入力、期待値、trace・CSVの8列構成は変更していない。CSV、既存Cytlus fixture、Rust契約テストは元の内容がそのまま先頭に残ることをHEADと比較した。harnessは新規関数の宣言・登録のみを追加し、runnerは件数を60から66へ更新した。

## 追加ケース

- `value_parameter`: 値の仮引数から`&T`を作り、値とtraceがともに-8となる。
- `separate_fields`: 同じstructの異なるfieldへ`&mut`と`&`を渡す。結果10、traceは更新後の10と更新していない9。
- `shared_alias`: 同じ値に対する2つの`&`を同時に渡す。結果12、traceは6;6。
- `module_order_valid`: 呼び出し元の添字評価10、後続引数20、module内の更新関数30、module内の読取関数40の順。結果27。
- `module_order_negative` / `module_order_length`: 添字-1と配列長3で停止し、traceは10のみ。後続引数とmoduleのcalleeを実行しない。

Rust契約テストも2件追加し、値仮引数の共有参照・重複する共有参照・異なるfieldの可変／共有参照の受理を検査した。Rust側の受理検査はparserと意味検証であり、生成Cの実行は下記matrixで確認した。

## 今回の実測

Windows、PowerShell 7.6.9、gcc 16.2.0、clang 23.1.3。process PATHの先頭は`C:\msys64\ucrt64\bin`。1担当が各検証を直列実行した。

- `cargo test --locked --test second_class_references`: 31成功、失敗・ignored 0、exit 0。
- `cargo fmt --all -- --check`: exit 0。
- `pwsh -NoProfile -File tests/references/run_matrix.ps1`: 66ケース×gcc/clang×C99/C11/C17/C23×O0/O2、hosted 1,056・freestanding 1,056の計2,112実行。2,115観測、失敗0、exit 0。
- `cargo clippy --all-targets -- -D warnings`: exit 0。
- `git diff --check`: exit 0。

完全ログ: `target/reference-additions-20261110/`（`tested.diff`、Rust・fmt・matrix・clippyログと終了コード）。matrixの各command、stdout/stderr、入力hash、生成C、summaryは`target/test-logs/references/20261109T224925542Z-49304/`。Rust契約ファイルのSHA-256は`0c159a6f977846591879599ef5eb39942034e9a78b73a598daae6d02ddbfd12d`。

独立した読み取りレビューでも追加6ケースの期待値・順序・停止条件と既存60行の保持を確認し、指摘なし。reviewerはテストを再実行せず、実行結果の確認は上記ログによる。

## 残件と判定の境界

- 指摘1: 現行版での標準14段、`d6188b2`版binaryとのE2E比較、関連matrixの対象版照合は未完了。本実測は参照targetと参照matrixの証拠であり、全体検証の代替ではない。
- 指摘2: CSV末尾3列の整理は保留。今回、既存行・列の削除や期待値の変更は行っていない。
- 指摘3: tech.mdのCI記述の同期は未実施。
- 指摘5: 利用文書の受理例追加は未実施。追加したのは契約・実行テスト。
- 指摘7: negative.py・docs.pyのrepository内への移設と再実行可能化は未実施。
- 指摘8: 過去commitの題や無関係なroadmap行は変更していない。roadmapの16構成という記述は現CIと一致するため、旧記述へ機械的に戻すべきではない。

今回は追加テストのFIX／TEST_OR_BUILDを検証した。feature全体の新しいGO、正式な要件・設計・タスク承認、merge、releaseを意味しない。過去の検証記録を今回の実測へ読み替えない。
