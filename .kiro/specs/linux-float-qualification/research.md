# Research Log: linux-float-qualification

## Summary

- 分類: 既存の認定ランナーとRelease受入の拡張（light discovery）。
- 調査範囲: `tests/float/` の認定ランナー・記録ヘルパー・Release受入・自己検査、`tests/run_compact.ps1` の `float`・`float-release` 段、`.github/workflows/ci.yml` のUbuntuジョブ、`c-target-fidelity` の要件・設計。
- 実測環境: WSL2 Ubuntu 26.04.1 LTS（kernel `6.18.58.1-microsoft-standard-WSL2`）、glibc 2.43、gcc 14.3.0、clang 18.1.8、PowerShell 7.7.0、Rust 1.100.1。CPUはAMD Ryzen 7 9700X（`fma` あり）。

## Investigations

### 現行のLinuxでの停止点（2026-12-06実測）

`pwsh -NoProfile -File tests/float/run_float.ps1 -Compiler gcc -Standard c11 -Opt O2` は36秒でexit 1。通常構成492観測、校正362観測はすべて成功し、両recordとも次の理由で `unverified` になった。

- `C runtime identification currently observed only on Windows PE; other hosts unverified`（`run_float.ps1:204`）
- `required observations or artifacts missing`（`cRuntime` が null）
- `separate calibration incomplete, ineffective, failed or identity mismatch`

記録の `runtime.abi.dataModel` は `LP64` と正しく判定され（`run_float.ps1:197-198`）、`runtime.host.cpu` は `source='unknown'` だった（CPU名の取得がWindowsのregistryだけ、`run_float.ps1:48-55`）。

### Windows前提の箇所

