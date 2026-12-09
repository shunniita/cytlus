# Task 3.1 開始版との差分比較

開始版 `08e92771`（`integration/project-completion-20261203`）を worktree `target/wt-fpa-base` で `CARGO_TARGET_DIR=target/baseline-build` にビルドし、現在の `target/debug/cytlusc.exe` と比較した。比較スクリプトは同じディレクトリの `task-3.1-baseline-diff.js`。

```sh
node .kiro/specs/float-pattern-approx/verification/task-3.1-baseline-diff.js "$PWD" \
  "$PWD/target/baseline-build/debug/cytlusc.exe" "$PWD/target/debug/cytlusc.exe" <作業用ディレクトリ>
```

対象は `tests/` 以下の全 `.cyt` と、スクリプトが生成する5入力（利用者 trait `Float`、`Float` という名前の struct・関数・定数、対照の浮動小数点リテラルパターン）。各入力を hosted と `--freestanding` でコンパイルし、終了コード・生成C・stderrを比べた。

| 区分 | 件数 | 結果 |
|---|---|---|
| 比較した組 | 1,410 | 1,408組が完全一致 |
| 浮動小数点リテラルパターンの拒否 | 2 | 対照入力の hosted・`--freestanding`。開始版は終了コード0、現在は拒否診断で終了コード1 |
| それ以外の差 | 0 | なし |

`tests/` 以下の `.cyt` に浮動小数点リテラルパターンを使う入力は無かった。受理を前提にしていた試験は Rust の単体・統合試験だけで、拒否の確認またはガードへの書き換えに改めた（`src/semantic/patterns.rs`、`tests/match_patterns_contract.rs`、`tests/let_patterns.rs`、`src/semantic/generic_types/functions/tests.rs`、`src/semantic/moves/flow.rs`）。
