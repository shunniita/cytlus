# Task 2 汎用関数宣言と明示型引数付き呼び出しの構文解析

開始版は `0cf7daf888f184e535c34cf2070bafb436052ce4`。実装版は `578b70fc3fb5155f035302909b3f867e8f2edef8`。要件、設計、タスク計画は [spec.json](../spec.json) の承認済み SHA-256 と照合した。タスク計画はチェックを未完了に正規化し、3 ファイルとも UTF-8、LF で計算した。

## タスクと要件への対応

| タスク | 要件 | 検証内容 |
|---|---|---|
| 2.1 | 1.1、1.3、8.1、8.4、9.1 | 型仮引数の順序と2ファイルの元位置を AST で照合した。空リスト、末尾カンマ、境界制約、既定値、const 仮引数、型仮引数付き `extern "C"` の診断位置と次の宣言への復帰を検証した。 |
| 2.2 | 2.1、2.3、2.5、8.4、9.1 | 非修飾・モジュール修飾呼び出し、型引数と値引数の順序、入れ子の `>`、型引数全体の範囲を AST で照合した。空リスト、末尾カンマ、`_`、具体化を関数値として使う式を拒否した。比較・シフト、struct・enum 構築、match パターンを確認した。`std` を import した単独の `checked_add::<i32>(1, 2)` は補助モジュールを要求せず、通常の `checked_add(1, 2)` は要求することを確認した。 |

公開コンパイル入口では、汎用宣言の最初の型仮引数に `generic function declarations are not yet supported`、型引数付き呼び出しの `<...>` に `explicit type arguments on function calls are not yet supported` を出す。共通の `validate_for_compilation` が意味解析、関数表の構築、C 名の割当てより前に返る。単一ファイルの入口と、import 先の汎用宣言・defer 内の明示呼び出しを含む複数ファイルの入口で確認した。

旧 `generic_function` 文書例の期待診断と `ordinary::<i32>(1)` の構文拒否テストを今回の契約に合わせた。既存の不正な構築式・パターンの検査は引き続き同じテストで行う。

## 検証結果

Windows x86_64 MSVC、rustc 1.100.0、PowerShell 7.7.0、GCC 16.2.0、Clang 23.1.3 を使用した。C のビルド時は `TMP` と `TEMP` を `target/task-2/tmp` に設定した。GCC と Clang は MSYS2 UCRT64 のものを使用した。

標準検証の初回は13段が成功し、`float-release` で終了 1。ワークツリー内に複製した PowerShell が配布物の内部パスとして記録され、16構成すべてで `portable executable not inventoried` になった。初回ログは `target/task-2/run-compact.log` と `target/test-logs/20261122T121325857Z-1f59e3f641f14f6e98306807b3d33eb9/` に保存した。再実行では同じ PowerShell をワークツリー外の一時ディレクトリに複製し、浮動小数点の記録で外部ツールのパスになることを確かめた。

| 検証 | 結果 |
|---|---|
| RED `cargo test --locked --lib unfinished_generic_functions_are_rejected_before_semantics` | 終了 101。開始版は `fn identity<T>` の `<` に構文診断を出し、`T` の暫定診断を期待した検査が失敗した。ログは `target/task-2/red.log`。 |
| `cargo test` | 終了 0。1,596 成功、失敗・無視 0。追加 8 件。 |
| `cargo clippy --all-targets -- -D warnings`、`cargo fmt --check` | ともに終了 0。Clippy の警告 0。 |
| `python3 tests/generic_types/docs.py` | 終了 0。受理 5、拒否 13、コードブロック 19。 |
| `tests/generic_functions/compare_baseline.ps1` | 終了 0。210 入力 × 2 プロファイル × 3 入口で 1,260 観測。受理 1,178、拒否 82。生成 C と診断のバイト列、終了状態の差分 0。 |
| `tests/e2e/compare_baseline.ps1` | 終了 0。122 入力 × 2 構成で 244 実行。終了状態、タイムアウトの有無、標準出力の差分 0。 |
| `pwsh -NoProfile -File tests/run_compact.ps1` | 単独で再実行し、終了 0。14 段が成功し、失敗・無視・スキップ 0。 |