| 場所 | 前提 | Linuxでの結果 |
|---|---|---|
| `run_float.ps1:48-55` | CPU名をregistryから取得 | `cpu.value` が null |
| `run_float.ps1:204-210` | PE import table、`ucrtbase.dll` | 例外 |
| `FloatRecord.psm1:156-160` | 構成識別のCランタイムは `importedDLLs` だけ | glibcの違いが構成に反映されない |
| `FloatRelease.psm1:86` | host OSがWindows・X64 | 拒否 |
| `FloatRelease.psm1:89-92` | LLP64、CRTのDLL名 | 拒否 |
| `FloatRelease.psm1:98` | 観測数 493・363 | Linuxは別の数になる |
| `FloatRelease.psm1:135` | `cytlusc-<profile>.exe` | 拒否 |
| `FloatRelease.psm1:180` | 必須観測 `runner.numeric-pe-imports` | 拒否 |
| `FloatRelease.psm1:194-198` | path変換の拡張子 `.exe` 固定 | raw/portableの不一致 |
| `FloatRelease.psm1:252-254` | `DLL Name:` の再解析 | 拒否 |
| `test_records.ps1:111` | LLP64と `importedDLLs` | 自己検査の失敗 |
| `test_release.ps1:18` | 所有確認の区切り文字 `\` | すべての変更操作が拒否される |
| `test_release.ps1:118,131,172,176` | `.exe` 固定の成果物名 | 拒否例とsmokeが成立しない |

### Cランタイムの観測方法（WSL2で確認）

- `objdump -p <numeric>` はELFでも `NEEDED libm.so.6`、`NEEDED libc.so.6` を出す。Windowsと同じツールで動的依存を取れる。
- `env LD_DEBUG=libs <numeric> format` は、stdoutに通常の `format` 出力、stderrにローダーの記録を出す。`calling init: /usr/lib/x86_64-linux-gnu/libc.so.6` が、実際に読み込んだlibcのpath。
- そのpathを引数なしで実行すると `GNU C Library (Ubuntu GLIBC 2.43-2ubuntu2.7) stable release version 2.43.` を出す。
- CPU名は `/proc/cpuinfo` の最初の `model name`、kernelの版は `/proc/sys/kernel/osrelease`、distributionは `/etc/os-release`。WSL2はkernelの版の `microsoft-standard-WSL2` で判別できる。

### 共通ヘルパーの制約

`tests/test_support/CapturedCommand.psm1` の `Invoke-CapturedCommand` は環境変数を受け取らない。`env` を実行fileにすれば、ヘルパーを変えずに `LD_DEBUG=libs` を渡せ、指定は再現コマンドの引数として記録に残る。

### 標準検証とCI

- `run_compact.ps1:485-495` は `float`（600秒）と、同じ実行の `float.stdout.log` を渡す `float-release`（240秒）を、OSで分けずに実行する。段を選ぶ引数はない。
- Ubuntu CIの `test` ジョブ（`ci.yml:53-324`）は、`gcc-14`・`clang-18` を `$RUNNER_TEMP/c-compilers` のsymlinkで `gcc`・`clang` にし、`kernel.core_pattern` を無効化している。`tests/float` の段は実行していない。

## Design Decisions

### OS判定を1つの関数にまとめる（generalization）

ランナー、Release受入、自己検査が、記録のOSをそれぞれ別の条件で判定すると食い違う。記録からplatformを決める関数を `FloatRecord.psm1` に1つ置き、OSごとの差（観測数、実行fileの拡張子、必須観測のid）を1つの表で持つ。対応するplatformはWindows x64と対象Linux構成の2つだけで、表の形にするのは差を1か所で見るためである。

### Windowsの記録の形を変えない

Windowsの記録には項目を足さない。Linuxの項目は、Linuxの記録の `runtime.host` と `runtime.cRuntime` と構成識別にだけ加える。Windowsの構成識別（configurationHash）は同じ入力から同じ値になり、要件4の比較で差が出る要因を減らせる。

### 実際に読み込んだlibcを観測する（build vs adopt）

glibcの版を取る方法として、`ldd`、`gnu_get_libc_version()` を呼ぶ観測用C、`LD_DEBUG=libs` を比べた。`ldd` は実行せずに依存を解決するだけで、要件1.2の「実際に実行した実行file」に当たらない。観測用Cは数値検証の実行fileとは別のfileになる。`LD_DEBUG=libs` は数値検証の実行fileそのものを起動し、ローダーが読み込んだpathを記録する。glibc標準の機能なので追加の依存はない。これを採り、読み込んだlibcを実行して版を取る。libc本体のhashは、受入時に原本と照合できないため記録しない。glibcのbuildは、distributionのpackage版を含む版表示の1行目で識別する。

### platformは記録の項目で決め、原本で確かめる

最初の案はCランタイムの形でplatformを決めていた。Codexのレビュー（2026-12-06）で、Windowsの記録のCランタイムが欠けたときの拒否理由が `unsupported runtime platform` に変わり、要件4.4に反することが分かった。`runtime.host.platform` をLinuxの記録にだけ書き、項目がなければWindowsとして既存の検査を同じ順序で行う。Linuxであることは、cellへ写したhostの原本（`/etc/os-release`、`/proc/sys/kernel/osrelease`、`/proc/cpuinfo`）を受入で読み直して確かめる。

### OSの混在は候補の単位で判定する

最初の案は、platformごとの組で16 slotを数え、両OSの記録を1つのdirectoryに置けるようにしていた。Codexのレビューで、Windows 16件とLinux 16件を同じ候補として渡すと混在でも通ることが分かった。Release受入に渡すdirectoryを1つの候補とみなし、platformが2種類以上あれば個別の検査の前に拒否する。v0.1.0のrelease作業で両OSの記録を掲載するときは、platformごとに別のdirectoryへ置く。

## Risks

- GitHubのubuntu-24.04 runnerに入っているPowerShellが7.5未満だと、`ConvertFrom-Json -DateKind` が使えない。CIジョブで版を確かめ、足りなければ失敗させる。
- CIの `gcc`・`clang` は一時directoryのsymlinkで、記録の `compiler.executable` もそのpathになる。同じジョブ内のRelease受入では一致するが、記録を後で掲載する場合はpathの扱いを再検討する（掲載は範囲外）。
- 18件の実行時間はWSL2の1構成36秒から10分程度と見込む。runnerの性能差を見込み、ジョブの制限時間は余裕を持たせる。
