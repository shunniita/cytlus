# 3.1 利用文書を同期する

開始版は `e0ceddf`。日英README、言語仕様、技術steering、ロードマップを更新した。減算の8型と符号反転の符号付き4型、直接import、ローカル版の優先、型決定の順、値域外の `None()` を記載した。既存の加算の節と、旧要件を置き換える2名の範囲を維持した。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.1
- MECHANICAL_RESULTS:
  - Tests: PASS。言語仕様から抽出した例をgccとclangのC99、hostedとfreestandingでビルドし、全4実行が終了42。生成Cは停止入口を参照しない。同形のローカル `std.cyt` を置いた2実行では両名を診断し、終了1でC出力は空。検証コマンドは終了0。原本は `target/checked-subtraction/task-3.1/`。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。文書5ファイルのSHA-256、実行入力8件のSHA-256、リンク、差分の範囲を照合した。`git diff --check` は終了0。
  - Boundary: WITHIN
  - Boundary audit: CLEAN
  - RED phase: N/A
- FINDINGS: 修正必須の指摘なし。
- REMEDIATION: なし。
- SUMMARY: 独立Codexレビューで、利用手順と例が承認対象の要件に対応すると確認した。正式承認は保留。
