# Design Document: linux-float-qualification

## Overview

浮動小数点のtarget認定（認定ランナー `tests/float/run_float.ps1` とRelease受入 `tests/float/FloatRelease.psm1`）を、Windows x64に加えて対象Linux構成（数値検証の実行fileがglibcへ動的にリンクするLinux x86_64）でも通せるようにする。Linuxの記録には、distribution・kernel・CPU・LP64・実際に読み込んだglibcを記録し、構成識別に反映する。Ubuntu CIには、`float`・`float-release` を実行する別ジョブを加える。

### Goals

- 対象Linux構成で、通常16構成と校正2件の候補が `qualified` になる（要件2）
- Release受入が、対象Linux構成の完全な候補を受け入れ、観測の欠落・不一致・OSの混在・対象外の環境を理由付きで拒否する（要件3）
- Windows x64の記録の形、構成識別、受入条件が変わらない（要件4）
- Linuxの標準検証とUbuntu CIで2段が成功する（要件5）

### Non-Goals

- 認定記録の `tests/float/qualification/` への掲載と、対応一覧の公開
- あるOSで作った記録を、別のOSでRelease受入にかけること
- 数値検査、固定oracle、校正の合格条件、Cytlusコンパイラ本体の変更

## Boundary Commitments

### This Spec Owns

- 記録からplatform（`windows-x64` または `linux-x86_64-glibc`）を決める規則と、platformごとの差の表
- 認定ランナーでのLinuxの実行環境とCランタイムの観測、その記録の形
- 構成識別（configurationHash）へのLinuxのCランタイムの反映
- Release受入のplatform別の検査と、platformの混在の判定
- 認定の自己検査（`test_records.ps1`、`test_release.ps1`）のLinux対応
- Ubuntu CIの `float-linux` ジョブ
- `tests/float/README.md` のLinuxの手順

### Out of Boundary

- 数値検査・停止・literal・括弧・Unitの検査内容、固定oracle、校正の合格条件（`c-target-fidelity` が所有）
- 共通のコマンド実行ヘルパー `tests/test_support/CapturedCommand.psm1`
- 標準検証 `tests/run_compact.ps1` の段の構成（変更しない。Linuxで2段が成功することは、ランナーと受入の変更で満たす）
- 既存のUbuntu `test` ジョブとWindowsのジョブ
- 記録の掲載先、記録の作り直しの運用、別OSでの受入

### Allowed Dependencies

- PowerShell 7.5以上、`objdump`（binutils）、`env`、glibcの `LD_DEBUG`、`/proc/cpuinfo`、`/proc/sys/kernel/osrelease`、`/etc/os-release`
- 既存の `Invoke-CapturedCommand`、`Write-FloatMeasurement`、`Get-FloatHash`、`Convert-FloatArtifactPath`
- GitHub Actionsの `ubuntu-24.04` runner、`dtolnay/rust-toolchain`、`actions/upload-artifact`

### Revalidation Triggers

- `c-target-fidelity` の記録の必須項目や校正の条件が変わったとき
- 記録の掲載を始めるとき（別OSでの受入、`compiler.executable` の絶対pathの扱いを見直す）
- 対象platformを増やすとき（AArch64、musl、静的リンクなど）
- `run_compact.ps1` の `float`・`float-release` 段の引数や制限時間が変わったとき（CIジョブも合わせる）

## Architecture

### Existing Architecture Analysis

認定ランナーは、構成ごとのcell directoryで数値・停止・literal・括弧・Unitの各suiteを `Invoke-CapturedCommand` 経由で実行し、すべての起動を観測（measurement）として記録する。記録 `record.json` には、観測から導いた `runtime.host`、`runtime.abi`、`runtime.cRuntime`、`runtime.floatingFormat` を書く。Release受入の `ReadRecord` は、記録の値を観測の原本と照合し直し、構成識別を再計算する。OSの前提は、CPU名の取得、Cランタイムの観測、受入の固定値（OS名、LLP64、DLL名、観測数、拡張子）に散っている（research.mdの表）。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    subgraph Runner[認定ランナー run_float.ps1]
        H[host観測] --> C[Cランタイム観測]
        C --> R[record.json]
    end
    P[FloatRecord.psm1<br/>Get-FloatRecordPlatform<br/>platform表<br/>構成識別] 
    Runner --> P
    subgraph Release[Release受入 FloatRelease.psm1]
        G[platformの混在と16 slot] --> RR[ReadRecord<br/>platform別の検査]
    end
    Release --> P
    R --> Release
    CI[ci.yml float-linux] --> Runner
    CI --> T[test_release.ps1] --> Release
