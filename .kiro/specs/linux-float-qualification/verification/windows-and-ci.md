# Windows の前後比較と CI の検証記録

2026-12-06に実行した。

## Windows の変更前後の比較（タスク6.2、要件4）

- 変更前: main `92f44caa`（worktree `target/wt-lfq-base`）
- 変更後: `impl/linux-float-qualification` の `a0593fbd`（worktree `target/wt-lfq-impl`）
- 環境: Windows 11 Home、PowerShell 7.7.0、MSYS2 UCRT64のGCC・Clang（両版で同じ）
- 実行: `pwsh -NoProfile -File .kiro/specs/linux-float-qualification/verification/compare-windows.ps1 -BaseRoot <変更前> -NewRoot <変更後> -OutDir <出力> -BaselineRecord <変更前のrunnerが作ったgcc・C11・-O2の記録>`。exit 0

| 比較項目 | 変更前 | 変更後 |
|---|---|---|
| `run_float.ps1` の終了コード | 0 | 0 |
| `run.json` の状態 | qualified | qualified |
| 18記録の状態 | すべて qualified | すべて qualified |
| `test_release.ps1 -CandidateLog` の終了コード | 0 | 0 |
| 拒否例の行（理由を含む） | 47行 | 47行すべて同じ文言で含まれる |
| CRTの観測の削除 | `CRT observation absent` | 同じ |
| ABIの観測の削除 | `runtime missing abi` | 同じ |
| 校正の不一致 | `calibration identity mismatch` | 同じ |
| 15構成 | `required 16 canonical slots cannot be covered by 15 records` | 同じ |
| 構成の重複 | `duplicate configuration hash` | 同じ |
| 基準の記録の構成識別 | `26026c75…` | 同じ |
| 基準の記録の校正の関連付け | `ae19378a…` | 同じ |

変更後の版では、同じWindows環境で次も成功した。

- `test_records.ps1 -InspectComplete -CandidateDirectory <変更後の候補>`: exit 0
- `pwsh -NoProfile -File tests/run_compact.ps1`: exit 0。`float` 18件、`float-release` 55件（Linuxの記録にだけ当てはまる13件は実行されない）、MSVCの3段を含む全段が成功

Rustのテストは `python` を起動するため、Git Bashから実行するときはuvのPython（`cpython-3.14-windows-x86_64-none`）のdirectoryをMSYS2より前に置いた。

## CI（タスク6.3、要件5.2〜5.4）

- 成功: PR #129 の head `a0593fbd` で、`float-linux` を含む6チェックが成功した。`float-linux` は2026-12-06T02:50:21Zから02:58:41Zの約8分20秒で、`float`・`float-release` が成功し、失敗時のartifact保存はskipされた。https://github.com/shunniita/newlang_to_C/actions/runs/47600241467
- 失敗: 一時branch `tmp/float-linux-failure-check`（`66247639`）で `float` 段を1構成だけの実行に差し替えた。`float` は `unverified float candidate cells=1 calibrations=1` で失敗し、`float-release` も実行されて `No unique qualified float candidate` で失敗し、ジョブは失敗した。artifact `float-linux-failure` に、途中までの候補の記録と両段のstdout・stderrのlogが入っていた。確認後にbranchを削除した。https://github.com/shunniita/newlang_to_C/actions/runs/47599883094
