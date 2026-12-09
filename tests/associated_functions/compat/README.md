# 関連関数の互換比較

開始版は `0582f2fae2df50e94b453ce927086d46b4339ab4`。リポジトリのルートから PowerShell 7 で次のコマンドを実行する。Windows ではネイティブ版の `python3` を使う。

```powershell
$root = (Get-Location).Path
$baseSource = Join-Path $root 'target/associated-functions-base-src'
$baseTarget = Join-Path $root 'target/associated-functions-base-build'
$currentTarget = Join-Path $root 'target/associated-functions-current'
$logs = Join-Path $root 'target/test-logs/associated-functions'
$run = Join-Path $logs (Get-Date -Format 'yyyyMMdd-HHmmss')

git worktree add --detach $baseSource 0582f2fae2df50e94b453ce927086d46b4339ab4
if ($LASTEXITCODE) { throw 'start worktree creation failed' }
Import-Module ./tests/test_support/CargoArtifact.psm1
$startBuild = cargo build --manifest-path "$baseSource/Cargo.toml" --target-dir $baseTarget --message-format=json-render-diagnostics
if ($LASTEXITCODE) { throw 'start build failed' }
$currentBuild = cargo build --target-dir $currentTarget --message-format=json-render-diagnostics
if ($LASTEXITCODE) { throw 'current build failed' }
$start = Get-CytlusCargoExecutable ($startBuild -join "`n")
$current = Get-CytlusCargoExecutable ($currentBuild -join "`n")
Get-FileHash -Algorithm SHA256 $start, $current
python3 tests/associated_functions/compat.py $start $current $logs $run --negative-controls
```

共有の `.git` が読み取り専用の場合は、`git clone --no-checkout --shared --local` で `target/associated-functions-base-repo` にローカルクローンを作る。そのクローンで `git worktree add --detach` を実行し、同じ `$baseSource` を使う。

開始版の `match_patterns` と `method_syntax` の一覧に、このディレクトリの一覧を加える。実行ディレクトリには入力一覧とハッシュ、両版の終了値、標準出力、標準エラー、生成Cを記録する。

`exceptions` の `reason` は要件5.1の例外となる根拠を示す。各プロファイルの `start` には開始版で採取した診断全文または生成CのSHA-256を固定する。`current` を指定するまでは現行版を開始版とバイト比較する。`current` を指定すると、拒否では終了値1、空の標準出力、診断全文を照合する。受理では終了値0、空の標準エラー、生成CのSHA-256を照合する。
