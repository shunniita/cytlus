# 設計用C probeの確認記録

- 日付: 2026-10-02 UTC
- 対象: 手書きの標準Cによる生成形のモデル。Cyanコンパイラの実装・生成結果の検証ではない
- 入力: `sequencing.c`
- 再実行: `python3 .kiro/specs/expression-evaluation-order/design-probes/run_probes.py`
- 構成: gcc/clang × C99/C11/C17/C23 × O0/O2、計16構成
- 警告設定: `-pedantic-errors -Wall -Wextra -Werror`
- 結果: 16構成すべてcompile/run成功。各通常実行で13項目の固定値・traceを確認。別processで動的条件の非終了をentry marker＋0.25秒timeoutで確認
- gcc: Debian 14.2.0-19
- clang: Debian 21.1.8
- 完全ログ: `target/test-logs/evaluation-order-design-20261002T033448Z/summary.json`
- 入力SHA-256: `8df71f11a3421608074ac43f2a71db84d46c78ae743a9dd56068228bf5b042c5`

## 観測した範囲

値引数の順序、配列組立、structのfield記述順、call結果の配列field access、多次元read、代入先→右辺、aggregate値引数、短絡AND/OR、loop条件再評価、再帰のlocal保持、constコピー先の初期化。C11の終了仮定を避ける恒真loop形で、動的条件false時の終了、true時の非終了、および有限loopの条件再判定を確認した。

## 限界

この成功は設計承認・実装完了・feature検証GOを意味しない。plannerの網羅性、Pending型確定、命名キー、置換表、Cyan診断、Cyanから生成した実際のtrapと非終了はこのprobeでは検証していない。手書きloopのtimeoutは観測窓内の非終了を示し、数学的な無限実行の証明ではない。標準上の寿命制約は実行成功だけで証明せず、設計に禁止形と根拠を残す。全C処理系やABIを測ったものではなく、stack量や性能の保証も与えない。
