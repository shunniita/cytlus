# Workflow Delegation Record (`linux-float-qualification`)

- **起点**: 2026-12-06、要件（`caa7ed86`）と設計（`411de8fe`）を利用者が承認した後、利用者が「具体的な実装は Claude に任せる。設計で相談したいことがあるときだけ呼ぶ」と委任した。
- **委任の範囲**: タスク計画の確定、実装、検証、独立レビューへの対処。承認済みの要件・設計を変える判断が必要になったときは、利用者に相談する。
- **委任に含まれないもの**: push・PR・merge は機能ごとに利用者の許可を得る（タスク 6.3 を含む）。
- **人間による正式承認は保留**: タスクの `approval_kind` は `provisional`、`human_reviewed` は `false`。

## タスク計画の独立レビュー

Codex に、タスクグラフの健全性レビューを3回依頼した（読み取り専用）。

- **1回目**: `NEEDS_FIXES`。実測の準備、ランナーの失敗時判定、`_Depends_`、受入タスクの分割、Windows の前後比較の項目、CI の失敗検証の6件に対処した。
- **2回目**: `NEEDS_FIXES`。候補の概要行の条件、`Test-FloatRecord` を使う完了条件、受入用 root への複製の形、`-InspectComplete` の明記の4件と、前回の残りに対処した。Kiro の手順の上限（再確認1回）を超える3回目は、利用者の許可を得て実施した。
- **3回目**: `NEEDS_FIXES`。2.3 の概要行の条件を `-CandidateLog` の読み取り規則と一致させることと、6.2 の 4.1 への依存の2件に対処した。この修正後の版は Codex の確認を経ておらず、最終確認は Claude が行った（inline）。

## 記録上の食い違い

`design.md` の CI の節は、候補を作れない場合の `float-release` の失敗を `complete candidate available` と書いている。`-CandidateLog` 経路で最初に出る診断は `No unique qualified float candidate`（`tests/float/test_release.ps1:22`）で、`complete candidate available` はその後の候補directoryの有無の検査の文言である。タスク 6.3 は前者で確認する。
