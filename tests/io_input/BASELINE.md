# io-input タスク1.1 の互換性検証

開始版 `7739e97b233ab02818d5994d9413eab5d1aadd9b` のコンパイラで入力と生成物を固定する。リポジトリのルートから Git Bash で実行する。Python 3.11 以上と Rust のビルド環境を使う。

## 開始版を一度だけ保存する

```bash
git -c core.autocrlf=false worktree add --detach target/wt-io-input-base 7739e97
python3 -B tests/io_input/baseline.py freeze --baseline target/test-logs/io-input/start-7739e97
git worktree remove target/wt-io-input-base
```

`freeze` は開始版のコミットと作業ツリーが未変更であることを確認してから `cargo build --locked --bin cytlusc` を実行する。別の場所に開始版を展開した場合は `--source` で指定する。ビルド先は保存先の `start-build` で、比較時には開始版の作業ツリーを使わない。

## 保存した生成物と比較する

```bash
python3 -B tests/io_input/test_baseline.py
base=target/test-logs/io-input/start-7739e97
python3 -B tests/io_input/baseline.py compare --baseline "$base" --compiler "$base/start-build/debug/cytlusc.exe" --output target/test-logs/io-input/same
cargo build --locked --bin cytlusc
python3 -B tests/io_input/baseline.py compare --baseline "$base" --compiler target/debug/cytlusc.exe --output target/test-logs/io-input/current
```

Windows 以外では実行ファイル名の `.exe` を外す。保存先と各回の出力先には新しいディレクトリを指定する。自己テストは小さな模擬コンパイラで、一致と、保存側・比較側それぞれでの C またはヘッダーの1バイト変更、入力の欠落を確認する。

## 対象と判定

- 開始版の [io-printf の収集処理](../io_printf/baseline.py) で、`tests` 以下の全785件の `.cyt` を同じディレクトリのモジュールとともに保存する。io-print、浮動小数点出力、文書例、未使用の `import io;`、ローカルモジュール、freestanding も引き継ぐ。収集処理で除外される文書例 `io-unsupported` は別に加える。
- io-printf の生成テストから `printf`・`sprintf`、境界値、障害注入用プログラム、互換性の例を収集する。書式97,944件は既存の生成器がまとめた1入力として扱う。
- 利用者の関数 `read` を呼ぶ例を `import io;` の有無で2件、ローカルの `io.cyt` が定義した `io.read` を呼ぶ例を1件加える。

計851入力を通常と `--emit-header` 指定の2通りで実行する。保存先の `inputs/` に入力実体、`expected/plain/` と `expected/header/` に生成 C、診断、生成された公開ヘッダーを置く。拒否された入力も終了コードと診断を比較する。各コマンドと結果は `commands.jsonl` に残す。

比較時は `manifest.sha256` で `manifest.json` を確認し、入力と生成物の一覧・SHA-256 を照合する。候補版は入力のコピーを使う。比較結果は出力先の `summary.json` に記録し、一致なら終了コード0、差分・欠落・保存内容の破損があれば非ゼロで終了する。
