# io-parse-float Task 4.5 検証記録

## 対象と判定

Task 4.5 の3項目を検証した。技術検証は成功。人間による実装承認、FEATURE_GO、リリース認定を意味しない。tasks.md のチェック状態や承認記録は変更していない。

対象は HEAD `449255d25182d555d9a84f32408ee4c8cdccd451` と、本検証で修復した文書集計の4ファイル。コンパイラ本体、実行時C、浮動小数点入力の試験群は変更していない。要件・設計・入力試験など11ファイルの検証開始時ハッシュは `target/test-logs/io-parse-float/task-4.5/source-hashes.json`、その不変性の確認は `standard-resolved.json` に保存した。検証日は2026-12-18（日本時間）。

以後、ログの基点 `E` は `target/test-logs/io-parse-float/task-4.5/`、最初の標準検証の基点 `S` は `target/test-logs/20261218T133723267Z-0f7b7830efe74e46bb2350899f2c2374/` とする。ログはローカルの検証成果物であり、Gitには含めない。

| 対象 | SHA-256 |
|---|---|
| Windows `target/debug/cytlusc.exe` | `a8d63cf49519edfcf8ba2b21c35077d423fa9e1b09ee52423294a157ca495aa7` |
| Linux 別出力先の `debug/cytlusc` | `897abd6827d18a7c2c4d199e5b0e200986c10cfeeb3b10cbccd0805a4839b815` |
| `src/codegen/io_runtime.c` | `3ec25ef70fe6c2138bca23cc43f142976eaf541bd6b7ea523392d517c033621d` |
| 凍結した開始版 manifest | `7bbe09ef540fe23922c224da11562d868f18f2d5337eccf77cd6d105cc84e939` |

## 標準検証と統合修復

最初に `pwsh -NoProfile -File tests/run_compact.ps1` を実行した。終了コードは1。`E/compact.log`、`E/compact.exit.txt` と `S` 以下に完全な結果を保存した。32群のうち30群は成功した。Rustは3,434件、snapshotは130件、算術は9,564件、MSVC算術は4,782件、io-printfは18構成が成功している。各群の件数・時間・終了コードは `E/standard-resolved.json` に列挙した。

失敗した2群の原因は、Task 4.4で文書例が15成功・4拒否の計19件になった一方、次の集計契約に旧件数が残っていたことだった。

- `tests/io_print/suite.py` は文書結果16件を要求し、文書の270実行自体は成功した後に `incomplete documentation evidence` となった。
- `tests/io_print/test_docs.py` は16件を要求し、io-inputの前処理で `AssertionError: 19 != 16` となった。
- 関連する `test_suite_float.py` の模擬結果も成功12件・拒否4件のままだった。

文書実行器 `docs.py` に成功15件・拒否4件の定数を置き、集計側が参照するようにした。文書実行器の受け入れ条件は変更していない。単体試験には独立した19件・15成功・4拒否の固定値と、新しい3例の名前を残した。結果の欠落、構成欠落、余分な結果、拒否数の破損を拒否する対照試験も成功した。これが今回検出して修復したドキュメントと集計コードの食い違いの全件である。

修復後の単体試験は次のとおり。

| コマンド | 結果 | 証拠 |
|---|---|---|
| `python -B tests/io_print/test_docs.py` | 3件成功、exit 0 | `E/repair-docs-test.log` |
| `python -B tests/io_print/test_suite_float.py` | 4件成功、exit 0 | `E/repair-suite-test.log` |

その後、`tests/run_compact.ps1 -LibraryOnly` をdot-sourceし、`Get-CompactValidationSteps` から `io-print` と `io-input` だけを選び、同じ `Invoke-CompactValidation` で直列再実行した。新しいログ先は `E/repair-compact/`。io-printは18/18構成・exit 0（243.7秒）、io-inputは18/18構成・exit 0（666.2秒）、検証関数は `True` を返した。完全なログは `E/repair-compact.log` とその配下にある。

再実行の外側ラッパーには全ストリームをファイルへ転送して戻り値変数を空にする記述があり、プロセス終了コードは1になった。この値は `E/repair-compact.exit.txt` にそのまま保持した。検証関数の `True` はログ末尾に保存されている。`E/verify-standard.py` は30群と修復後2群の成功、重複なし、ソースハッシュ不変、差分が上記4ファイルだけであること、ログ末尾の `True` を確認してexit 0。結果は `E/standard-resolved.json` と `E/standard-resolved.log`。最初の標準検証全体をexit 0と読み替えていない。

