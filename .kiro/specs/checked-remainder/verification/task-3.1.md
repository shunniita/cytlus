# 3.1 剰余の利用文書を同期する

対象版は `071f3ff5`。README両言語、利用ガイド、steeringの5文書を同期した。商の丸め方と剰余の符号、除数0と符号付き最小値÷−1の扱い、標準型の使い方を案内する。

## Review Verdict

- VERDICT: APPROVED
- TASK: 3.1
- MECHANICAL_RESULTS:
  - Tests: PASS。ガイドから抽出した例をgcc・clang、C99/O0、両profileで実行し、4実行とも終了42。完全一致するローカル `std.cyt` を置いた2検証は終了1、C出力なし。
  - TBD/TODO grep: CLEAN
  - Secrets grep: CLEAN
  - Static checks: PASS。最終文書5件、実行入力8件のハッシュとリンクを照合した。文書差分のためccccは対象外。
  - Boundary: WITHIN
  - Boundary audit: CLEAN。通常・折り返し・検査付きの剰余を区別し、同梱版を選ぶ規則を案内した。
  - RED phase: N/A。実装前の未定義診断はTask 1.1を参照。
- FINDINGS: 修正必須の指摘なし。入力とガイドの一致、例の原本とローカル版の診断を独立に照合した。
- REMEDIATION: なし。
- SUMMARY: 原本と結果は `target/checked-remainder/task-3.1/`。
