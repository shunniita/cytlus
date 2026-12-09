# Task 3.3 導入前ベースラインとの差分比較

導入前コミット `37c76e204906dd25f59f566096badf4379c28f28` を作業ツリー外の worktree `target/wt-baseline-37c76e20` でビルドし（`CARGO_TARGET_DIR=target/baseline-build`）、現在の `target/debug/cytlusc.exe` と比較した。比較スクリプトは同じディレクトリの `task-3.3-baseline-diff.js`。

```sh
node .kiro/specs/std-prelude/verification/task-3.3-baseline-diff.js "$PWD" \
  "$PWD/target/baseline-build/debug/cytlusc.exe" "$PWD/target/debug/cytlusc.exe" <作業用ディレクトリ>
```

対象は `tests/` 以下の全 `.cyt`。ローカル `std.cyt` を含むディレクトリ（8件、Req 3.1 の意図的な変更）は除外する。各ファイルを hosted と `--freestanding` で実行した。

| 区分 | 件数 | 比較内容 | 結果 |
|---|---|---|---|
| Req 4.1 | 748 | 同ディレクトリのどの `.cyt` も `std`・`checked_*` に触れない入力。終了コード・生成C・stderrの完全一致 | 全件一致 |
| Req 4.1 + 先頭 `import std;` | 748 | 上の入力の先頭に `import std;` を1行足したもの。終了コード・生成C・stderr全体 | 全件一致 |
| Req 4.2 明示 | 176 | `import std;` を書き11汎用関数を呼ばない入力（`import bytes;` 等の併記と同ディレクトリのモジュールを含む）。導入前と現在で完全一致 | `declaration_errors/*` 以外は全件一致 |
| Req 4.2 省略 | 176 | 上の入力から `import std;` の行だけを除き、同ディレクトリのモジュールと一緒に複製したもの。導入前（import付き）と終了コード・生成C・stderr全体を比較 | `declaration_errors/*` 以外は全件一致 |

stderrの比較では、`import std;` を足した・除いた当のファイルについて、`ファイル名:行` の行番号を移動した行数だけ戻し、行番号の欄とその幅に由来する字下げを除く。診断文・列・下線の位置は比較に残る。これで、汎用関数診断の `requested at <file>:<line>` も行ずれを除いて一致した。

`tests/std_core_functions/compat/declaration_errors/*` の6入力は `import std;` だけで `std` を使わない。導入前はこの1行で同梱 `std` を読み込み、宣言エラーの後の本体診断を止めていた。現在は `import std;` だけでは同梱 `std` を読み込まないため、導入前に `import std;` を除いた入力と同じ2件目の診断（``undefined function `missing` `` 等）まで出す。Req 4.1 の「`import std;` のみ追加版も同一結果」に従う変更で、`src/stdlib_tests.rs` の `bundled_std_preserves_declaration_errors` が両方の一致を確認している。

生成Cに未使用の同梱汎用関数が出ないこと（Req 4.2 (a)）は、Req 4.2 明示の完全一致（導入前は未使用関数を除外済み）と `checked_operations` の `unused_std` 検査で確認した。
