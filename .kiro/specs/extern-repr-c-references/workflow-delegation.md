# 委任の記録 (`extern-repr-c-references`)

プロジェクト完成までの継続実施指示（`/goal`、2026-12-01）および既存の仮承認運用方針（`human_reviewed: false`、正式承認・マージ・公開は後続で人間が確認する）に基づき、外部C関数への `#[repr(C)]` 構造体参照（`&S` / `&mut S`）の仕様策定（Requirements → Design → Tasks）を進める。各工程は読み取り専用の独立レビューを受け、指摘を解消して `GO` となった版の UTF-8 LF SHA-256（`tasks.md` は完了チェックボックスを未完了に正規化）を `spec.json` と本書へ記録してから次工程へ進む。正式な機能採用・マージ・リリース承認は保留。

## 独立レビュー記録

- **Requirements (`requirements.md`)**:
  - Pass 1（`Requirements Independent Reviewer`）: `NO-GO`（Critical 3件・Important 3件・Minor 2件を指摘）。
  - Pass 2（`Requirements Independent Reviewer (Pass 2)`）: 全指摘の解消を確認し **`GO`**。仮承認版（UTF-8 LF）SHA-256: `2a2e551a2ec897f643030b0a32f62fca83b3fef5146cb974bde73e8a8827ab51`（正式人間承認 `human_reviewed: false` は保留）。
- **Design (`design.md`)**:
  - Pass 1: `NO-GO`。境界の3節、`parameter_type_syntax` の署名維持、ファイル構成、属性順を指摘。
  - Pass 2（Codex、読み取り専用）: `NO-GO`（Critical 0・Important 4・Minor 2）。経路ごとの診断差、最適化を含む C 検証の構成、別翻訳単位の型互換と借用契約、互換コーパスの定義を指摘。
  - Pass 3（Codex、読み取り専用）: Pass 2 の指摘の解消を確認。残った Important 2・Minor 2（別翻訳単位のレイアウト照合手順、ハーネスが生成する入力の扱い、Rust 式の誤り、混在宣言の正例）は具体的な記述の追加・訂正だったため、反映して往復を終えた。仮承認版（UTF-8 LF）SHA-256: `4255aa84d4a9a0e7d839d2ba45941a1569144ce68e7cf934982942f6726ccfe4`。
- **Tasks (`tasks.md`)**:
  - Pass 1（Codex、読み取り専用の Task-Graph Sanity Review）: `FAIL`（Critical 1・Important 3・Minor 1）。6.3 の完了条件の循環、要件4.4の意図した差分の実行照合、コーパス採取の分割、ログ再利用規則との整合、`nm` 比較の `-fno-stack-protector` を指摘。
  - Pass 2: Pass 1 の解消を確認。残った Important 1（外部C境界の既存ケースを含む Rust テストの採取漏れ）を反映して往復を終えた。仮承認版（UTF-8 LF、完了欄を未完了に正規化）SHA-256: `c90a1c8ff942cf9b38e7613982e89fa5940ba413c65bb4a613da03d980a06694`。
