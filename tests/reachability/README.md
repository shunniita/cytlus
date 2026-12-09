# Module reachability baseline

Build the baseline revision in a separate worktree, then pass that binary explicitly:

```powershell
git worktree add target/baseline-9077957 9077957
cargo build --locked --manifest-path target/baseline-9077957/Cargo.toml
pwsh -NoProfile -File tests/reachability/make_baseline.ps1 -BaselineCompiler target/baseline-9077957/target/debug/cytlusc.exe
```

On non-Windows hosts, omit `.exe`. Use the executable produced by this build if
`CARGO_TARGET_DIR` overrides Cargo's output directory. The script does not build or
select the current compiler. For the original module-reachability comparison,
supply the binary built from `9077957`. Keep its build record with the command
logs. The revision recorded by the script is supplied by the caller.

The script records every `tests/modules/cases/*/main.cyt` and
`tests/reachability/inputs/*/main.cyt`, using its containing directory as the
working directory and `main.cyt` as the root argument. Both hosted and
`--freestanding` profiles are recorded. The input inventory includes all `.cyt`
files below each case directory except the separate `flat.cyt` matrix oracle.
The missing module in `unused_missing_module` is intentionally absent.

`baseline/manifest.json` contains repository-relative input paths and SHA-256
hashes, invocation arguments, profile, baseline revision, acceptance, exit code,
stdout path/hash, and unmodified stderr text. Each `.c` file is the complete stdout,
including an empty file for a rejection. No trimming or newline conversion is
performed on C output. Git attributes keep these fixtures in LF form.

The three rejection inputs cover an unreachable function's type error, a missing
import in an unused module, and two unused `#[repr(C)]` structs with the same
fixed name. The accepted input has unused functions, a struct with array/string
fields, an unimplemented extern, checked addition, string comparison/indexing,
and float division. Its root performs none of these operations.

Re-running the command with the same binary and inputs produces identical
fixtures. The script updates the baseline only after every compiler invocation
passes its checks. Machine-specific provenance and command records are written
under `target/reach-task21/generate/` by default. Use `-LogDirectory <path>` to
choose another directory. Each command record points to its stdout and stderr
under `cases/<case>/` in the log directory. The manifest omits timestamps and
executable paths.

This corpus covers the on-disk module cases and the four inputs requested for
task 2.1. It does not extract embedded Rust test inputs, compare against the
compiler under development, or run execution/link matrices.

## Task 3.2: 実行とlinkの比較

リポジトリのrootから、次の3レーンを実行する。各レーンは現行compilerをbuildし、
gcc/clang × C99/C11/C17/C23 × O0/O2の16構成を検証する。

```powershell
pwsh -NoProfile -File tests/modules/run_matrix.ps1
pwsh -NoProfile -File tests/modules/run_matrix.ps1 -BaselineCompiler target/baseline-9077957/target/debug/cytlusc.exe
pwsh -NoProfile -File tests/reachability/run_freestanding.ps1
```

基準binaryは冒頭の手順で`9077957`からbuildする。実行比較のために
`make_baseline.ps1`で固定fixtureを再生成する必要はない。`-BaselineCompiler`と
`-NegativeControl`は併用できない。

- 通常レーンは全module caseの`main.cyt`と`flat.cyt`を比較する。
  `unused_library_code`のflat版は未使用の宣言を含まない。
  `export_called_from_c_only`の公開関数は別TUのCからだけ呼ぶ。
- 基準比較レーンは全module caseの同じ`main.cyt`を基準版と現行版で変換し、
  同じC構成・sidecarで終了コードと標準出力を比較する。
  `baseline_stubs.c`はこのレーンだけで両側に渡す。通常レーンでは渡さないため、
  未使用externの定義なしでlinkできることも検証できる。
- freestandingレーンは生成Cを`-ffreestanding -fno-builtin`でcompileし、
  通常のC mainとlinkする。`unused_check`にはhandlerを渡さず、
  `kept_check`には既存の`tests/freestanding/handler.c`を渡す。
  後者は終了コード42と`10`・`20`・handlerの印だけを要求し、検査後の`30`が
  出力されないことを確認する。

Cのcompileには`-Wall -Wextra -Werror`を付ける。command、stdout/stderr、終了コード、
revision、compiler version、入力と生成Cのhash、構成別の結果は、順に
`target/test-logs/modules/<run-id>/`、`target/test-logs/reach-baseline/<run-id>/`、
`target/test-logs/reach-freestanding/<run-id>/`へ保存する。
基準binaryのpathとhashも記録するが、source revisionの証明は冒頭のbuild記録による。

## 生成Cを意図して変えるとき

元の基準 `9077957` は未使用の宣言も出力する。テストでは全宣言を含むCを基準とバイト単位で照合し、到達性を適用したCについては残った宣言の内容と順序を照合する。導入時の結果は [実装検証記録](../../.kiro/specs/module-reachability/implementation-validation.md) にある。

生成するCの形式を意図して変え、基準の更新が必要になった場合は、開発中のリポジトリのルートから比較用のworktreeを作る。

```powershell
git worktree add --detach target/baseline-format 9077957
```

このworktreeに目的の出力変更だけを反映してコミットする。これで比較元には未使用の宣言も残る。開発中のリポジトリのルートで、そのコミットの実行ファイルと版を指定して基準を更新する。

```powershell
$reference = 'target/baseline-format'
$revision = git -C $reference rev-parse HEAD
Import-Module ./tests/test_support/CargoArtifact.psm1
$build = cargo build --locked --message-format=json-render-diagnostics --manifest-path "$reference/Cargo.toml"
if ($LASTEXITCODE) { throw '基準コンパイラのビルドに失敗しました' }
$compiler = Get-CytlusCargoExecutable ($build -join [Environment]::NewLine)
pwsh -NoProfile -File tests/reachability/make_baseline.ps1 -BaselineCompiler $compiler -BaselineRevision $revision
git diff -- tests/reachability/baseline
cargo test --lib codegen::reachability_tests::baseline_modules_keep_identical_units_in_both_profiles -- --exact
cargo test --test reachability
```

スクリプトは `-BaselineRevision` の値をmanifestの全項目とログの `compiler.json` に記録する。差分では意図した出力変更とそのハッシュ、基準版の更新を確認する。

manifestは入力のsha256を記録するが、testは照合しない。受理するmodule caseの生成Cはsourceの改行を含まず、拒否する入力（`inputs/`）は`.gitattributes`でLFに固定している。
