# Linux（WSL2）での検証記録

対象: ブランチ `impl/linux-float-qualification` の `42895639`。2026-12-06に実行した。

## 実行環境（タスク1.1）

| 項目 | 値 |
|---|---|
| OS | Ubuntu 26.04.1 LTS（WSL2、kernel `6.18.58.1-microsoft-standard-WSL2`） |
| CPU | AMD Ryzen 7 9700X 8-Core Processor（`fma` あり） |
| glibc | 2.43（`Ubuntu GLIBC 2.43-2ubuntu2.7`） |
| PowerShell | 7.7.0 |
| objdump | GNU Binutils for Ubuntu 2.46 |
| env | uutils coreutils 0.10.0 |
| C compiler | gcc 14.3.0、clang 18.1.8（CIと同じく `gcc`・`clang` の名前で選ぶ。どちらも `-std=c23` を受け付ける） |
| Rust | 1.100.1 |

Windowsの前後比較の基準は、main `92f44caa` のworktreeでWindowsのランナーが作った `gcc`・C11・`-O2` の記録（通常構成と校正の2件とも `qualified`）。

## 結果

| 確認 | コマンド | 結果 |
|---|---|---|
| 1構成（タスク2.1、2.2） | `run_float.ps1 -Compiler gcc -Standard c11 -Opt O2` | 通常構成495観測・校正365観測、両記録 `qualified`。hostとCランタイムが設計どおり記録された |
| 完全な候補（タスク2.3） | `run_float.ps1` | exit 0、281秒。16構成と校正2件がすべて `qualified`、候補の概要行は `qualified float candidate cells=16 calibrations=2` の1行だけ |
| 記録の自己検査（タスク4.1） | `test_records.ps1`、`test_records.ps1 -InspectComplete -CandidateDirectory <候補>` | ともにexit 0 |
| Release受入の自己検査（タスク3.x、4.2） | `test_release.ps1 -CandidateLog <float.stdout.log>` | exit 0、68件すべてPASS（実際の `-Release` の正常例、Linuxの拒否例8件、OSの混在2件、構成識別の2件を含む） |
| 標準検証（タスク6.1） | `pwsh -NoProfile -File tests/run_compact.ps1` | exit 0、793秒。`float` 18件、`float-release` 68件を含む全段が成功。MSVCの3段はWindows以外のため not-run |
| workflowの検査（タスク5.1） | `actionlint .github/workflows/ci.yml`（1.7.7） | exit 0 |

標準検証の完全なlogはWSL2の `~/src/newlang_to_C/target/test-logs/20261206T022340488Z-82628e5363e5458d90a6981844640dea/` にある。

## Linuxで理由が変わる既存の拒否例

- `empty evidence`: Windowsでは観測数の不足（`empty/incomplete evidence`）、Linuxでは `Linux runtime observation missing: runner.numeric-elf-needed`。設計どおり、Linuxの必須観測を総件数より前に確かめるため。
- `external artifact path`: 最初の実装では、書き換え先がLinuxのhostの原本になり、本来の検査より前に拒否されていた。書き換え先をhostの原本以外に直し、Linuxでも成果物の一覧の検査で拒否されることを確かめた（`42895639`）。
