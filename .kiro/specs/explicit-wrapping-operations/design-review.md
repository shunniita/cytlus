# explicit-wrapping-operations 設計のレビュー記録

## 状態

- 対象: [design.md](design.md)、[research.md](research.md)。初版は `7b8d50a`（2026-10-08 15:47Z）。
- 判断状態: レビューゲートは **PASS**。[workflow-delegation.md](workflow-delegation.md) の委任に基づき、tasksの生成へ進む。人間による設計レビューと承認は未実施で、`spec.json` の `human_reviewed` は `false` のままにする。
- 承認済み要件（`requirements.md`、SHA-256 `ba9828260d075028fe8efa6a5e804b6ea5871836e8cdab2fad22400af170a68f`）は変更していない。

## kiro-spec-designのレビューゲート

- 機械的な検査: 要件の受入基準43件すべてがRequirements Traceabilityに現れる（スクリプトで確認）。Boundary Commitments、Out of Boundary、Allowed Dependencies、Revalidation Triggers、File Structure Planに空欄やプレースホルダは無い。図の構成要素はFile Structure Planの行に対応する。
- 判断: 境界、依存の向き、タスクへ分割できる粒度、投機的な抽象化が無いことを確認した。要件と矛盾する点、要件の追加を要する点は見つからなかった。

## 独立レビュー

### Codex

- ローカルのCodex CLI（`codex-companion.mjs adversarial-review`）は、既定モデル `gpt-6.1-sol` と `gpt-6-sol` のどちらも「ChatGPTアカウントでは未対応」で起動できなかった。
- 代わりにPR #34で `@codex review` を依頼し、`7b8d50a` に対して指摘1件（P2）を受けた。

| 指摘 | 対応 |
|---|---|
| 同じ保留グループに `wrapping_neg` が複数あり、符号なしへ確定すると、最初の1件しか診断されない。即時の経路では各呼び出しが診断されるので食い違い、要件1.9を満たさない呼び出しが残る（`wrapping_add(wrapping_neg(1), wrapping_neg(2)) == x`、x: u8） | 取り込んだ（`c215792`）。全ての `WrappingNeg` を調べ、この確定で既に出た診断を引数の内側に含むものだけを飛ばす規則に改め、5例の表を加えた |

### agy（Gemini）

`7b8d50a` を対象に、要件から組み立て直す観点、隠れた前提、より単純な代替、失敗モード、証拠の照合と、日本語の文章を見てもらった。引用した行番号10件はすべて実ソースと一致した。

| 指摘 | 重要度 | 対応 |
|---|---|---|
| 調査記録の「`int` の精度が64bit以上」が、幅と読み違えられうる | 低 | 取り込んだ。精度（符号bitを除く値のbit数）が64以上、つまり幅が65bit以上と書き分けた |
| `u8`〜`u64` がパディングビットを持たない前提が明記されていない | 低 | 取り込んだ。不変条件3に `uintN_t` の別名であること（7.20.1.1）を加えた |
| `wrapping_neg` を `wrapping_sub(0, x)` のhelperで代用する案 | — | 問題なしとの結論。実引数の追跡と評価順序の単純さから専用helperを維持する |
| 同じグループ内の複数の `wrapping_neg` で診断件数が食い違う | 中 | Codexの指摘と同じ。`c215792` で対応済み |
| 不変条件2の「`0u +`、`0u -`、`1u *`」が、減算を `0u -` と誤読させうる | 低 | 取り込んだ。加算と減算は `0u +`、乗算は `1u *`、符号反転は `0u -` と対応を明記した |
| 日本語の文章14件（直訳調、口語的な表現、主語や対象の曖昧さ） | — | 意味を変えないものを取り込んだ。「公開経路」は「公開メソッド」、「無言」は「診断なし」、「兄弟の型」は「もう一方の引数の型」などに改めた。テストが順序を「規定する」という案は意味が変わるため採らず、テストが確かめている内容を書いた |

技術的な意味、要件番号、引用、コードの識別子が変わっていないことを差分で確認した。

### tasksの独立レビューに伴う修正

[tasks-review.md](tasks-review.md) の1回目の指摘のうち3件はdesignの記述にも及んだため、`25e2884` の後に次を改めた。

- arith harnessの記述から、存在しない行数のassertを除いた。実際に固定されているのは、helper数、描画後の `static inline` 数、calleeごとの停止・非停止の行、集約関数の数である。
- WrappingTypingのテスト項目の参照先を、例の無い「Goals」から、WrappingTypingの節の最後の項目に改めた。
- Implementation Readinessの実装順序を、tasksと同じ順（helper・計画の公開・名前・C生成を先に用意し、呼び出しの認識と型付けを最後に有効にする）に改め、理由を書いた。

## 残る判断

- 診断の文面と位置（design.md の Error Handling の表）は、人間のレビューで確認してほしい。
- `wrapping_shl`／`wrapping_shr` の送り先は決めていない。roadmapに「未定」として読み替えの行を加える。
