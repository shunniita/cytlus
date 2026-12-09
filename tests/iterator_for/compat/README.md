# iterator-for の互換比較

開始版は `78ef77a4081f1693f59c4cdc0637b86b3ce2caf7`。リポジトリのルートで PowerShell 7 とネイティブ版の Python 3 を使う。

```powershell
$base = '78ef77a4081f1693f59c4cdc0637b86b3ce2caf7'
$baseSource = 'target/iterator-for-base-repo'
$baseBuild = 'target/iterator-for-base-build'
$currentBuild = 'target/iterator-for-current-build'
$logs = 'target/test-logs/iterator-for'
$run = Get-Date -Format 'yyyyMMdd-HHmmss-fff'

git clone --no-checkout --shared --local . $baseSource
if ($LASTEXITCODE) { throw 'start clone failed' }
git -C $baseSource checkout --detach $base
if ($LASTEXITCODE) { throw 'start checkout failed' }
Import-Module ./tests/test_support/CargoArtifact.psm1
$startOutput = cargo build --manifest-path "$baseSource/Cargo.toml" --bin cytlusc --target-dir $baseBuild --message-format=json-render-diagnostics
if ($LASTEXITCODE) { throw 'start build failed' }
$currentOutput = cargo build --bin cytlusc --target-dir $currentBuild --message-format=json-render-diagnostics
if ($LASTEXITCODE) { throw 'current build failed' }
$start = Get-CytlusCargoExecutable ($startOutput -join "`n")
$current = Get-CytlusCargoExecutable ($currentOutput -join "`n")
Get-FileHash -Algorithm SHA256 $start, $current
python3 tests/iterator_for/compat.py $start $current $logs $run --negative-controls
```

次回からは保存した開始版を使い、現行版だけを再ビルドする。第4引数がディレクトリ名だけの場合は `LOGS` の下に作る。パスを渡す場合は絶対パスか作業ディレクトリからの相対パスを指定する。いずれも実行先には新しいディレクトリを指定する。

開始コミットから読む3つの一覧は、順に `match_patterns` が304入力、`method_syntax` が19入力、`associated_functions` が17入力。入力パスは重複していない。同一パスが重複する場合は補助ファイルの集合とハッシュが一致するものだけを1件として扱う。各入力と補助ファイルは一覧のハッシュで検証する。`iterator-for` の13入力を加え、353入力と404ファイル、2プロファイルで706件を比較する。

両版を毎回同じ入力パス・引数・作業ディレクトリで実行する。実行ディレクトリの `summary.json` にコマンドの組み立て、ハッシュ、件数と結果を記録し、版ごとの生成Cと診断の原本も保存する。開始版同士を検証する場合は、開始版実行ファイルの別コピーを第2引数に渡す。`--negative-controls` は生成Cと診断の写しを各1バイト変更し、検出後に原本を再照合する。

`iterator_candidates` の5入力は、版とプロファイルごとの期待結果を照合する。拒否は診断全文と終了値1、受理は生成CのSHA-256と終了値0で確認する。`iterator_then_array.cyt` は後続の配列ヘッダで拒否され、先行する反復を同じ長さのコメントに置き換えた対照入力と同じ行・列を指す。配列の `step` を含む残りの入力は、両版の結果をバイト単位で比較する。