```

platformの判定と差の表は `FloatRecord.psm1` だけが持ち、ランナー、受入、自己検査はそれを参照する。

### Technology Stack

| 層 | 選択 | 役割 |
|---|---|---|
| ランナー・受入 | PowerShell 7.5以上（既存） | 記録の作成と検査 |
| 動的依存 | `objdump -p`（既存のWindowsと同じ） | ELFの `NEEDED` の取得 |
| 読み込んだlibc | glibcの `LD_DEBUG=libs`、`env` で指定 | ローダーが実際に読み込んだpath |
| glibcの版 | 読み込んだ `libc.so.6` の実行 | 版の表示 |
| CI | GitHub Actions `ubuntu-24.04` | 別ジョブでの実行 |

## File Structure Plan

### Modified Files

| File | 変更 |
|---|---|
| `tests/float/FloatRecord.psm1` | `Get-FloatRecordPlatform`、platform表 `$FloatPlatforms`、`Get-FloatRecordConfiguration` へのLinuxのCランタイムの追加 |
| `tests/float/run_float.ps1` | Linuxのhost観測（CPU、kernel、distribution）、LinuxのCランタイム観測、Windows以外での例外の削除、platformの判定 |
| `tests/float/FloatRelease.psm1` | `ReadRecord` のplatform別検査（host、ABI、Cランタイム、必須観測、観測数、拡張子）、`Test-FloatRelease` のplatformの混在の判定 |
| `tests/float/test_records.ps1` | 完全な記録の検査をplatform表に合わせる |
| `tests/float/test_release.ps1` | 区切り文字と拡張子のOS対応、Linux用の拒否例、OS混在の拒否例 |
| `.github/workflows/ci.yml` | `float-linux` ジョブの追加 |
| `tests/float/README.md` | Linuxの手順、必要なツールと版、FMAの前提、古いLinuxの記述の更新 |

リポジトリに新しいfileは作らない。このうち `run_float.ps1` と `FloatRecord.psm1` は認定の入力（`run_float.ps1:31-32` の一覧）に含まれるため、変更後は入力のhashが変わり、既存のローカル候補は再作成が必要になる。`run_numeric.ps1`（実行file名のOS対応は済み）と `CapturedCommand.psm1`（順序付き引数を渡せる）は変更しない。

Windowsの前後比較に使うscriptは、検証記録として `.kiro/specs/linux-float-qualification/verification/` に置く。

## System Flows

### Linuxの記録の作成

```mermaid
sequenceDiagram
    participant R as run_float.ps1
    participant N as numeric実行file
    participant L as 読み込んだlibc.so.6
    R->>R: /etc/os-release, /proc/sys/kernel/osrelease, /proc/cpuinfo を cell の host/ へ写して読む
    R->>N: objdump -p (runner.numeric-elf-needed)
    R->>N: env LD_DEBUG=libs numeric format (runner.numeric-libc-loader)
    R->>L: 引数なしで実行 (runner.libc-version)
    R->>R: cRuntime を作り、configurationHash を計算
