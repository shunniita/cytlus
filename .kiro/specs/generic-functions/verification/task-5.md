# Task 5 具体化から標準Cを生成する

開始版は `f7d56837482ca9e5a040502a2dd8472141634f1d`。検証対象はこの記録を含むコミットの実装とテスト。要件・設計・タスク計画のUTF-8 LFでのSHA-256を [spec.json](../spec.json) の承認記録と照合した。タスク計画のチェック欄は未完了に正規化してから計算した。

## 要件との照合

- 5.1。具体署名、本体の型、一時領域から配列wrapperを収集した。型引数で長さを指定した配列のwrapperを、入れ子の要素型から順に一度ずつ出力する。名前レジストリが既存のexternとローカル変数との衝突を避け、同じ入力で同じCを出力することを確認した。
- 5.2。具体化ごとに内部リンケージの宣言と定義を出力し、解決済みの関数IDから直接呼び出す。二つの呼び出し元が `first::<i32>` の定義を共有する。bool、利用者定義のcopy型とmove型、`Option<T>` の構築と分解、汎用関数間の呼び出し、`[T; 2]` の引き渡しを実行した。
- 値引数は `1, 2`、配列要素は `3, 4`、戻り値評価は `5`、deferは逆順の `6, 7` を各1回記録する。通常の `#[export]` 関数をCから呼び、参照を渡す具体化とexternの呼び出しを経て戻り値 `4` を得ることをC側の固定期待値で確認した。

ルートモジュールで宣言された関数の具体化を公開入口から生成できる。非ルートモジュールの汎用関数の具体化と、具体化を一つも要求しない入力には暫定診断を残した。Task 6で複数モジュールと到達性を統合し、Task 7で診断と公開入口を仕上げる。Task 5の出力は検査済みの具体化をすべて含む。

## 検証

Windows x86_64、rustc 1.100.0、GCC 16.2.0、Clang 23.1.3。検証プロセスのPATH先頭に `C:\msys64\ucrt64\bin` を置いた。GCCの子プロセスが初回に `0xc0000139` で起動できなかったため。

| コマンド・対象 | 結果 |
|---|---|
| `cargo test --locked` | 終了0。1,626件成功、失敗・無視0。 |
| `cargo clippy --all-targets --locked -- -D warnings` | 終了0。Clippy警告0。 |
| `cargo fmt --check` | 終了0。 |
| `codegen_values.cyt` と `codegen_order.cyt` の生成C | hosted、GCC/Clang × C99/C11/C17/C23 × `-O0`/`-O2`。各例16構成の `-pedantic-errors` 付きビルドと実行はすべて終了0。 |
| 既存スナップショットとの直接照合 | CLIで生成したCを改行と末尾空白を正規化して比較し、122件一致。既存の期待出力に変更なし。 |

ログと生成Cは `target/task5/` にある。`run_compact.ps1` と `compare_baseline.ps1` は親作業の本体チェックアウトで実行予定。freestandingを含む受入マトリクスはTask 9で検証する。

## 認知的・循環的複雑度

`cccc 1.8.0 --no-cache` の表とJSONで変更前後を比べた。既存Rust 10ファイルで解析エラー0。関数・クロージャ1,236 → 1,268、認知的複雑度の合計1,233 → 1,243、循環的複雑度の合計2,270 → 2,313。追加テストは関数・クロージャ4件、認知的0・循環的4、解析エラー0。

| 関数 | 認知的 / 循環的 |
|---|---:|
| `allocate_function_names` | 8 / 6 → 10 / 7 |
| `allocate_ordinary_names` | 13 / 10 → 14 / 11 |
| `source_declarations` | 4 / 5 → 6 / 6 |
| `format_signature` | 2 / 2 → 4 / 3 |
| `validate_for_compilation` | 4 / 3 → 5 / 4 |
| `planned_temp_sites` と追加の `planned_body_temp_sites` | 3 / 3 → 0 / 1 と 3 / 3 |
| 追加の `into_codegen` と `function_uses` | 各 0 / 1 |

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 5.1〜5.2
- EVIDENCE: 承認済み仕様、Rustテスト、生成Cの32件のビルドと実行、スナップショット122件、複雑度計測。
- GAPS: この作業ツリーでの標準検証と開始版比較は親作業へ引き継ぐ。

- 本体リポジトリで `e70997f` を単独検証した。`tests/run_compact.ps1` は終了0で全14段成功（Rust 1,626件、スナップショット122、算術9,564、E2E各122、float 18、float-release 47）。`compare_baseline.ps1` は開始版 `d28c18c` との比較で両方とも終了0、210入力・1,260観測で差分0。