## 開始版比較と既存証拠

開始版 `1cd1ac1ba7402ddf576c948e9c9f0e79b279ec77` の凍結基準を再生成せず、`target/test-logs/io-parse-float/rust-3.3/compare/summary.json` と `compare.log` を再利用した。候補コンパイラのSHA-256は今回と完全一致する。868入力、1,736観測、成功1,460観測、公開ヘッダー730件、差分0、exit 0。手順は `tests/io_input/FLOAT_BASELINE.md` に従う。

同じRustソースに対する `rust-3.3/{results.txt,fmt.log,clippy.log,test.log,inclusion.log}` の `cargo fmt --check`、`cargo test --all-targets`、`cargo clippy --all-targets -- -D warnings`、出力ランタイム検証もexit 0。今回の標準検証ではRust全targetを改めて3,434件実行した。本タスクの変更はPythonの文書検証4ファイルと本記録だけなので、Rust fmt/clippyは再実行していない。

文書全体の `tests/run_docs.py` はTask 4.4の `run-docs-final.log`（20/20、exit 0）を再利用した。`docs/LANGUAGE_SPEC.md` のハッシュ `e64780e25572499c83a9bca14550f0c4a6ede6baa1ad8539c759806f18ede06a` とコンパイラの一致を確認した。文書実行器の定数化後には上記io-print再実行で15成功例の270実行と4件の厳密な診断拒否を再検証している。

## Windows 18構成とLinux 16構成

WindowsはGCC 16.2.0、Clang 23.1.6、MSVC 14.44.35207。GCC・ClangはC99/C11/C17/C23 × O0/O2の16構成、MSVCはC11 × Od/O2の2構成。LinuxはWSL UbuntuのGCC 15.2.0、Clang 18.1.8で同じ16構成を実行した。C23は実コマンドの `-std=c23` を確認し、別規格へ置換していない。

Windowsのsummaryは `E/repair-compact/io-input/summary.json`、Linuxは `E/linux/summary.json`。Linuxは別の `CARGO_TARGET_DIR` で `cargo build --locked` を実行し、exit 0（26.12秒）。入力行列は713.008秒、スタック測定を含む外側の終了コードも0（`E/linux.exit.txt`）。Linuxの完全な標準出力・標準エラーは `E/linux.log`。

| 群 | 1構成あたり | 全34構成の確認 |
|---|---:|---|
| 既存入力 | 6ビルド・649照合・12クライアント | 件数とクライアント集合を維持 |
| C単体 | 5,244照合 | 入力・番兵・失敗時出力の不変、独立参照との一致 |
| ロケール | 48照合 | Cの小数点`.`、German/de_DE.UTF-8の`,`を実確認 |
| 探索・性能 | 14入力、うち10入力組を計時 | 回数制約、5回の測定、再測定条件 |
| 型別最小生成例 | 2例 | f32単独・f64単独、ヘッダーと警告検査 |
| 利用例 | 28照合・6クライアント | 行入力、部分範囲、文字列、計算、matchと`?`、終了コード |
| 往復 | 9,744件・4クライアント | f32 1,288件、f64 8,456件、元のビット列/非数分類 |

件数は各群の照合単位であり、群をまたぐ重複のない入力数ではない。Windowsの既存入力は108ビルド・11,682照合・216クライアント実行、Linuxは96ビルド・10,384照合・192クライアント実行。新しい6群は全構成で成功、終了コード0、ビット・出力・終了状態の不一致0、未実施0。各構成の `*.stdout.log`、`*.stderr.log` とsummaryに状態値・実コマンド・件数を保存している。

全34構成を `E/audit.py` で独立に突き合わせた。`E/audit.json`、`E/audit.log`、`E/audit.exit.txt`（0）を参照。構成集合、6群の集合・件数・終了コード、既存件数、ロケール実値、探索回数、時間サンプル、再測定を行う条件を検査した。

## 探索回数、性能、スタック

各型の早期範囲外判定は探索・べき乗構築とも0回。通常の探索はf32で32回以下、f64で64回以下。構築回数は初回1回と指数変化回数の和に一致し、最小非正規化数では同じ指数での再利用を確認した。再構築を毎回行う変異版がこの条件に違反することも各構成で検出している。