```

### Release受入

1. 渡されたdirectory（1回の実行の候補）の各 `record.json` の見出しと、各記録が参照する校正記録の見出しを読み、構成識別の重複とplatformを確かめる。platformが決まらない記録は拒否する（要件3.5）。platformが2種類以上あれば、個別の検査に進まずOSの混在を理由に拒否する（要件3.4）
2. 各記録を `ReadRecord` で検査する。Windowsは既存の検査を同じ順序で行う。Linuxはplatform表に従い、host・ABI・Cランタイム・必須観測・観測数・拡張子を確かめる
3. 16 slotを数え、すべて揃えば受け入れる（既存どおり）

1つのdirectoryには1つのplatformの記録だけを置く。v0.1.0のrelease作業で両OSの記録を掲載するときは、platformごとに別のdirectoryへ置き、それぞれをRelease受入にかける（Revalidation Triggers）。

## Requirements Traceability

| 要件 | 内容 | 担う箇所 |
|---|---|---|
| 1.1 | Linuxの必須観測を記録 | `run_float.ps1` のhost観測とCランタイム観測、`LinuxRuntime` の形 |
| 1.2 | 実際に使ったglibcの版 | `runner.numeric-libc-loader` と `runner.libc-version` |
| 1.3 | 観測の欠落で `unverified` | `run_float.ps1` の観測失敗の理由 |
| 1.4 | glibcへの動的リンクがない場合 | `NEEDED` に `libc.so.6` がないときの理由 |
| 1.5 | WSL2のkernelの版 | `runtime.host.kernel` |
| 1.6 | Cランタイムの違いで別構成 | `Get-FloatRecordConfiguration` の `linuxRuntime` |
| 2.1 | 通常構成と校正の検査 | 既存の検査をそのまま使う（変更なし）、Linuxでの実行 |
| 2.2 | 通常構成の `qualified` | 既存の状態判定（`run_float.ps1:269-280`、校正の関連付け） |
| 2.3 | OSだけを理由にしない | `run_float.ps1:204` の例外の削除 |
| 2.4 | 失敗した検査の理由 | 既存の状態判定 |
| 2.5 | 校正の欠落・不合格・不一致 | 既存の関連付け（`run_float.ps1:313-344`） |
| 2.6 | 候補全体の `qualified` | 既存の判定（`run_float.ps1:346`） |
| 3.1 | Linuxの候補の受け入れ | `ReadRecord` のplatform別検査 |
| 3.2 | 必須観測の欠落・不一致 | `ReadRecord` のLinux検査 |
| 3.3 | 構成識別の再計算 | 既存の再計算と `linuxRuntime` |
| 3.4 | OSの混在 | `Test-FloatRelease` の見出し段階のplatform判定 |
| 3.5 | 対象外の環境 | `Get-FloatRecordPlatform` が null |
| 4.1 | Windowsの必須観測 | Windowsの検査を変えない |
| 4.2 | Windowsの受入条件 | Windowsの検査を変えない |
| 4.3 | 変更前後の同じ結果 | Windowsでの前後比較（Testing Strategy） |
| 4.4 | 拒否例の同じ理由 | `test_release.ps1` の既存拒否例をWindowsで実行 |
| 5.1 | 標準検証の2段 | `run_compact.ps1`（変更なし）、`test_release.ps1` のOS対応 |
| 5.2 | CIの別チェック | `ci.yml` の `float-linux` |
| 5.3 | CIの失敗条件 | `float-linux` の各stepの終了コード |
| 5.4 | 失敗時の記録とlog | `float-linux` の `upload-artifact` |
| 6.1 | Linuxの手順 | `tests/float/README.md` |
| 6.2 | 古い記述の更新 | `tests/float/README.md` |

## Components and Interfaces

### platformの判定（`FloatRecord.psm1`）

```powershell
# 戻り値: 'windows-x64' | 'linux-x86_64-glibc' | $null
function Get-FloatRecordPlatform($Record)

$FloatPlatforms = @{
  'windows-x64' = @{ Suffix='.exe'; DataModel='LLP64';
                     RuntimeMeasurements=@('runner.numeric-pe-imports'); MatrixCount=493; CalibrationCount=363 }
  'linux-x86_64-glibc' = @{ Suffix=''; DataModel='LP64';
                     RuntimeMeasurements=@('runner.numeric-elf-needed','runner.numeric-libc-loader','runner.libc-version');
                     MatrixCount=495; CalibrationCount=365 }
}
```

判定規則:

- `runtime.host.platform` がない: `windows-x64`。既存のWindowsの記録はこの項目を持たず、以降は既存の検査を同じ順序で受ける
- `runtime.host.platform -ceq 'linux-x86_64-glibc'`: `linux-x86_64-glibc`
- それ以外の値: `$null`

`runtime.host.platform` は、ランナーが実行中のOS（`$IsLinux`）とx86_64のprocess architectureから書く。記録の主張にすぎないため、`ReadRecord` のLinux経路は、hostの原本（`host/` の3 file）を読み直してLinuxであることを確かめ、そのうえでABIとCランタイムを検査する。観測数はWindowsの既存値（493・363）からWindowsのCランタイム観測1件を除き、Linuxの3件を足した値（495・365）である。hostの原本はfileとして保存するだけなので、観測数は増えない。実装時にLinuxの実測と一致することを確かめる。

### 記録の形（Linuxだけに加える項目）

```text
runtime.host:
  os, processArchitecture, osArchitecture        (既存。両OS)
  cpu: { value: '<model name>', source: 'host/cpuinfo model name' }
  platform: 'linux-x86_64-glibc'                  (Linuxのみ)
  kernel: '<osrelease>'                           (Linuxのみ。原本 host/osrelease)
  distribution: { id, versionId, prettyName }     (Linuxのみ。原本 host/os-release)

