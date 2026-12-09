# 設計レビュー記録

2026-11-05。独立したnative reviewer（Claude Code subagent、model opus、読み取り専用）が、要件・research.md・設計review gate・既存コードと照合した。

| 回 | 判定 | 指摘 | 対応 |
|---|---|---|---|
| 1 | NEEDS_REPAIR | 必須2（属性の算法が既存`#[export]`の重複・回復・spanを再現しない、`main`検査の前提が誤り＝structは索引に残る）、軽微7（field名の二重診断、Unit field、StructSchemaのrepr flagが不要、63/31文字の説明、layout probeの詳細、test fileの一覧、macroの範囲） | 全件を修正。9件目に応じて要件3.2・3.3をobject-like macroへ絞った |
| 2 | NEEDS_REPAIR（必須なし） | 軽微2（重複の位置、既存testの更新方針の文言の残り） | 修正 |

修正2回で必須の指摘が残らなかったため、gateをPASSとした。

最終版のSHA-256: design.md `c359c61e0cd996194f578f56f512d0e2c7fe6cea8f42646c2352b17821a7179e`

## 要件のレビュー後の変更

- 5.3: `extern "C"`・`#[export]`の対象外の型の診断文が4.3・4.4に従うことを明記した（設計中に発見。位置と件数は従来どおり）。
- 3.2・3.3: 「macroとして定義する名前」を「object-like macroとして定義する名前」へ絞った（設計レビューの指摘9）。

変更後の要件のSHA-256は`2aeac2e1610afa2d585fe6c50a800e490bd70da4584de4885d6d89a1c620ab3b`。上の2点は要件レビュー（`de5047f…`）の対象外である。
