# 3.3 回帰と統合検証

[受入表](../acceptance-tests.md)で承認対象の13基準を検証入口と照合した。`checked_add` は同梱moduleの出所と実引数の型を検査し、標準 `Option` を返す内部の通常関数へ接続する。C生成・評価順・到達可能性には既存の経路を使う。[実装入口](task-1.1.md)・[公開契約](task-1.2.md)・[実行結果](task-2.2.md)

## Windows標準セット

対象はクリーンな `34000045a53e4e1ab0e4e9bfebc0338d16ce7be3`。MSYS2 UCRTとPowerShell 7.7で `cargo build --locked --release` と `pwsh -NoProfile -File tests/run_compact.ps1` を実行した。標準14段はすべて終了0。Rustは1,552件成功・ignored 0、snapshotは122件、算術は9,564件。評価順のハーネス検証は140件、C11の既存実行は4構成、浮動小数候補とrelease検査は18件と47件が成功した。原本は `target/test-logs/20261120T165901773Z-2d5f94b13b464af6974fb1153a6cd8f0/`。

専用matrixは全32構成で480観測が固定値と一致し、加算だけの別入力は全32構成で停止ハンドラーをリンクせずに終了42。[全構成の原本](task-2.2.md)

## 関連する回帰

| 実行入口 | 結果と原本 |
|---|---|
| `tests/standard_option_result/run_matrix.ps1` | 全32構成160観測、終了0。`target/test-logs/standard-option-result/matrix-20261120T171554202Z-c777618067464bb0a4f9556588449427/` |
| `tests/modules/run_matrix.ps1` | 198観測、終了0。`target/test-logs/modules/20261120T171608078Z-13140/` |
| `tests/generic_types/run_matrix.ps1` | 全32構成832観測、終了0。`target/test-logs/generic-types/matrix-20261120T171722408Z-543cc6086d4f42a1b13cdee5b73ca67d/` |
| `tests/tagged_unions/run_matrix.ps1` | 全32構成1,408観測、終了0。`target/test-logs/tagged-unions/matrix-20261120T171751828Z-111d3dd5b40e483a8510765ce8f81c7b/` |
| `python -B tests/generic_types/compatibility.py compare <保存した候補compiler>` | 非genericの636観測で生成C・診断・実行結果が一致し、終了0。`target/generic-named-types/task-1/compare-20261120T171833882830Z/` |
| `python -B tests/generic_types/docs.py` | 受理5例・拒否13例、41コマンド、終了0。`target/test-logs/generic-types/docs-20261120T172023316837Z-2bf89dc125854d1fb04ba26fae53ec15/` |
| `python -B tests/tagged_unions/docs.py` | 受理4例・拒否9例、29コマンド、終了0。`target/test-logs/tagged-unions/docs-20261120T172025240462Z-57223e8243a548acb10aa565a1263658/` |
| `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings` | どちらも終了0。`target/checked-addition/integration/` |

標準型matrixの生成Cは開始版 `30f70cd` と比較して、hostedの6,651バイト、freestandingの6,670バイトがそれぞれ一致した。コンパイラと入力のSHA-256、生成Cと診断は `target/checked-addition/integration/std-byte/`。新しい呼び出しを含まないほかの7入力でも、両profileで終了値とC・診断を照合した。[互換性比較](task-1.2.md)

実行対象の `src`、`tests`、`tools`、`Cargo.toml`、`Cargo.lock` は標準セットの対象版から統合候補まで同一。変更対象の認知・循環的複雑度は1.1、1.2、2.1に保存した。利用文書の例はgccとclangの両profileで実行し、CIの専用stepとログ1,658ファイルの圧縮・復元も検査した。[利用例](task-3.1.md)・[CIと証拠保存](task-3.2.md)

## GitHubでの状態

2026-11-21 JSTの読み返しで `origin/main` は `8143dad`、`feat/generic-named-types` の公開版は `248465f`。`feat/standard-option-result`、`feat/checked-addition`、`fix/evidence-windows-paths` はローカルにある。今回の作業ブランチのGitHub Actions実行一覧は空。正式承認と公開は保留。実機bare-metalは未確認。原本は `target/checked-addition/integration/remote-readback.txt` と `remote-checked-runs.json`。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.3
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14段、専用32構成、既存の4matrix、非generic比較、実行文書、fmt/clippyはすべて終了0。原本と承認対象の照合は `target/checked-addition/integration/audit.json`。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。独立レビューの `cccc 1.8.0 --no-cache` は対象9ファイル・1,036関数・解析エラー0。標準セットを実行した `3400004` から候補まで、`src`、`tests`、`tools`、Cargoの差分が無いことを確認した。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED。[1.1のREDと実装後の検証](task-1.1.md)
- FINDINGS: 修正必須の指摘なし。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューは開始版 `30f70cd` から候補 `f020b72` までの実装と13項目の証拠を確認した。正式承認は保留。

## Validation Report

- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14段、専用32構成480観測、停止入口なしの32構成、関連回帰はすべて終了0。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Smoke boot: PASS。公開CLIで生成したCをgccとclangでビルドし、固定値と終了値を両profileで確認した。
- INTEGRATION:
  - Cross-task contracts: loaderの同梱版ID、標準型の宣言ID、内部の通常関数IDを接続する。
  - Shared state consistency: コンパイルごとに分離したsourceとmoduleの情報を使う。
  - Boundary audit: CLEAN。通常の呼び出し計画・到達可能性・C出力を使用する。
- COVERAGE:
  - Requirements mapped: 13/13
  - Coverage gaps: なし。
- DESIGN:
  - Architecture drift: なし。
  - Dependency direction: 同梱元の確認から型検査、既存の呼び出し計画へ進む。
  - File Structure Plan vs actual: 一致。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし。全7実行単位を完了した。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: FEATURE_GO
- CLAIM: `checked-addition` のローカル技術検証に合格した。
- EVIDENCE: 承認対象3文書のハッシュ、全7実行単位、標準14段と関連回帰、公開CLI・両profileの実行を確認した。統合開始版と対象版、コマンド、raw logsはこの文書と `target/checked-addition/integration/audit.json`。
- GAPS: GitHub Actionsと実機bare-metalの実行は未確認。正式承認と公開は保留。
- NOTES: 独立統合レビューの対象版と一致する範囲で技術的GOを記録した。

GOを記録したロードマップでも、ジェネリック型の実行文書41コマンドとタグ付きunionの29コマンドが成功し、両方とも終了0。原本は `target/test-logs/generic-types/docs-20261120T172921970991Z-113f9c847bbc4690bc13ee0046d26e22/` と `target/test-logs/tagged-unions/docs-20261120T172924031610Z-e198887e93314ff4b2b9c2e8f7180be7/`。
