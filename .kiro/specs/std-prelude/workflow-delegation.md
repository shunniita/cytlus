# Workflow Delegation Record (`std-prelude`)

## 委譲範囲と利用者方針決定

- **起点となる利用者判断**: 2026-12-03 コミット `d8d5165d`（[brief.md](brief.md)）にて確定した設計方針、およびユーザー指示（`/goal このプロジェクトの完成を最終目標とします。完成に向けて作業を継続的に実施してください`）に基づく継続的な仕様策定・実装委譲。
- **承認済み方針（`brief.md` 要約）**:
  - すべての `.cyt` ファイルで `import std;` を書かずに同梱 `std` を `std.` 修飾参照で利用可能とする。
  - ローカル `std.cyt` による同梱 `std` の上書き規則を廃止し、`std` を予約モジュール名とする。
  - 既存の `import std;` は互換用 no-op として受理する（重複・位置誤りの既存診断は維持）。
  - `Some(1)` 等の非修飾名解決の拡張は本仕様に含めず、`std.` 修飾維持＋未使用同梱 `std` 関数の生成 C 除外を維持する。
- **人間による正式承認の保留**:
  - 各工程の `approvals.<phase>.approval_kind` は `"provisional"`、`human_reviewed` は `false` のまま保持する。正式な人間承認、リモートへのプッシュ、PR 作成およびマージは利用者が別途行う。

## 独立レビュー記録

1. **Requirements (`requirements.md`)**:
   - **Round 1 (`5862c49a-8caf-461f-b30b-3639c57980b2`)**: `NO-GO` — `std` 予約の対象宣言位置（`extern "C" fn`・仮引数・`for` 反復変数・汎用型仮引数等）、ローカル `std.cyt` がディレクトリ/読込不能の場合・I/O エラー非重複、非修飾 `Option`/`min`、未使用 `std` 関数非出力比較範囲、検証例範囲の明確化を指摘。
   - **Round 2 (`5862c49a-8caf-461f-b30b-3639c57980b2`)**: `GO` — 全 Critical / Important 指摘を解消し通過。
2. **Design (`design.md`・`research.md`)**:
   - **Round 1 (`386565df-24c1-48d3-8944-2a62a0435bac`)**: `NO-GO` — `ModuleInput::BundledBytes` (`src/stdlib/bytes.cyt:1`) 由来の `import std;` Span 誤記録、AST 判定の `MatchArm::pattern` 漏れ、`traits::collect_names`・`module_imports` 表現、既存影響テスト範囲2件、`<cytlus:std>` 不変条件の固定、検証計画セクションの欠落を指摘。
   - **Round 2 (`8ba19b58-3c0e-46ab-adf2-fab4e52b3223`)**: `GO` — 全 Critical / Important 指摘を解消し通過（Minor として既存 doc 検証スクリプトマニフェスト同期と `src/checked_operations.rs:113` との共存注記を取り込み済み）。
3. **Tasks (`tasks.md`)**:
   - **Round 1 (`9511e6ed-3ac2-4069-985d-6de10d198239`)**: `NEEDS_FIXES` — 単独サブタスク親項目（`2.`/`2.1`）の整理、`_Boundary:_` / `_Depends:_` 記述規則、`1.2` の `Parser::new_without_implicit_std` 配線明記、`37c76e20` 差分検証の独立タスク化、`tests/checked_shifts/run_matrix.py:485`（24 件）と `tests/traits/docs.py --document docs/STD.md` の明記、書記作業の除外を指摘。
   - **Round 2 (`77dbbc21-d58b-446f-be49-05f2c8fc43fc`)**: `NEEDS_FIXES` — 技術内容は全解消、`_Boundary:_` の正記述統一および `_Depends:_` のグループ間依存整理の2点を指摘。
   - **Round 3 (`d42a291d-2010-46fc-a8e6-4e2b30d5b4fe`)**: `PASS` — 指摘ゼロで通過。

## 固定成果物ハッシュ（UTF-8 LF / 未完了チェックボックス基準）

- `requirements.md`: `1af50c090ca6d1d6dcace06b0f7c4529e0e20dbaa2c54e44c0d81dbbddba686a`
- `design.md`: `16afa0cc303d2127ef07c857e8144fa0d983dc21f8307aeba504301e2c5c7c06`
- `research.md`: `ce77177fd4f956d01ab954c67bebffacd3fd86a66b359afc6aef445114b651b7`
- `tasks.md`: `2578816c03206879a7cccf0a3ba934a1f93ea1abee1e6f058480985869cc40da`

## 実装の独立レビュー

- **2026-12-03 Codex（`94b9da1a` 対象）**: `request changes`。動作上の反例は無し。指摘は検証と文書の4件（差分比較が `import bytes;` 併記の入力を外し診断位置を比べていない、掲載例が実行検証に繋がっていない、予約診断の位置を空文字列で比べている、`GENERIC_TYPES.md`・`LANGUAGE_SPEC.md`・`tech.md` に旧規則の記述が残る）。`1d5e16e7` で4件とも対処し、差分比較を再実行した（4.1が748件、4.2が176件、`declaration_errors/*` 以外は全件一致）。`validated::validate_program` に AST を直接渡す経路では「requires a direct import」診断に到達し得るが、差分以前からある公開API上の経路のため残した。
