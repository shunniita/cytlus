# bitwise-logic-operators 統合検証

検証対象の実装: `b4484671d5807821de48b89696d9700133cc5f15`（最終レビューでの修正を含む）。CIの対象は `cf038e68cb31c56eff8cc511fc4150b4e57c440d` で、`src/` と `tests/` は `b448467` と同じ。2026-09-24〜25に実施した。
完了記録の更新は、文書と進捗メタデータだけで、対象コード・テスト・CI設定には変更を加えない。

## Validation Report

- DECISION: GO
- MECHANICAL_RESULTS:
  - Tests: PASS。標準検証 `pwsh -NoProfile -File tests/run_compact.ps1` は終了コード0（run-id `20260924T151351139Z-a45821eaefe940d693536740f04ec487`、対象 `b448467`）。Rust 695、snapshot 77、算術3,416、gcc/clangのE2E（O0/O2）各77、C23名前検証各1、出力契約1、float 18、float-release 43で、失敗・SKIPなし。
  - 指定CI: PASS。[run 36019847710](https://github.com/shunniita/newlang_to_C/actions/runs/36019847710) は対象SHA `cf038e6` と一致し、Ubuntu 24.04 / GCC 14 / Clang 18のC11/C23 × O0/O2全8構成で算術6,832、E2E 616（77×8）が成功した。手元のC99/C17を含む詳細は[7.2の記録](verification/task-7.2.md)。
  - Build / fmt / clippy: PASS。CIと手元で `cargo clippy --all-targets -- -D warnings` の警告0。
  - TBD/TODO grep: CLEAN。対象差分に追加されたTBD/TODO/FIXME/HACK/XXXはない。
  - Secrets grep: CLEAN。
  - Smoke boot: PASS。cyancがfixture 74〜77をCへ変換し、16構成で生成Cをコンパイル・実行した。値fixtureの正常終了と、停止fixtureの異常終了を区別できた。
- INTEGRATION:
  - Cross-task contracts: PASS。字句 → 構文 → 型検査と計画の記録 → 名前の割当て → comma形のC式 → helper本文の接続を確かめた。計画のsiteキー（式全体のSpan）は型検査・名前割当て・C生成で共通。helperの整列と重複除去は名前割当てとC生成で一致する。helper生成器はC生成と算術harnessで同じものを使う。
  - Shared state consistency: PASS。BitwisePlanの書き手は型検査（ArithmeticTable）だけで、読み出しの契約はArithmeticTable・SemanticModel・ValidatedProgramで同じ。checked／float計画とsiteを共有しない。
  - Boundary audit: PASS。`src/ast.rs`、`src/codegen/arithmetic.rs`、`src/creserved.rs`、既存73件のfixtureと期待Cは変わっていない。`eval_integer_const` と負数リテラルの認識範囲も変わっていない。helper局所名の共有はユーザーが追認した（spec.json `approvals.design.amendments`）。
- COVERAGE:
  - Requirements mapped: 59/59受入基準（6/6節）。
  - Coverage gaps: なし。統合検証の中で、型不一致（1.5）とbool拒否（1.9）の検査を二項3演算子すべてへ広げた。3.8のC99/C17、5.3・5.5の実行時確認は、設計の検証方針どおり、手元の追加確認と生成形のテストで満たす。
- DESIGN:
  - Architecture drift: なし。
  - Dependency direction: 違反なし。`src/codegen/bitwise.rs` は共有型と割当て済みの名前だけを受け取り、意味解析の内部を参照しない。
  - File Structure Plan vs actual: 一致。新規は `src/codegen/bitwise.rs`、`tests/bitwise_checks.rs`、fixture 74〜77とその期待C。
- OWNERSHIP: LOCAL
- UPSTREAM_SPEC: N/A
- BLOCKED_TASKS: なし。全16サブタスクが完了した。
- REMEDIATION: 必須の修正なし。

## 検証の経過

- 最初の統合検証（2026-09-24、コード `9e3c1b5`、CI run 35930816259）でGOと判定した。
- その後、code-review・kiro-review・ponytail-review・mino系の4観点で最終レビューを行った。正しさの問題は0件で、文書・コメント・記録の不整合、動作を変えない簡素化、テストとharnessの整理を `98d1d16` と `b448467` で反映した。修正後の再レビューはAPPROVED。
- 修正で製品コードが変わったため、標準検証・CI・手元のC99/C17行列を修正後の版で取り直した。上のReportはその結果である。
- RED証拠は [verification/red-evidence.md](verification/red-evidence.md) に記録した。2.1・4.2・4.3のREDは、実装後に変更を一時的に戻して再現したもの。
