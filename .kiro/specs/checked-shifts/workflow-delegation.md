# 工程進行の記録 (`checked-shifts`)

## 委任の範囲と条件

- 継続作業 (`/goal`) における継続実施の委任のもと、`requirements`、`design`、`tasks`、および実装・検証を順に進め、各工程で独立サブエージェントによるレビュー (`GO` / `PASS`) を通過した版のみを仮承認 (`approval_kind: "provisional"`, `human_reviewed: false`) として採用する。
- 次は委任に含めない（ユーザー判断待ちとして保留する）:
  - 正式な人間による仕様承認 (`human_reviewed: true`)
  - リモートへの `git push`、PR 作成、および `main` へのマージ・リリース判定
  - `wrapping_shl` / `wrapping_shr` など別機能仕様の追加実装

## 独立レビュー記録

- **Requirements (`requirements.md`)**:
  - Pass 1: `NO-GO`（Critical 1・Important 2・Minor 3）。停止時と `?` 早期返却時の `defer` の区別、負の対照5種と freestanding 単独リンクの具体化、期待型のフォールバック条件を指摘。
  - Pass 2（Codex、読み取り専用）: `NO-GO`（Critical 1・Important 3・Minor 2）。中断までに実行した副作用の扱い、診断の順序、単独リンクの条件、符号付き型への変換の移植性を指摘。
  - Pass 3（Codex、読み取り専用）: Pass 2 の解消を確認。残った Important 2（実引数の式に対する独立診断の扱い、単独リンクの保証範囲）は文言の限定だったため、反映して往復を終えた。仮承認版（UTF-8 LF）SHA-256: `7f6c5c7b4e0321310a6ed53202bf0f2b9dd6df0d7adade2262dca81769c818bf`。
- **Design (`design.md`)**:
  - Pass 1（Codex、読み取り専用）: `NO-GO`（Critical 0・Important 2・Minor 2）。開始版バイナリの出所の検証、失敗時に止まらない実行手順、`0u` の要否の説明、全組合せテストの量の先行判定を指摘。具体的な手順と記述の修正だったため、反映して仮承認とした。作業計画の独立レビューで設計との整合もあわせて確認する。仮承認版（UTF-8 LF）SHA-256: `edd6bd229f53719e6e9303e1e2b4102db608f44dec5f3615a899c5cc763c2431`。
  - Pass 2（Codex、読み取り専用、作業計画のレビューと同時）: Pass 1 の4件の解消を確認。新たな Important 3（生成Cの構造検査を32構成の自動ゲートに入れる、ビルドのログを `Invoke-CapturedCommand` で残す、Cフラグを掲載例の検証に移す）を設計と作業計画の両方に反映して往復を終えた。再承認版（UTF-8 LF）SHA-256: `9ef9deceea6791aaa6aefadcfc59cda0472142ce8fbc8601fe6a65aa300f45d9`。
- **Tasks (`tasks.md`)**:
  - Pass 1（Codex、読み取り専用の Task-Graph Sanity Review）: `FAIL`（Critical 0・Important 3・Minor 2）。上の3件に加え、中断規則を外側の検証コマンドに限ること、6.3 の分割を指摘。反映して往復を終えた。仮承認版（UTF-8 LF、完了欄を未完了に正規化）SHA-256: `6504fcda8ca9a2ed5ae0bd582bf10b9eb5603875308a06f9d3b95644373f68ac`。

## 実装後レビューの反映

実装後コードレビュー（Codex）は3回行った。`998ce52` の指摘6件を `e6032ed` で直し、その再レビューで6件の解消と新たな指摘6件（下記の整合性指摘を含む）を受けて `af187c8` で直した。3回目（`0602fab`）では残り3件が記録と文言の精度に関するものだけだったため、反映して往復を終えた。このレビューの整合性指摘を受け、要件2.2と設計で通常文脈の診断抑制の適用範囲を明記し、開始版の `checked_rem` と候補版の両演算で確認した要件1.4の例外を参照した。互換比較で必須の `--build-record` は、`e6032ed` で設計と作業計画に追記済みである。

[spec.json](spec.json) の `approval_history` は `998ce52` に記録された仮承認と独立レビュー判定を対象版の SHA-256 に結び付ける。`approvals` は改訂版の SHA-256 と再レビュー待ちの状態を示す。実装後コードレビューの判定は `post_implementation_review` に記録する。改訂版の仮承認と正式な人間承認は保留する。
