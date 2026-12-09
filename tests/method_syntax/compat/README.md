# メソッド構文の互換比較

開始コミットは `e67b4f849d4aa6b2fad525025d009662e771d807`。別のチェックアウトで
`cargo build --bin cytlusc --target-dir <開始版の出力先>` を実行し、
開始版の実行ファイルを以降の比較でも使う。Task 1 の開始版は
`target/method-base-build/debug/cytlusc.exe` に保存した。

```powershell
cargo build
python3 tests/method_syntax/compat.py target/method-base-build/debug/cytlusc.exe target/debug/cytlusc.exe target/test-logs/method-syntax target/ms-task1 --negative-controls
```

最後のパスには実行ごとに未作成のディレクトリを指定する。比較は開始コミットの
`tests/match_patterns/compat/inventory.json` と、このディレクトリの追加一覧にある
入力を両プロファイルで実行する。結果のバイト列と入力・実行ファイルのハッシュを
保存する。`specialization` は開始版と現行版それぞれの診断を追加一覧に固定する。
`--negative-controls` は生成Cと診断を1バイトずつ変更して差分の検出を確認し、
元の結果でもう一度比較する。