通常値、最小非正規化数、最大有限値、長い中点、1万桁の相殺例を両型で測定した。入力準備とI/Oを除き、ウォームアップ後、各組5回、各回100 ms以上、計340組・1,700バッチ。結果のビット列を毎回検査し、計数を外した測定用Cを使用した。

| 環境・構成 | 最も遅い中央値 | 同じ組の最大値 | 入力 |
|---|---:|---:|---|
| Windows MSVC C11/Od | 0.429185 ms | 0.716312 ms | f64の長い中点 |
| Linux Clang C23/O0 | 0.445622 ms | 0.451378 ms | f64の長い中点 |

全構成で中央値が暫定目安1 ms以下だったため、今回の再測定対象は0件。再測定の欠落ではなく、発動条件に該当しなかった結果である。各構成の `performance.stdout.log` と `audit.json` に全サンプル・中央値・最大値を残した。時間値はこの環境の観測値であり、性能の保証値にはしない。配布Cに計測用カウンターは追加していない。

スタックは本番のparse_float/parse_f32/parse_f64断片と両型の呼び出し口を `E/stack/stack.c` に抽出し、GCCの全4規格 × O0/O2で `-Wall -Wextra -Werror -pedantic-errors -fstack-usage -c` を使って測定した。Windows/Linux各8構成すべてexit 0、全フレームは`static`。実コマンドと関数別のバイト数は `E/stack/{windows,linux}.json`、元の `.su` は構成別ディレクトリに保存した。

| 環境 | O0の全関数フレーム合計 | O2の全関数フレーム合計 | 最大の単一フレーム O0/O2 |
|---|---:|---:|---:|
| Windows GCC | 4,064 bytes | 2,736 bytes | 2,128 / 2,608 bytes |
| Linux GCC | 4,032 bytes | 2,672 bytes | 2,144 / 2,608 bytes |

各環境で規格4種の値は同一。合計は同時に呼ばれない両型の入口なども足した保守的なフレーム合計であり、実測の最大同時スタックとは区別する。呼び出し先のCライブラリやOSスタックも含めない。本番断片には固定長のdigits[800]、power[90]、product[90]があり、入力長に比例する配列、再帰、ヒープ確保はない。計測開始時のWindows PATH不足によるコンパイル失敗は `E/stack/windows-setup-failed.log` に保持し、標準検証と同じMSYS PATH設定後に全8構成を成功させた。

## 要件13件との対応

| 要件 | 同一ソース版の根拠 |
|---|---|
| 1.1 | `src/stdlib/io_parse_float.cyt`の公開enumと両署名、`src/semantic/io/input.rs`の署名検証、Rust試験、両型の最小生成例と利用例 |
| 1.2 | C単体の前後番兵・入力と失敗時出力の不変・余分なstdout/stderr検出、部分範囲とNULを含む利用例 |
| 1.3 | 状態0/1/2の独立照合、利用例のInvalid/OutOfRangeのmatchと`?`伝播、異常終了・出力の照合 |
| 1.4 | `src/io_input.rs`のbundled_io_moduleに限定した注入、`src/io_input/tests.rs:731`以降のローカル同名・freestanding試験が標準Rust試験で成功 |
| 2.1 | 各構成のロケール48照合、ASCII空白6種と非ASCII空白、点/カンマ、禁止関数の静的検査と対照試験 |
| 2.2 | 単体の正規化と独立整数比参照、符号・先頭/末尾小数点・正負指数・先頭ゼロの入力、利用例 |
| 2.3 | NaN/inf/-infの状態・ビット/分類、綴りの不一致拒否、両型の往復 |
| 2.4 | 空入力・NUL・全角・不完全指数・余分な文字などの拒否、1e9999xが範囲外より先にInvalidとなる利用例 |
| 3.1 | `float_reference.py`の整数比による独立期待値、最近接偶数の両方向、二重丸めと800桁後のstickyを壊す変異版の拒否、長い相殺入力 |
| 3.2 | 最小非正規化数、最小正規化数の両隣と中点、C単体と往復のビット一致 |
| 3.3 | -0と巨大指数付きゼロのビット照合、io.printを通す符号付きゼロの往復 |
| 3.4 | ゼロ側/無限大側の境界と両隣、設計の指数端点8例、失敗時の出力不変、早期範囲外の探索0回 |
| 3.5 | 型ごとに別の出力プログラムの実出力を入力プログラムへ渡す9,744件の往復。有限値のビット一致、無限大の符号、非数の分類。欠落と1ビット変異の対照試験 |