基準版には Task 1 の `d28c18cdabb6100a41961345f99b7becaddf1eb0` の CLI と API ドライバーを使用し、実行ファイルの SHA-256 が [Task 1 の記録](task-1.md) と一致することを確認した。候補版は `cargo build --locked` でビルドし、同じ API ドライバーのソースをリンクした。比較した2版にこのワークツリー上の同一入力パスを渡した。版、コマンドの出力と終了状態、実行ファイルと入力の SHA-256 は `target/task-2/` 以下の `.log`、`.exit` と `baseline-fast/manifest.json`、`candidate-final/manifest.json` に記録した。比較後の実装版との差分は補助モジュールを確認する Rust テスト内の不要な借用の削除のみ。

生成 C の実行結果は GCC C11 `-O0` と Clang C11 `-O2` で比較した。結果は `target/task-2/e2e-final/compare.json` にある。

標準検証の再実行ログは `target/task-2/run-compact-retry.log` と `target/test-logs/20261122T123907897Z-b980da271d6846f080ff22e4958cae98/` にある。

| 標準検証の段 | 成功数 |
|---|---:|
| rust | 1,596 |
| snapshot | 122 |
| arith | 9,564 |
| gcc-e2e、clang-e2e、gcc-e2e-o2、clang-e2e-o2 | 各 122 |
| gcc-e2e-c23、clang-e2e-c23 | 各 1 |
| contract | 1 |
| order-contract | 140 |
| order | 4 |
| float | 18 |
| float-release | 47 |

## 認知的・循環的複雑度

`cccc 1.8.0 --no-cache --table` と JSON 出力を、変更した Rust ファイル7件に同じ設定で適用した。前後とも終了 0、解析エラー 0。関数・クロージャは 349 → 364、認知的複雑度の合計は 518 → 555、循環的複雑度の合計は 793 → 833。全関数の測定値は `target/task-2/cccc-{before,after}.{txt,json}` にある。

| 処理 | 変更前 認知的 / 循環的 | 変更後 認知的 / 循環的 |
|---|---:|---:|
| `parse_function` | 0 / 1 | 0 / 1 |
| `parse_extern_function` | 7 / 6 | 7 / 6 |
| `parse_function_header` | 1 / 2 | 3 / 4 |
| `parse_type_parameters` | 4 / 4 | 7 / 7 |
| `parse_struct_definition` | 13 / 6 | 13 / 6 |
| `parse_enum_definition` | 20 / 9 | 20 / 9 |
| `parse_infix` | 1 / 7 | 1 / 7 |
| `parse_call` | — | 0 / 1 |
| `parse_constructor` | 12 / 7 | 25 / 12 |
| `inferred_type_argument` | — | 3 / 5 |
| `checked_call` | 0 / 1 | 0 / 1 |
| `validate_for_compilation` | 0 / 1 | 1 / 2 |
| `unfinished_generic_function_diagnostics` | — | 8 / 5 |

`parse_constructor` の増分は共有の型引数リストに続く呼び出しの識別、`_` の検査、有効な後続トークンがない場合の診断による。通常呼び出しと明示型引数付き呼び出しは `parse_call` で同じ値引数の解析を使う。

## Review Verdict

タスク計画の指定に従い、差分、承認済み設計、検証ログをインラインで確認した。

- VERDICT: APPROVED
- TASK: 2.1–2.2
- MECHANICAL_RESULTS:
  - Tests: PASS。上表の終了状態とログを確認した。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。Clippy、fmt、cccc を確認した。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: VERIFIED。`target/task-2/red.log` の期待位置と実測位置の差を確認した。
- FINDINGS: なし
- REMEDIATION: なし
- SUMMARY: 構文・AST・暫定診断と checked 補助モジュールの収集条件が Task 2 の契約に合う。

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 2.1–2.2 の完了
- EVIDENCE: `578b70fc3fb5155f035302909b3f867e8f2edef8` の実装と上表のコマンド、終了状態、ログ。
- GAPS: レビューはインライン方式。検証範囲は Task 2.1–2.2。
