# Task 2.2 layout計測と16構成の実行入口の完了検証

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: AC 7.1・7.2と7.5の16構成部分。`tests/repr_c/layout.cyt`（repr(C) struct 11個）、生成Cを改変せず取り込み別tagの写しと`sizeof`・全`offsetof`を比べる`tests/repr_c/layout.c`、gcc/clang×C99/C11/C17/C23×O0/O2でlayout probeと往復caseを実行する`tests/repr_c/run_matrix.ps1`（`-NegativeControl`付き）を追加した。
- EVIDENCE: 最初の実行`target/test-logs/repr-c/20261104T172015137Z-53328/`は52観測すべて成功（変換4、layout 16、往復16、陰性対照16。陰性対照は写しの`PadU8U64`のfield順を入れ替えると全構成でprobeが非0）。
- EVIDENCE: reviewer指摘（`__COUNTER__`の非ISO、空のcase一覧の検査順、`git rev-parse`の結果未確認）を修正した後、`pwsh -NoProfile -File tests/repr_c/run_matrix.ps1 -NegativeControl`をexit 0で再実行した（`target/test-logs/repr-c/20261104T172305701Z-47356/`、`target/repr-c-task22-rerun.log`）。gcc・clangの`-std=c99 -pedantic-errors -fsyntax-only`で`layout.c`が成功した。
- EVIDENCE: 独立native reviewer（kiro-reviewer、opus）がAPPROVED。入力のhashが証拠と一致すること、変換・compile・往復・欠けた構成・置換の不一致がいずれも失敗として伝わることを確認した。
- GAPS: 陰性対照は1種類の入れ替えだけ。runの時点ではファイルが未追跡で、入力hashと`git status`の記録で同一性を示す。
- NOTES: 実装はsubagent（sonnet）、軽微な修正は担当agent。正式な利用者承認は保留。
