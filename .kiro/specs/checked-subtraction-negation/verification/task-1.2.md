# 1.2 型、名前、既存加算の公開契約を検査する

開始版は `a06e495`。両演算を公開Rust APIから使い、同梱 `std` の直接性、ローカル版優先、無修飾の名前、引数の型・個数・値域を診断位置で検査した。同梱の `Option` による型決定、既知引数の優先、既定の `i32` と同名の別宣言を区別し、符号なしの `checked_neg` を拒否することも確認した。既存加算だけの失敗は、公開SourceMapの元の表示名を保持する。

## Review Verdict

- VERDICT: APPROVED
- TASK: 1.2
- MECHANICAL_RESULTS:
  - Tests: PASS。対象unit 1件と公開API・既存算術のintegration 36件が成功し、終了0。`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo build --locked --release` も終了0。コマンドと原本は `target/checked-subtraction/task-1.2/verified/`。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。`cccc 1.8.0 --no-cache` はRust 3ファイル、429関数、解析エラー0。`git diff --check` は終了0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。既存演算の未定義扱いを調べる2テストは、要件に沿って未実装の `checked_mul` で検査するよう同期した。変更前は `checked_sub` の診断が変わったため終了101。原本は `task-1.2/before-existing-contract-sync/`。
  - RED phase: VERIFIED。名前の変更前の診断は1.1と上記に保存済み。
- FINDINGS: 修正必須の指摘なし。標準型だけを使う入力、通常の減算、既存加算の診断、文字列やコメント、他の予約名を開始版と両profileで比較した。生成C・診断・終了値は全24観測がバイト単位で一致した。原本は `task-1.2/byte-compare/receipt.json`。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューは保存されたハッシュ、生成Cと診断の比較、型の決定と拒否例を確認した。全型の実行と32構成は後続で検証する。
