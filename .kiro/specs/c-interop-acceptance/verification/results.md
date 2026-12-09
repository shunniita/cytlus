# 検証記録（タスク5.1、5.2）

対象: `impl/c-interop-acceptance` の `22f7479b`。2026-12-06に実行した。

## 固定した宣言

`tests/c_interop/library/cia.h` と `cia_export.h` が、`design.md` のコードブロックと一字一句一致することをdiffで確かめた。`cia.c` は振る舞いの表のとおり（`cia_count_up` は `i < to`、`cia_divide` の失敗で出力引数を書き換えない、ハンドルの生存数、登録前の `cia_dispatch` は-1）。

## Windows（タスク5.1）

- 環境: Windows 11 Home、PowerShell 7.7.0、MSYS2 UCRT64のGCC・Clang64のClang、Visual Studio 2026のMSVC
- `pwsh -NoProfile -File tests/run_compact.ps1`: exit 0。全段成功
  - `c-interop`: 44件（gcc・clang × C11 × `-O0`・`-O2` × 11シナリオ）
  - `msvc-c-interop`: 11件
- `export_handwritten` だけが必須の成功、ほかの10件は保留（9件は変換の段階、`export_generated` はヘッダー生成の段階）
- Rustのテストは `python` を起動するため、uvのPythonのdirectoryをMSYS2より前に置いた

## WSL2 Ubuntu 26.04（タスク5.1）

- 環境: gcc 14.3.0、clang 18.1.8（`gcc`・`clang` の名前で選ぶ）、PowerShell 7.7.0
- `run_acceptance.ps1 -Compiler gcc,clang -Std c99,c11,c17,c23 -Opt O0,O2`: exit 0、`必須: 成功 16 失敗 0  保留: 160  判定できない: 0  退役: 0`、`合計: 176  PASS: 176  FAIL: 0  SKIP: 0`
- `pwsh -NoProfile -File tests/run_compact.ps1`: exit 0、787秒。`c-interop` 44件を含む全段が成功し、`msvc-c-interop` は「Windows 以外の環境」で未実行

## CI（タスク5.2）

- 成功: PR #131 の head `22f7479b` で6チェックが成功した。Ubuntuの `test` ジョブは16構成、Windowsの `msvc-e2e` ジョブはMSVCの1構成を実行した
  - https://github.com/shunniita/newlang_to_C/actions/runs/47624657175
  - https://github.com/shunniita/newlang_to_C/actions/runs/47624665334
- 失敗: 一時branch `tmp/c-interop-failure-check`（`a19bd4f1`）で、`export_handwritten` の期待する終了コードを7に変えた。https://github.com/shunniita/newlang_to_C/actions/runs/47624698072
  - Ubuntu: `C interop acceptance` のstepが失敗し、既存の `test-logs` artifactに、各構成の `export_handwritten` の各段階のlogと `verdict.json` が入っていた
  - Windows: `MSVC C interop acceptance` のstepが失敗し、`msvc-c-interop-failure-logs` artifactに、各段階のlogと `verdict.json`（`required-failed`、`program: expected exit 7, actual 0`）が入っていた
  - 確認後にbranchを削除した
