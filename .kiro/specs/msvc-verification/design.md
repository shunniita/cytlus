# 設計: MSVC での生成 C の検証

要件: [requirements.md](requirements.md)。調査の記録: [research.md](research.md)。

## Overview
e2e ランナーに MSVC を3つ目の処理系として加え、標準検証と CI で回す。あわせて、MSVC の警告レベル3で残る C4244 を生成 C から取り除き、C4101（未使用ローカル変数）はランナーの引数で外す。

### Goals
- `pwsh tests/e2e/run_e2e.ps1 -Compiler msvc` で e2e の全ケースを MSVC でコンパイル・実行し、gcc・clang と同じ形式で結果を報告する（要件 1）。
- e2e の全ケースで、MSVC の警告レベル3の警告を0件にする（要件 2）。
- 標準検証と CI（Windows）で MSVC の e2e を回す（要件 3）。

### Non-Goals
- e2e 以外のテスト群（arith・order・float・hosted-entry・snapshot）の MSVC 実行。
- 最適化の有無や規格版（C17・C23）ごとの MSVC の段。MSVC は C11・最適化なしの1構成だけ。
- 32bit・ARM64 の MSVC。

## Boundary Commitments

### This Spec Owns
- `run_e2e.ps1` の MSVC 対応（開発者環境の取り込み、系統の確認、コンパイル引数、警告の判定）。
- 境界検査付き添字の退避一時変数の型。
- ランナーが MSVC に渡す C4101 の除外（`/wd4101`）。
- 標準検証の `msvc-e2e` 段と、CI の `msvc-e2e` ジョブ。

### Out of Boundary
- gcc・clang の e2e のコンパイル引数と結果。
- e2e のケースと期待値の形式。
- 未使用ローカル変数そのものを生成しないための使用解析。

### Allowed Dependencies
- Visual Studio 2022 以降の MSVC（x64）と、同梱の `vswhere.exe`・`vcvars64.bat`。
- PR #122（負の定数の綴り）が main に入っていること。

### Revalidation Triggers
- 添字の退避と一時変数の宣言を変える変更。
- CI の Windows 実行環境の MSVC が更新されたとき（新しい警告が出うる）。

## Architecture

### Existing Architecture Analysis
- `run_e2e.ps1` は処理系の系統を `compiler_family.c.in` の前処理で確かめる。この入力は `__clang__` と `__GNUC__` しか見ない。
- コンパイル引数は gcc 形式で組み立てており、`-o` で出力名を決める。中間ファイルは処理系に任せている。
- 標準検証は段の配列を直列に実行し、各段の出力から件数を要約する（`SummaryKind = 'Case'`）。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
  R[run_e2e.ps1 -Compiler msvc] --> E[MSVC 開発者環境の取り込み]
  E --> F[系統の確認 compiler_family.c.in]
  F --> L[ケースごとの処理]
  L --> T[cytlusc で C を生成]
  T --> C[cl でコンパイル /W3 /WX]
  C --> X[実行して期待値と照合]
  RC[run_compact.ps1] -->|Windows かつ MSVC あり| R
  RC -->|それ以外| N[msvc-e2e を未実行と表示]
  CI[ci.yml msvc-e2e ジョブ windows-latest] --> R
