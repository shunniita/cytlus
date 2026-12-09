# 最終標準検証（2026-10-12 JST）

- 対象版: `7921cf119bc24c110fc97c3b92a73e7a1e43c8c0`。コンパイラとCyan/C fixtureは `fcb76a3` と同一。main #36のCI証拠保存変更は `e40efc2` で取り込み済み。
- コマンド: `pwsh -NoProfile -File tests/run_compact.ps1`。全段を直列実行。実行用PATHを設定したwrapperは `target/run_task62.ps1`。
- 実行: 2026-10-11 16:44Z〜16:57Z（UTC）、終了コード0。
- 要約: `target/task62-compact.log`、終了コード: `target/task62-compact-exit.txt`。
- 完全ログ28件: `target/test-logs/20261011T164453816Z-d25c9e236ed74dbbbe2f1944ce7388f4/`。各段のstdout/stderrと、そこに記載されたharness・生成C実行ログを保持。`target/` はローカルのみ。
- 環境: Windows 11 x64、PowerShell 7.6.5、cargo/rustc 1.98.1、gcc 16.2.0（MSYS2）、clang 22.1.8（MSYS2）。[baseline.md](baseline.md) はPowerShell 7.6.6。他の対象処理系は同版。

| 段 | 基準成功数 | 今回成功数 | 終了コード |
|---|---:|---:|---:|
| rust | 882 | 943 | 0 |
| snapshot | 91 | 95 | 0 |
| arith | 3416 | 9564 | 0 |
| gcc-e2e | 91 | 95 | 0 |
| clang-e2e | 91 | 95 | 0 |
| gcc-e2e-o2 | 91 | 95 | 0 |
| clang-e2e-o2 | 91 | 95 | 0 |
| gcc-e2e-c23 | 1 | 1 | 0 |
| clang-e2e-c23 | 1 | 1 | 0 |
| contract | 1 | 1 | 0 |
| order-contract | 140 | 140 | 0 |
| order | 4 | 4 | 0 |
| float | 18 | 18 | 0 |
| float-release | 43 | 43 | 0 |

全14段でfailed・skipped・ignoredは0。arithは2391行×C11のgcc/clang×O0/O2=9564件。C99/C17/C23も含む16構成の検証は [matrix-2026-10-12.md](matrix-2026-10-12.md) に別途記録している。

- `cargo fmt --check`: 終了コード0、`target/task62-fmt.log`。
- `cargo clippy --all-targets -- -D warnings`: 終了コード0、`target/task62-clippy.log`。
- 両終了コード: `target/task62-checks.json`。wrapper: `target/run_task62_checks.ps1`。
- 独立レビュー: `review_44`、6.2 APPROVED。完全28ログ・件数・終了コード・基準比較・差分境界を照合。

この記録はローカル検証であり、今回のHEADのGitHub CI、人間の成果物承認、merge、releaseの証拠ではない。
