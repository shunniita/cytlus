# 1.2 型と名前の公開契約を固定する

開始版は `bd92e56`。新規の公開APIテストで引数の整数型、期待される標準 `Option` と既定の `i32` をそれぞれ確かめた。`Option` の型引数が違う場合と、同名の別宣言の場合は型エラーになる。直接importの欠落、別ファイルだけのimport、同形のローカル `std.cyt`、引数の型・個数・値域、名前だけの参照を実際の診断位置で検査した。

- 開始版の旧テスト2件は、`checked_add` に出る診断を未定義と期待して終了101。承認済み要件に従い、他の予約名が未定義のままであることを `checked_sub` で検査するよう同期した。原本は `target/checked-addition/task-1.2/before-existing-contract-sync/`。
- `cargo test --locked --lib unlisted_overflow_style_names_stay_undefined` は1件、`cargo test --locked --test checked_addition --test wrapping_checks --test reserved_overflow_names --test standard_option_result` は29件成功。どちらも終了0。`cargo fmt --check` も終了0。原本は `task-1.2/verified/`。
- 同梱型、コメント・文字列中の `checked_add`、ローカル `std`、通常の `+`、未実装の予約名3つを開始版 `30f70cd` の保存compilerと比較した。7入力をhostedとfreestandingで実行し、8件の生成C、6件の診断、全終了値がバイト単位で一致した。入力、両compilerと出力のSHA-256は `task-1.2/byte-compare/receipt.json`。
- `cccc 1.8.0 --no-cache` は変更対象のRust 3ファイルで425関数、解析エラー0、終了0。追加テストの最大値は認知3、循環3。保存先は `task-1.2/verified/cccc.json`。

## Review Verdict

- VERDICT: APPROVED
- 独立Codexレビューで対象3ファイルと互換性比較の原本を確認し、修正必須の指摘はなかった。全8型の固定値照合と全32構成は後続の検証で扱う。
