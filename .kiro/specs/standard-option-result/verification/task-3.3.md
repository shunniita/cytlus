# 3.3 統合回帰と検証

検証範囲は同梱`std`の読み込み、既存ジェネリックenumへの接続、生成C、診断、利用文書、CI設定。受入要件17項目と対応する入口は[受入表](../acceptance-tests.md)に記載した。

## Windows標準セット

PowerShell 7.7とMSYS2 UCRTのgcc/clangで `cargo build --locked --release` の後、`pwsh -NoProfile -File tests/run_compact.ps1` を実行した。14段すべて成功し、終了0。Rustは1,546件成功・ignored 0。snapshotは122件、算術は9,564件、浮動小数の候補とrelease検査は18件と47件だった。全段の原本は `target/test-logs/20261120T152730968Z-2585fd26edf34b83bc13534c02874027/`、コマンドの集約出力は `target/standard-option-result/integration/compact.log`。

開始時点の変更前 `5c81a51` でも標準セットを実行した。そこで成功したのは13段で、最後の `float-release` が240秒で打ち切られた。原ログ `target/test-logs/20261120T143753088Z-c2dd82eb46a24b1e96f9c480ca82d5a8/` は保持した。今回の検証対象では同じstageが154.1秒で終了0となった。

## 標準型と既存入力

- [標準型の生成C](task-2.1.md)はgcc/clang、C99/C11/C17/C23、O0/O2、hosted/freestandingの全32構成で160観測が一致した。生成Cが要求するヘッダーも既存preludeの範囲内だった。hostedはstdint・stdio・stdbool・stdlib、freestandingはstdint・stdbool。両方とも標準型専用のCランタイムは無い。
- [診断](task-2.2.md)は10違反例で理由と利用者の診断位置を確認した。完全一致するローカル`std.cyt`に意味エラーがある場合も、エラー位置をローカルへ示して終了1、C出力なしだった。原本は `target/standard-option-result/integration/local-semantic-error/`。
- 既存636観測は `python -B tests/generic_types/compatibility.py compare <保存した候補compiler>` で比較し、生成C、診断、実行結果が一致した。終了0。原本は `target/generic-named-types/task-1/compare-20261120T152216600281Z/`。候補compilerと外側の実行記録は `target/standard-option-result/compatibility/`。
- [利用文書](task-3.1.md)の例はgccとclangでビルド・実行し、固定終了値42を確認した。[CI接続](task-3.2.md)では完全実行の設定と証拠698ファイルの圧縮・復元を確認した。

## 関連回帰と対象版

| 入口 | 結果と原本 |
|---|---|
| `tests/modules/run_matrix.ps1` | 198観測、終了0。`target/test-logs/modules/20261120T154822103Z-65224/` |
| `tests/generic_types/run_matrix.ps1` | 32構成832観測、終了0。`target/test-logs/generic-types/matrix-20261120T154942813Z-23d96b8d8eec43feb86300de167375d1/` |
| `tests/tagged_unions/run_matrix.ps1` | 32構成1,408観測、終了0。`target/test-logs/tagged-unions/matrix-20261120T155015724Z-b77c186a00e349e7b6a79f047bcd8727/` |
| `python -B tests/generic_types/docs.py` | 受理5・拒否13、41コマンド、終了0。`target/test-logs/generic-types/docs-20261120T155057997254Z-db1cb1d9377f48498bf579df52e9705f/` |
| `python -B tests/tagged_unions/docs.py` | 受理4・拒否9、29コマンド、終了0。`target/test-logs/tagged-unions/docs-20261120T155100016694Z-486ede48df36461fb6171df7c7edb1f9/` |
| `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings` | 各終了0。外側のコマンド・終了値とstdout/stderrは `target/standard-option-result/integration/` |

標準セットはタスク2.2のテストを含む状態で開始し、そのテストは `76df4f2` に保存した。以後の変更は文書・CI・作業記録で、コンパイラと標準セットの入力は同じ。統合時に承認対象3文書の正規化ハッシュ、専用matrixの入力・成果物113件、実行済みコンパイラと互換比較の同一性、受入17項目と参照先を照合した。原本は `target/standard-option-result/integration/audit.json`。

実装の変更はloaderだけで、型規則・所有検査・C生成は通常の公開ジェネリックenumへ委ねている。変更部分の未完了マーカーや資格情報らしき値は検出されなかった。コード複雑度は[1.1](task-1.1.md)と[2.2](task-2.2.md)に記録した。

## 完了判定

独立Codexレビューは3.3をAPPROVEDとした。全7実行単位の終了を記録した後、同じ実行証拠と承認対象版を照合し、機能全体のローカル技術的GOを記録した。要件17項目に検証入口があり、未解決の実装指摘はない。

GOを反映したロードマップでも既存の実行文書を再検証した。ジェネリック型は41、タグ付きunionは29コマンドが成功し、両方とも終了0。最終原本は `target/test-logs/generic-types/docs-20261120T155826368924Z-d1c06be3eab8452ea30de9cec4ae01d7/` と `target/test-logs/tagged-unions/docs-20261120T155829029350Z-59dd5c5f4e9f4c97a89f3092e52680fa/`。

## GitHub上の状態

2026-11-21 JSTの読み返しで、`origin/main` は `8143dad`、公開済みの `feat/generic-named-types` は `248465f`。後者のGitHub Actions 43971759680は失敗済みで、以前の記録ではmoduleの途中でrunnerが停止した。今回の標準型ブランチはリモートに無く、新しいCIの実行は未確認。正式承認と公開は保留。実機bare-metalでの実行は未確認。読み返しは `target/standard-option-result/integration/remote-readback.txt`。