runtime.cRuntime (Linux):
  kind: 'linux-elf-glibc'
  method: 'actual numeric ELF NEEDED (objdump -p), loader trace (LD_DEBUG=libs), loaded libc banner'
  neededLibraries: ['libm.so.6', 'libc.so.6']
  loadedLibcPath: '/usr/lib/x86_64-linux-gnu/libc.so.6'
  glibcVersion: '2.43'
  glibcBanner: 'GNU C Library (Ubuntu GLIBC 2.43-2ubuntu2.7) stable release version 2.43.'
  measurementIds: { needed, loader, version }
```

hostの原本は、`/etc/os-release`、`/proc/sys/kernel/osrelease`、`/proc/cpuinfo` をcellの `host/` へ写したfileで、ほかの成果物と同じくhash付きで記録に入る。libc本体のhashは原本と照合できないため記録しない。glibcのbuildは、distributionのpackage版を含む `glibcBanner` で識別する。

Windowsの `runtime.host` と `runtime.cRuntime` は変えない。

### 構成識別（`Get-FloatRecordConfiguration`）

Windowsの記録では、既存の順序付き辞書をそのまま返す。Linuxの記録では、既存の項目の後に `linuxRuntime = @{ neededLibraries; glibcVersion; glibcBanner }` を加える。`importedDlls` はLinuxでは null のまま残す。`host`（platform、kernel、distributionを含む）は既存どおり識別に入る。

校正の関連付け（`Get-FloatCalibrationAssociationHash`）は変えない。関連付けにはhostが入るため、kernelやdistributionの異なる校正とは関連付かない。Cランタイムは関連付けに入らず、これはWindowsと同じ扱いである。

### 認定ランナー（`run_float.ps1`）

- host観測: `$IsLinux` かつprocess architectureが `X64` のとき、`runtime.host.platform` を書き、`/etc/os-release`、`/proc/sys/kernel/osrelease`、`/proc/cpuinfo` をcellの `host/` へ写し、写したfileから `ID`・`VERSION_ID`・`PRETTY_NAME`、kernelの版、最初の `model name` を読む。読めない項目は空のまま残し、欠けた項目ごとに `Linux host observation missing: <項目>` を理由に加える（要件1.3）
- Cランタイム観測:
  - `$IsWindows`: 既存のまま
  - `$IsLinux`: 3つとも `CaptureCell` に `@{exit='zero'; failureClass='unverified'}` を渡し、観測できないことを `nonconforming` にしない（要件1.3）
    1. `CaptureCell 'numeric-elf-needed' 'objdump' @('-p', <numeric>)`。`NEEDED` に `libc.so.6` がなければ `numeric executable does not dynamically link glibc` を理由にする（要件1.4）。観測自体の失敗は `glibc dependency not observed` とし、別の理由にする
    2. `CaptureCell 'numeric-libc-loader' 'env' @('LD_DEBUG=libs', <numeric>, 'format')`。stderrの `calling init: (\S+/libc\.so\.6)` を読み込んだpathとする。読めなければ `loaded libc not observed`
    3. `CaptureCell 'libc-version' <読み込んだpath> @()`。stdoutの最初の行を `glibcBanner`、その中の `release version (\d+\.\d+)` を `glibcVersion` とする。読めなければ `glibc version not observed`
  - `<numeric>` は `numeric.format` の観測と同じ実行file（`numeric/numeric`）
  - それ以外のOS: `C runtime identification unsupported on this host` を理由にする
- 再現pathの変換: 既存の `PortablePath` をそのまま使う。`env` と読み込んだlibcは `host-tool`、numericの引数は `{record}/numeric/numeric`、`LD_DEBUG=libs` はそのまま残る
- データモデル: platformの `DataModel` と観測が一致しなければ理由を加える
- 既存の `if (-not $IsWindows) { throw ... }` を削除する

### Release受入（`FloatRelease.psm1`）

`ReadRecord` は、最初に `Get-FloatRecordPlatform` でplatformを決め、`$null` なら `unsupported runtime platform` で拒否する。`windows-x64` は既存の検査をそのままの順序で行い、拒否の理由も変わらない（要件4.1、4.2、4.4）。`linux-x86_64-glibc` は次の順で検査する。

1. host: `host/os-release`・`host/osrelease`・`host/cpuinfo` が成果物の一覧にあってhashが一致し、読み直した値が `distribution`・`kernel`・`cpu.value` と一致する。`processArchitecture`・`osArchitecture` が `X64`
2. ABI: 既存の条件の `long_bytes` を8、`dataModel` を `LP64` に置き換えて検査する
3. Linuxの必須観測の有無: 総件数の検査より前に、`RuntimeMeasurements` の3観測があることを確かめる。欠けていれば `Linux runtime observation missing: <id>` で拒否する（要件3.2）
4. 観測と実行fileの結び付き:
   - `runner.numeric-elf-needed` の実行fileが `objdump`、引数が `-p` と `numeric.format` の実行file
   - `runner.numeric-libc-loader` の実行fileが `env`、引数が順に `LD_DEBUG=libs`、`numeric.format` の実行file、`format`
   - `runner.libc-version` の実行fileが `loadedLibcPath`、引数がない
5. 観測の原本との照合:
   - `NEEDED` の再解析が `neededLibraries` と一致し、`libc.so.6` を含む
   - ローダーの観測のstderrから読んだpathが `loadedLibcPath` と一致する
   - 版の観測のstdoutの最初の行が `glibcBanner`、そこから読んだ版が `glibcVersion` と一致する
6. 以降は既存の共通検査。観測数はplatform表の `MatrixCount`・`CalibrationCount`、`cytlusc-<profile>` の拡張子と `Convert-FloatArtifactPath` の引数にはplatformの `Suffix`（Linuxは空）を使う。必須観測の一覧は、共通の一覧にplatformの `RuntimeMeasurements` を足したもの

`Test-FloatRelease` は、見出しを読む段階で、各記録とそれが参照する校正記録のplatformを決める。2種類以上あれば、個別の検査の前に `mixed runtime platforms: <platform一覧>` で拒否する。

## Data Models

記録のschema番号（`identity.schema = 1`）は変えない。Linuxの項目は追加で、Windowsの記録はLinuxの項目を持たない。platformは `runtime.host.platform` の有無と値で決まるため、Windowsの既存の記録もそのまま読める。

## Error Handling

| 状況 | 結果 | 理由の文言（例） |
|---|---|---|
| CPU・kernel・distributionが読めない | `unverified` | `Linux host observation missing: <項目>` |
| `objdump -p` が失敗する | `unverified` | `glibc dependency not observed` |
| `NEEDED` に `libc.so.6` がない | `unverified` | `numeric executable does not dynamically link glibc` |
| ローダーの記録にlibcがない | `unverified` | `loaded libc not observed` |
| 版を読めない | `unverified` | `glibc version not observed` |
| データモデルが合わない | `unverified` | `data model <観測> does not match <platform>` |
| 未対応のOS | `unverified` | `C runtime identification unsupported on this host` |
| 受入でplatformが決まらない | 拒否 | `unsupported runtime platform` |
| 受入でLinuxの必須観測がない | 拒否 | `Linux runtime observation missing: <id>` |
| 受入でhostの原本と記録が合わない | 拒否 | `Linux host observation mismatch: <項目>` |
| 受入で観測の対象や原本と記録が合わない | 拒否 | `glibc observation mismatch: <項目>` |
| 受入でplatformが2種類以上 | 拒否 | `mixed runtime platforms: <platform一覧>` |

ランナーの観測失敗は `unverified` で、数値の不適合（`nonconforming`）と区別する。

## Testing Strategy

### 自己検査（`test_release.ps1`、Linuxで実行）

拒否例は、拒否されたことだけでなく理由の文言まで照合する。

- 同じ実行の完全な候補を受け入れる（要件3.1、5.1）
- Linuxの拒否例と期待する理由:
  - `glibcVersion` の書き換え → `glibc observation mismatch`（3.2）
  - `loadedLibcPath` の書き換え → `glibc observation mismatch`（3.2）
  - `neededLibraries` から `libc.so.6` を除く → `glibc observation mismatch`（3.2、1.4）
  - ローダーの観測の削除 → `Linux runtime observation missing`（3.2）
  - `objdump` の対象を別のfileに書き換える → `glibc observation mismatch`（3.2）
  - `distribution` や `kernel` の書き換え → `Linux host observation mismatch`（3.2）
  - 1記録の `runtime.host.platform` を消してWindowsとして読ませた候補 → `mixed runtime platforms`（3.4）
  - `runtime.host.platform` を未知の値にした記録 → `unsupported runtime platform`（3.5）
- 既存の拒否例（15構成、重複、校正不一致、inventoryの除外など）が、Linuxでも同じ理由で拒否される
- 構成識別: `glibcVersion` だけ、`neededLibraries` だけを変えた記録の構成識別がそれぞれ変わり、同じ記録の複製は重複として拒否される（1.6、3.3）

### ランナーの確認（WSL2で実行）

- 対象Linux構成で通常16構成と校正2件が `qualified` になり、`run.json` が `qualified` になる（2.1〜2.6）
- `runtime.host.kernel` が `microsoft-standard-WSL2` を含む（1.5）
- 記録の観測数が `MatrixCount`・`CalibrationCount` と一致する

### Windowsの前後比較（要件4.3、4.4）

変更前の基準はmainの `92f44caa` に固定する。両版のcheckoutを別のworktreeに置き、同じWindows環境とC compilerで次を行う。比較scriptは `verification/` に置く。

- 各版で `run_float.ps1` を実行し、18記録の状態、`run.json` の状態、終了コードを比べる
- 各版の候補で `test_release.ps1 -CandidateLog` と `run_float.ps1 -Release` を実行し、成否と終了コードを比べる
- 各版の候補に同じ変異（CRTの観測の削除、ABIの観測の削除、校正の不一致、15構成、構成の重複）を加え、各版の受入にかけて理由の文言まで比べる
- 同じWindowsの記録に対する構成識別と校正の関連付けの計算が、両版で同じ値になる

### 標準検証とCI

- WSL2で `pwsh -NoProfile -File tests/run_compact.ps1` を実行し、`float`・`float-release` を含む全段が成功する（5.1）
- Windowsで標準検証を実行し、全段が成功する（4.3）
- pull requestで `float-linux` ジョブが成功する。失敗時に記録とlogがartifactとして取れることを、意図的に失敗させたブランチで1回確かめる（5.2〜5.4）

## CIジョブ（`ci.yml`）

```yaml
float-linux:
  runs-on: ubuntu-24.04
  timeout-minutes: 45
  steps:
    - checkout
    - rust stable
    - 既存の test ジョブと同じ C compiler の選択（gcc-14、clang-18 の symlink）
    - 既存と同じ core dump の無効化
    - pwsh の版が 7.5 以上であることを確認する
    - cargo build
    - float: pwsh tests/float/run_float.ps1
        stdout → target/test-logs/float-ci/float.stdout.log
        stderr → target/test-logs/float-ci/float.stderr.log
        step は pwsh の終了コードで成否が決まる
    - float-release（if: success() || failure()）:
        pwsh tests/float/test_release.ps1 -CandidateLog target/test-logs/float-ci/float.stdout.log
        stdout・stderr → target/test-logs/float-ci/float-release.{stdout,stderr}.log
    - if: failure() のとき target/test-logs/float/** と target/test-logs/float-ci/** を upload-artifact
```

- 引数は `run_compact.ps1:485-495` に合わせる。標準検証の段の引数が変わったときは、このジョブも合わせる（Revalidation Triggers）
- `float` が失敗しても `float-release` を実行し、両段のlogを残す。`float` が候補を作れなければ、`test_release.ps1` が `complete candidate available` で失敗する。どちらかのstepが失敗すればジョブは失敗する（要件5.3）
- `-CandidateLog` には同じジョブの `float.stdout.log` だけを渡す
- 2026-11-29時点のubuntu-24.04 image（`20261129.29`）にはPowerShell 7.6.10とbinutils 2.42（`objdump`）が入っている。版の確認stepは、imageが変わったときの検出のために残す
