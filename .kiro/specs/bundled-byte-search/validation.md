# 標準バイト検索の検証

対象は統合作業ツリー `29487f1` に同梱bytesの変更を適用した版。変更前は利用例の `import bytes;` が終了1（bytes.cytが存在しない）だった。

- 隔離したビルド先を指定して `cargo build --locked --offline --target-dir target/bytes-build --bin cytlusc`。利用側にmain.cytだけを置き、hostedとfreestandingで生成したCをGCC C99・O2で実行していずれも終了0。freestandingには停止ハンドラーをリンクした。
- 0〜255を順に格納した256要素の配列で、各要素を検索して元の添字と戻り値の一致、入力の保存を検査。hostedとfreestandingで終了0。重複時の先頭一致と不一致は別の試作例で確認した。
- 言語仕様から改行検索のコードブロックを取り出し、別ディレクトリで作業版CLIからCを生成。GCC C99・O2で実行し終了0。
- `cargo test --target-dir target/bytes-build --offline --locked --test modules_cli --test standard_option_result` は10件＋12件成功。独立したソースレビューはGO。
- ccccで変更前後のsrc/modules.rsを同じ設定で計測した。50関数、解析エラー0。load_importの認知／循環は1／5から1／6、load_fileは20／17から20／19。Cytlusは計測対象外。
- 最初の標準検証はRust段の追加CLIテスト2件が失敗した。既定target/debug/cytlusc.dの依存元は以前生成したtarget/package/cytlus-0.1.0であり、対応するCLIはbytesを解決できなかった。別のビルドフィンガープリントで作業版を再構築し、既定targetのCLIでも利用例のコンパイル成功を確認した。初回ログは `target/test-logs/20261129T072627243Z-bfe95b40545b40c580fd83b808513b92/`。

## 要件ごとの証拠（実装版 9d8722d）

| 要件 | 確認した動作 |
|---|---|
| 1.1 | ローカルにbytes.cytがない状態で利用例が動作。CLIテストではrootとhelperの両方から読み込み、std.Optionを受け渡した。 |
| 1.2 | Bytes.cytだけの場合は同梱版を使い、完全一致するローカル版にfindがなければコンパイルに失敗した。bytes.cytという名前のディレクトリを置いた場合は読み込み失敗の診断で終了1。 |
| 1.3 | ローカルstdにOptionがない場合の診断に同梱ソース名 <cytlus:bytes> が表示された。 |
| 2.1、2.2 | 全バイト値、先頭と末尾、重複時の最初の一致、不一致を検査した。 |
| 2.3 | 256要素の配列をコピーし、各検索後に該当要素がコピーと等しいことを確認した。関数は共有スライスのみを読む。 |
| 3.1 | hosted・freestandingの生成Cをリンクして実行した。Cytlus側の外部関数は不要で、freestandingではプロファイル標準の停止ハンドラーを供給した。 |
| 3.2 | 使用しないimportの有無で生成Cの標準出力がバイト単位で一致した。 |

## 統合検証

実装版 `9d8722d` と同一のソース、テストおよび設定で `pwsh -NoProfile -File tests/run_compact.ps1` を直列実行した。既定targetで現行ソースを再ビルドするため、未使用のcfg名を指定する `RUSTFLAGS=--cfg cytlus_verify_bundled_bytes` を使用。16段すべて終了0、Rust 2,476件、スナップショット124件、整数演算9,564件、GCC・ClangのE2EとC23、契約、評価順序、浮動小数点、コンパイル時関数、hosted起動を検証した。完全ログは `target/test-logs/20261129T072907153Z-4a4ef9232c744bf88f8d10a071c2d163/`。

判定はローカルの FEATURE_GO。設計のスコープ、全8要件、全3タスク、実行例、審査対象ハッシュを照合した。正式承認と公開は保留。

## Windows配布用ソースからの実行（575c161）

クリーンな作業版から `cargo package --locked --offline` を専用targetで実行した。展開済みアーカイブのVCS情報は575c161、同梱bytes.cytのSHA-256は作業版と一致。展開したパッケージを入力に `cargo install --path <展開先> --locked --offline --root <専用インストール先>` でrelease版を構築した。リポジトリ外の一時ディレクトリに利用例のmain.cytだけを置き、インストール済みCLIでhostedとfreestandingのCを生成した。GCC C99・O2でどちらも終了0（freestandingでは停止ハンドラーをリンク）。この実行で使用したcytlusc.exeのSHA-256は `d6ff698cc6d55b2d99d841749410c715b9919c75f6f82f454b140634664a79ca`。

## 統合後の再検証（1c400f0c）

2026-12-03、Windows x64で `pwsh -NoProfile -File tests/run_compact.ps1` が全16段成功し、終了コードは0だった。ログは `target/test-logs/20261203T142701691Z-58d7b97a1ae2414d9621c979d341c522/`。`rust.stdout.log` で推移的な読み込み、ローカル `bytes.cyt` の優先、未使用時の生成Cの一致を確認した。ローカル `std.cyt` の扱いには、統合済みの [std-prelude](../std-prelude/requirements.md) の予約規則を適用した。

`bytes_find.cyt` と `bytes_find_subslice.cyt`、全256値の検索位置と入力保持を確認する例は、GCC・ClangのC99 `-O2` で、hostedとfreestandingの全12実行が終了コード0だった。READMEのPowerShell例と、言語仕様の検索例2件も掲載内容のまま実行して終了コード0を確認した。これらの結果と上記の実装時記録に基づき、全3タスクの完了を `spec.json` の工程表示に反映した。
