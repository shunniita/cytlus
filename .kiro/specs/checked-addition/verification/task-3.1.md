# 3.1 利用文書と実行例を同期する

開始版は `3400004`。日本語の言語仕様、日英READMEとsteeringを更新した。通常の `+`、折り返し、`checked_add` の結果を示し、同梱 `std` の直接import、ローカル優先、整数型の決め方、引数側の停止を記載した。旧仕様の要件1.12を置き換える範囲は `checked_add` に限る。

旧文書に残った `checked_*` 一律未実装の記述、日英READMEのmodule一覧に抜けていた `pub enum`、ロードマップでリテラルの字句分類と `usize` / `isize` の型検査を区別していなかった記述を同期した。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.1
- MECHANICAL_RESULTS:
  - Tests: PASS。仕様から例をそのまま抽出し、gcc・clangのC99/O0と両profileで実行した。4実行すべて終了42。同じ入力の隣に同形の `std.cyt` を置いた2実行は終了1、同梱版を要求する診断がありC出力は空。検査コマンドは終了0。原本は `target/checked-addition/task-3.1/`。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。文書5ファイルのSHA-256、既存観測の8ハッシュ、リンクと対象差分を `audit_docs.py` で確認。`git diff --check` も終了0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: N/A
- FINDINGS: 修正必須の指摘なし。
- REMEDIATION: Claude Codeの確認範囲を補い、技術steeringを含む5ファイルのハッシュを保存した。仮引数の型が期待型になることは `type_argument` と `operand_type` の接続および1.2のRustテストで照合した。
- SUMMARY: Claude Code Sonnetの独立レビューと原本照合で、利用手順・例・予約名の記述を確認した。正式な仕様承認は保留。
