# 浮動小数点入力を追加する前の互換性基準

開始版は `1cd1ac1ba7402ddf576c948e9c9f0e79b279ec77`。Task 1.1 は既存の生成物の互換性を固定する。新しい parse_f32 / parse_f64 の試験入力は含めない。

`float_baseline.py freeze` は指定コミットを `git archive` で取得し、そのアーカイブから `cargo build --locked` したコンパイラだけで期待値を作る。既存 io-print / io-printf / io-input の収集器を再利用し、開始版の tests 以下の全 .cyt と生成ケース、標準入力・整数変換クライアントを保存する。未使用 io、ローカル同名、freestanding、不正入力も含む。すべての入力を通常出力と公開ヘッダー出力の2構成で観測し、生成 C・診断の生バイト・該当ヘッダーとコンパイラ終了コードを保存する。ここでの終了状態はコンパイラの終了コードであり、生成プログラムの実行試験は既存 suite.py の担当である。

保存先は `target/test-logs/io-parse-float/task-1.1/frozen`。manifest.json は入力、構成、観測ファイルの SHA-256 と終了コードを持ち、manifest.sha256 で封印する。start.zip と開始コンパイラも保存する。入力・構成や期待値を実装版から再生成しない。

PowerShell でリポジトリルートから実行する（各出力先は未作成のディレクトリを指定）。

```powershell
$py = 'C:/Users/Astromeda/.local/bin/python3.exe'
$base = 'target/test-logs/io-parse-float/task-1.1/frozen'
& $py -B tests/io_input/float_baseline.py freeze --baseline $base --temporary C:/Users/Astromeda/AI-Temp/work/io-pf-1cd1ac1-1218/archive-build
& $py -B tests/io_input/float_baseline.py selftest --baseline $base --compiler "$base/cytlusc.exe" --output target/test-logs/io-parse-float/task-1.1/same-revision
& $py -B tests/io_input/float_baseline.py compare --baseline $base --compiler target/debug/cytlusc.exe --output target/test-logs/io-parse-float/task-1.1/candidate
```

compare は既存の期待値を読み取り、保存済みの入力だけをコピーして候補コンパイラで観測する。入力ファイル一覧・観測構成一覧・全出力ハッシュ・終了コードを比較し、差があれば非ゼロで終了する。selftest はさらに比較用コピーの生成 C の1バイト変更、入力削除、観測構成削除を個別に行い、拒否を確認する。元の基準は変更しない。summary.json が差分と検出した対照試験を記録し、commands.jsonl が実行コマンド・終了コード・stdout/stderr の完全な16進表現を残す。

今回固定した範囲は868入力・1,736観測（通常/ヘッダー各868）、成功1,460観測・公開ヘッダー730件。開始版の拒否276観測も診断と終了コードを含めて保存した。複雑度は新規Python 1ファイル・6関数で解析エラー0（cccc 1.8.0）。
