# 3.3 回帰検証と統合レビュー

[受入表](../acceptance-tests.md)で15基準を検証入口と照合した。減算と符号反転は同梱moduleの出所、標準 `Option` の宣言ID、通常の値呼び出しを加算と共有する。C生成器、標準型の本文およびloaderの探索規則は既存のまま。選ばれた演算の内部関数から、通常の評価順・所有権・到達可能性へ接続する。[実装入口](task-1.1.md)・[型と名前](task-1.2.md)

## Windows標準セット

対象コードは `e0ceddf`。MSYS2 UCRTとPowerShell 7.7で `cargo build --locked --release` と `pwsh -NoProfile -File tests/run_compact.ps1` を実行した。標準14段すべて成功し、終了0。Rustは1,559件成功・ignored 0、snapshotは122件、算術は9,564件。既存評価順のハーネスは140件、C11の評価順は4構成、浮動小数候補とrelease検査は18件と47件が成功した。原本は `target/test-logs/20261120T180750260Z-48cb85c674a748abb727bdc7ebf9978f/`。

専用matrixは32構成、768観測が一致した。8ビット減算各65,536組とi8反転256値を各構成で確認した。引数側の停止はtraceと停止入口を照合し、演算のみの別入力は停止入口なしで32構成とも終了42。[全32構成](task-2.2.md)

## 既存入力と比較

開始版 `bd24f7b` と、標準型matrixの生成Cはhostedの6,651バイト、freestandingの6,670バイトが一致した。加算matrixの生成Cも、それぞれ18,977バイト、18,996バイトが一致した。原本とcompiler・入力のSHA-256は `target/checked-subtraction/integration/std-byte/` と `add-byte/`。既存の診断・生成C・終了値24観測も一致し、加算だけの失敗で公開SourceMapの表示名を維持した。[1.2](task-1.2.md)

利用文書の例はgccとclangの両profileで実行し、CIの専用stepと原本2,522ファイルの圧縮・復元を検証した。[利用例](task-3.1.md)・[CIと証拠保存](task-3.2.md)

| 実行入口 | 結果と原本 |
|---|---|
| `tests/standard_option_result/run_matrix.ps1` | 32構成160観測、終了0。`target/test-logs/standard-option-result/matrix-20261120T182409848Z-2912ea7abf86444a92264dafecc42adc/` |
| `tests/checked_addition/run_matrix.ps1` | 32構成480観測、終了0。`target/test-logs/checked-addition/matrix-20261120T182424381Z-c09e05bfc5cd4aabbea6024d665467f8/` |
| `tests/modules/run_matrix.ps1` | 198観測、終了0。`target/test-logs/modules/20261120T182445686Z-56676/` |
| `tests/generic_types/run_matrix.ps1` | 32構成832観測、終了0。`target/test-logs/generic-types/matrix-20261120T182559158Z-2899dc13e2f544a8a182481121a6c5be/` |
| `tests/tagged_unions/run_matrix.ps1` | 32構成1,408観測、終了0。`target/test-logs/tagged-unions/matrix-20261120T182628072Z-a19867ba47b3412ab0340495a6106802/` |
| `python -B tests/generic_types/compatibility.py compare <保存した候補compiler>` | 非genericの636観測で生成C・診断・実行結果が一致し、終了0。`target/generic-named-types/task-1/compare-20261120T182711539351Z/` |
| `python -B tests/generic_types/docs.py` | 受理5例・拒否13例、41コマンド、終了0。`target/test-logs/generic-types/docs-20261120T182905791372Z-f5dd112f24e748f5a44fc675426b73bc/` |
| `python -B tests/tagged_unions/docs.py` | 受理4例・拒否9例、29コマンド、終了0。`target/test-logs/tagged-unions/docs-20261120T182908624016Z-9f1c246a31ff4218a7b69b8684549df7/` |
| `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings` | 両方終了0。`target/checked-subtraction/integration/` |

標準セットを実行した `e0ceddf` から統合候補 `d20fe69` まで、`src`、`tests`、`tools`、`Cargo.toml`、`Cargo.lock` は同一。承認対象文書3点の正規化ハッシュ、専用32構成と実行物、compiler、受入表15基準を照合した。原本は `target/checked-subtraction/integration/audit.json`。

## GitHubでの状態

2026-11-21 JSTの読み返しで `origin/main` は `8143dad`、`feat/generic-named-types` の公開版は `248465f`。標準型、検査付き加算、減算・符号反転、Windowsの証拠パス修正の各作業ブランチはローカルにある。減算・符号反転のGitHub Actions実行一覧は空。実機bare-metalの実行は未確認で、正式承認と公開は保留。原本は `target/checked-subtraction/integration/remote-readback.txt` と `remote-checked-runs.json`。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.3
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14段、専用32構成768観測、停止入口のない別入力32構成および関連回帰10項目は終了0。原本の監査も終了0。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。`git diff --check` は終了0。独立レビューの `cccc 1.8.0 --no-cache` は対象8ファイル・1,015関数・解析エラー0、終了0。`type_checked_operation` は認知11・循環12。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED。1.1と1.2の原本を再利用した。
- FINDINGS: 修正必須の指摘なし。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューは15基準、型検査から通常の呼び出し計画へ至る境界、既存加算と標準型の互換性を確認した。

## Validation Report

- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS。標準14段、専用32構成768観測、停止入口なしの32構成、関連回帰はすべて終了0。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Smoke boot: PASS。公開CLIで生成したCをgccとclangでビルドし、固定値と終了値を両profileで確認した。
- INTEGRATION:
  - Cross-task contracts: loaderの同梱版ID、標準型の宣言ID、内部の通常関数IDを接続する。
  - Shared state consistency: コンパイルごとに分離したsourceとmoduleの情報を使う。
  - Boundary audit: CLEAN。通常の呼び出し計画・到達可能性・C出力を使用する。
- COVERAGE:
  - Requirements mapped: 15/15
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
- CLAIM: `checked-subtraction-negation` のローカル技術検証に合格した。
- EVIDENCE: 承認対象3文書のハッシュ、全7実行単位、標準14段と関連回帰、公開CLI・両profileの実行を確認した。統合開始版と対象版、コマンド、raw logsはこの文書と `target/checked-subtraction/integration/audit.json`。
- GAPS: GitHub Actionsと実機bare-metalの実行は未確認。正式承認と公開は保留。
- NOTES: 独立統合レビューの対象版と一致する範囲で技術的GOを記録した。

GOを反映したロードマップで実行文書を再検証した。ジェネリック型の41コマンドとタグ付きunionの29コマンドは終了0。原本は `target/test-logs/generic-types/docs-20261120T183313026265Z-9ffda4873abd42e7b164586861640221/` と `target/test-logs/tagged-unions/docs-20261120T183315128461Z-45dcf2ae00dd48adac4608da71163708/`。
