# 3.1 除算の利用文書を同期する

開始版は `4543326`。README両言語、利用ガイド、steeringの5文書を同期した。0方向に丸めた商、ゼロ除数と符号付き最小値÷−1、標準型の使い方を案内する。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.1
- MECHANICAL_RESULTS:
  - Tests: PASS。ガイドから抽出した例をgcc・clang、C99/O0、両profileで実行し、4実行とも終了42。ローカル `std.cyt` を置くと両profileとも終了1で、2か所を診断しC出力は空。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。最終文書5件と実行入力8件のハッシュ、リンクを照合した。文書差分のためccccは対象外。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。通常演算の停止、`checked_div` が返す `None()`、freestandingのhandlerを要する条件を案内した。
  - RED phase: N/A。実装前の未定義診断はTask 1.1を参照。
- FINDINGS: 初回レビューで既存の「ゼロ除算は常に停止する」という説明と新しい契約の食い違いを確認した。
- REMEDIATION: 通常・折り返し演算の定数0診断と実行時0の停止を明示した。READMEとfreestandingの説明も停止の範囲に合わせ、debug/release計画と現行の出力profileの用語を整えた。独立再レビューで指摘解消を確認した。
- SUMMARY: 原本、実行コマンドとハッシュは `target/checked-division/task-3.1/`。