```

### Technology Stack
- PowerShell 7（既存ランナーと同じ）、MSVC `cl`（x64）、GitHub Actions `windows-latest`。

## File Structure Plan

### Modified Files
- `tests/e2e/run_e2e.ps1` — `-Compiler` に `msvc` を加える。MSVC の開発者環境の取り込み、系統の確認、MSVC 形式のコンパイル引数、警告を失敗にする判定、ケースごとの中間ファイルの置き場所を持つ。
- `tests/test_support/compiler_family.c.in` — `_MSC_VER` を `msvc` と判定する分岐を `__clang__` の前に足す（clang-cl は `__clang__` を定義するので clang のまま）。
- `src/semantic/evaluation.rs` — 境界検査付きの `AccessIndex` 退避の型を `u64` にする。
- `tests/snapshot/expected/*.c` — 退避の型の変更に合わせて更新する。
- `tests/evaluation_order.rs`・`src/cnames.rs` のテスト — 添字の退避が `u64` になったことに合わせ、型の期待値と枠の共有の例を更新する。
- `tests/test_output_contract.ps1` — 標準検証の段の一覧に `msvc-e2e` を加え、not-run の扱いを確かめる。

C4101 を生成 C の `#pragma` で外さないのは、生成 C 全体が変わると、モジュール可用性の基準ファイルと標準ライブラリの凍結した観測（生成 C とそのハッシュ）が一致しなくなるため（2026-12-04 改訂）。
- `tests/run_compact.ps1` — `msvc-e2e` 段を加える。Windows で MSVC が見つからなければ未実行と表示する。
- `.github/workflows/ci.yml` — `windows-latest` の `msvc-e2e` ジョブを加える。

## System Flows

MSVC の1ケースの流れ:
1. `cytlusc` で `<case>.cyt` から C を生成する。標準エラーが空でなければ失敗（gcc・clang と同じ）。
2. ケース専用の作業ディレクトリで、生成 C と補助 C を `cl /nologo /std:c11 /W3 /WX /wd4101 /utf-8 /Od` でコンパイル・リンクする。`/Fe` で実行ファイル、`/Fo` で中間ファイルを作業ディレクトリへ置き、同名の `.obj` の上書きを避ける。
3. 終了値 0 以外、または出力に `warning C` があれば、コンパイル失敗として MSVC の出力を記録する（`/WX` で警告は終了値にも出る）。
4. 実行し、期待値（数値または `trap`）と照合する。

## Requirements Traceability

| 要件 | 実現する箇所 |
|---|---|
| 1.1 | `run_e2e.ps1` の MSVC 分岐（補助 C の追加、`/std:c11`） |
| 1.2・1.3 | 既存の照合処理をそのまま使う |
| 1.4 | MSVC のコンパイル失敗時の出力の記録 |
| 1.5 | 既存の件数報告と終了値 |
| 2.1 | `/WX` と `warning C` の検出 |
| 2.2 | `AccessIndex` 退避の型（C4101 は `/wd4101` で対象外） |
| 2.3 | gcc・clang の e2e と snapshot の再実行 |
| 3.1・3.2 | `run_compact.ps1` の `msvc-e2e` 段 |
| 3.3 | `ci.yml` の `msvc-e2e` ジョブ |
| 3.4 | ランナーの失敗行（ケース名と、コンパイル失敗・警告・終了値不一致の区別） |

## Components and Interfaces

### e2e ランナー（`run_e2e.ps1`）
- **入力:** `-Compiler msvc`。`-Std` は `c11` だけを受け付け、それ以外を指定したら開始前にエラーで止める。`-Opt O0` だけを受け付ける。
- **MSVC 開発者環境の取り込み:** `cl` が見つからなければ、`${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath` で VS を探し、`VC\Auxiliary\Build\vcvars64.bat` を `cmd /c` で実行した後の環境変数をこのプロセスへ取り込む。見つからなければ「MSVC が見つからない」と出力して終了値 2 で止める。
- **x64 の確認:** 環境変数 `CL`・`_CL_` を消し、`tests/test_support/msvc_x64_probe.c`（標準ヘッダを読み、`_M_X64` でなければ `#error`）を `cl /Zs` で通す。通らなければ x64 の開発者環境を取り込み直して再確認し、それでも通らなければ終了値 2 で止める。PATH に x86 の `cl` があるだけの環境や、`INCLUDE` のない環境もここで直す。
- **警告の判定:** MSVC は終了値によらず、出力に警告があればそのケースを失敗にする（`/WX` が無効にされた場合の見逃しを防ぐ）。
- **系統の確認:** `cl /nologo /EP /Tc compiler_family.c.in` の出力が `msvc` であることを確かめる。
- **失敗の区別:** 失敗行は `FAIL <case> (msvc コンパイル失敗)`・`FAIL <case> (msvc 警告 C4xxx)`・`FAIL <case> (期待=…, 実際=…)` の3種類にする。

### 標準検証（`run_compact.ps1`）
- 段 `msvc-e2e` を最後の段として置く（既存の段の並びと、それを固定した契約テストを崩さないため）。
- 実行前に、Windows であり、かつ `vswhere.exe` が MSVC を返すかを確かめる。満たさなければ段を実行せず、要約に `msvc-e2e not-run (MSVC が見つからない)` と出す。この段は合格に数えない。全体の終了値には影響させない（Linux・macOS の開発者が標準検証を回せなくなるため）。

### CI（`ci.yml`）
- ジョブ `msvc-e2e`: `runs-on: windows-latest`。checkout、Rust の stable、`pwsh -NoProfile -File tests/e2e/run_e2e.ps1 -Compiler msvc` を実行する。失敗すればジョブも失敗する。

### 生成 C
- 境界検査付き添字の退避一時変数を `u64` で宣言する。

## Error Handling
- MSVC が見つからない: ランナーは終了値 2、標準検証は not-run と表示、CI はジョブ失敗。
- 系統の確認で `msvc` 以外が出た: ランナーは開始前にエラーで止める（gcc・clang と同じ扱い）。
- ケースの失敗は、1件ごとに原因を区別して記録する。

## Testing Strategy
- **MSVC の e2e:** `run_e2e.ps1 -Compiler msvc` で127件すべて合格、警告0件（要件 1・2.1・2.2）。
- **回帰:** 標準検証の全段（gcc・clang の e2e、snapshot、arith、float など）が通ること（要件 2.3）。snapshot の差分は `AccessIndex` 退避の型だけであることを差分で確かめる。
- **退避の型:** `src/codegen/tests.rs` に、境界検査付きの添字を退避する式で一時変数が `u64` で宣言されることのテストを加える。
- **ランナーの失敗の検出:** 一時的に警告を出す C を使うテストではなく、`-Filter` で1件に絞った実行で、警告が `/WX` によって失敗になることを手元で1回確かめ、結果を検証記録に残す。
- **標準検証の not-run:** `tests/test_output_contract.ps1` で、実行できない段が `not-run (理由)` と表示され、全体を失敗にしないことを確かめる。
- **CI:** pull request で `msvc-e2e` ジョブが走り、通ることを確かめる。
