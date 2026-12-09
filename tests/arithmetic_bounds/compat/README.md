# 算術境界の互換比較

リポジトリのルートから PowerShell 7 で実行する。開始版のコミットは `0ef51c8f2b240a118cbd718d808b0d52c53fa862`。

```powershell
$sha = '0ef51c8f2b240a118cbd718d808b0d52c53fa862'
$baseSource = 'target/arithmetic-bounds/start-source'
$baseTarget = 'target/arithmetic-bounds-base-build'
git worktree add --detach $baseSource $sha
if ($LASTEXITCODE -or (git -C $baseSource rev-parse HEAD) -ne $sha) { throw 'incorrect start checkout' }

Import-Module ./tests/test_support/CargoArtifact.psm1
$baseBuild = cargo build --locked --manifest-path "$baseSource/Cargo.toml" --bin cytlusc --target-dir $baseTarget --message-format=json-render-diagnostics
if ($LASTEXITCODE) { throw 'start build failed' }
$currentBuild = cargo build --bin cytlusc --message-format=json-render-diagnostics
if ($LASTEXITCODE) { throw 'current build failed' }
$start = Get-CytlusCargoExecutable ($baseBuild -join "`n")
$current = Get-CytlusCargoExecutable ($currentBuild -join "`n")
Get-FileHash -Algorithm SHA256 $start, $current

$logs = 'target/test-logs/arithmetic-bounds'
$run = Join-Path $logs (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
python3 -B tests/arithmetic_bounds/compat.py $start $current $logs $run --negative-controls
```

共有の `.git` が読み取り専用の場合、`git worktree add` の代わりに `git clone --shared --no-checkout -- . $baseSource` と `git -C $baseSource checkout --detach $sha` を実行し、同じ HEAD 照合を行う。既に開始版をビルドしてある場合は `target/arithmetic-bounds-base-build/debug/cytlusc.exe` を使う。実行先 `$run` には毎回未作成のパスを渡す。

[入力一覧](inventory.json) は開始コミットの match-patterns と method-syntax の一覧から入口、支援ファイルと入力ハッシュを取り込み、算術境界用の10入力を加える。`--smoke` は受理と拒否を各1入力に絞る。全体では333入力を hosted と freestanding で実行し、開始版では582件を受理し84件を拒否する。`summary.json` と `inputs/`、`start/`、`current/` から入力バイト列、ハッシュ、終了コード、標準出力、標準エラーを確認できる。

[版別期待値](expectations.json) には要件1.2・1.6で変わる2入力の開始版と実装版の期待値を記録している。拒否は空の標準出力と診断全文を照合し、受理は空の標準エラーと生成CのSHA-256を照合する。他の入力は開始版とバイト比較し、`x + x` の拒否3入力は診断全文の固定値にも照合する。`--negative-controls` は生成Cと拒否の標準エラーを1バイトずつ変えて差分を検出し、元の出力でも比較を通す。版別比較でも、終了コードと出力の不一致を検出する。
