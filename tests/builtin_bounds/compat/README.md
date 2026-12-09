# 組み込み境界の互換比較

開始版は `61b590ae6ca40a9a3d5b04c12a0affe8f99c8c06`。リポジトリのルートで開始版の作業ツリーを作り、専用の出力先にビルドする。

```powershell
git worktree add --detach target/builtin-bounds/start-source 61b590ae6ca40a9a3d5b04c12a0affe8f99c8c06
cargo build --manifest-path target/builtin-bounds/start-source/Cargo.toml --bin cytlusc --target-dir target/builtin-bounds/start-build
Get-FileHash target/builtin-bounds/start-build/debug/cytlusc.exe -Algorithm SHA256
```

Task 1で保存した開始版の実行ファイルは `target/builtin-bounds/start-build/debug/cytlusc.exe`。
SHA-256 は `23eb6e4c88b9ebedcd55eee3999dad91fd2232e5f1de1a2248ecfb2c04ff0f6b`。
比較ごとに現行版をビルドし、最後の引数には実行ごとに未作成のディレクトリを指定する。

```powershell
cargo build
python3 tests/builtin_bounds/compat.py target/builtin-bounds/start-build/debug/cytlusc.exe target/debug/cytlusc.exe target/builtin-bounds/logs target/builtin-bounds/compat-task1 --negative-controls
```

開始コミットの match-patterns と method-syntax の一覧に、このディレクトリの一覧を加える。
両プロファイルで終了コード、標準エラー、生成Cを比較する。
`summary.json` にコマンド、実行ファイルと入力のハッシュ、プロファイル別の観測結果を保存する。

- `closed_and_forwarded.cyt` は3行17列の `bool` の `Score` 不足だけを記録する。
- `move_array_and_trait.cyt` は5行17列の `[Owned; 1]` の `Score` 不足、5行24列のmove要素違反の順で記録する。
- `fallback/` の3入力と `explicit_impls.cyt` はプロファイルごとに開始版・現行版それぞれの期待値を持つ。Task 6.2で現行版の期待値を更新する。
- `--negative-controls` は生成Cと標準エラーの1バイト変更、入力の欠落とハッシュ違反を隔離した出力で検出する。標準エラーを元のバイト列に戻し、比較の成功を確認する。