設計の「宣言と意味解析」「到達性とC生成」「入力の正規化」「最近接値の選択」「中点の計算でべき乗を再利用する」「エラー処理」「検証と導入順序」の生成C・ロケール・性能各項目に対応する。今回見つけた文書集計の不整合は修復済みで、未実施の必須構成や未解決の要件差分はない。

## 実行条件と再現コマンド

Windowsの共通環境は次のとおり。実際の標準検証と再実行に使用した。

```powershell
$env:Path="$HOME\AppData\Roaming\uv\python\cpython-3.14-windows-x86_64-none;$HOME\.local\bin;C:\msys64\ucrt64\bin;$env:Path"
$env:PYTHONIOENCODING='utf-8'
$env:TEMP=$env:TMP='C:/Users/Astromeda/AI-Temp/work/io-pf-1cd1ac1-1218/compact'
pwsh -NoProfile -File tests/run_compact.ps1
```

影響2群の再実行は次の定義を使った。ログ先は未作成の固有ディレクトリを選ぶ。元のラッパーの全ストリーム転送による戻り値捕捉の問題は上記に記載した。

```powershell
. ./tests/run_compact.ps1 -LibraryOnly
$repo=(Get-Location).Path
$logs=Join-Path $repo 'target/test-logs/io-parse-float/task-4.5/repair-compact'
$steps=@(Get-CompactValidationSteps -RepositoryRoot $repo -LogDirectory $logs |
    Where-Object Name -in @('io-print','io-input'))
Invoke-CompactValidation -Steps $steps -WorkingDirectory $repo -LogDirectory $logs
```

Linuxは次のbash処理を `wsl.exe -d Ubuntu --exec bash -c` で実行した。LOCPATHはTask 2.5で用意した専用ロケールを利用し、システム設定は変更していない。

```bash
set -e
export PATH=/usr/lib/llvm-18/bin:$HOME/.cargo/bin:$PATH
export LOCPATH=/mnt/c/Users/Astromeda/AI-Temp/work/io-pf-2.5-linux/locales
export CARGO_TARGET_DIR=/mnt/c/Users/Astromeda/AI-Temp/work/io-pf-1cd1ac1-1218/linux-target
export TMPDIR=/mnt/c/Users/Astromeda/AI-Temp/work/io-pf-1cd1ac1-1218/linux-tmp
mkdir -p "$TMPDIR"
cd /mnt/c/Users/Astromeda/Documents/GitFiles/cytlus
cargo build --locked
sha256sum "$CARGO_TARGET_DIR/debug/cytlusc"
python3 -B tests/io_input/suite.py --compiler "$CARGO_TARGET_DIR/debug/cytlusc" --evidence-dir target/test-logs/io-parse-float/task-4.5/linux
python3 -B target/test-logs/io-parse-float/task-4.5/stack/measure.py
```

スタック測定器と監査器はE配下に保存した検証用成果物で、本番コードではない。

## 変更関数の複雑度と未確認範囲

`cccc 1.8.0 --no-cache --table` とJSON出力で同じ4ファイルを修復前後に測定した。双方exit 0、対象4ファイル、関数21→22、解析エラー0。認知的複雑度合計89→92、循環的複雑度合計92→96。

| 関数 | 認知的 前→後 | 循環的 前→後 |
|---|---:|---:|
| `docs.main` | 26→26 | 21→21 |
| `suite.native` | 10→10 | 10→10 |
| `InputDocsTests.test_input_bytes_and_fixtures` | 2→2 | 3→3 |
| `FloatSuiteTests.exercise.docs` | 5→7 | 5→7 |
| 新規 `test_document_rejection_and_extra_record` | なし→1 | なし→2 |

完全な表とJSONは `E/cccc-{before,after}-all.{table,json}`。変更は意味のある文書件数契約とその試験だけで、数値を下げるための分割は行っていない。`git diff --check` はexit 0。

本記録はローカルWindows/WSLの検証結果で、CIの新規実行や外部環境の認定は含まない。スタック測定はGCCに限定し、MSVC/Clangでのスタック使用量は未計測。GCC測定の結果を他のABIの値として一般化しない。人間の実装レビュー・承認は別途必要。
