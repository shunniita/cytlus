# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮許可。人間レビューは保留。
全タスクは順次実行する。詳細なファイル所有と契約は`design.md`を参照。

- [x] 1. for文のコンパイラ統合
- [x] 1.1 受理・拒否・元ソース位置の統合テストを準備する
  - 省略8通り、必要区切り、予約語、自己参照、更新scope、非mut・非bool、return不足、後続関数回復を固定する。
  - 保護loop、全節のstorageとC名、wrappingの検証を追加する。
  - 現実装でfor未対応のREDを完全ログへ保存し、仕様に沿うテストと実測REDの独立レビューがAPPROVEDになったら完了。
  - _Boundary: IntegrationTests_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.5, 3.1, 3.2, 3.3, 3.4, 3.5, 4.1, 4.2_
- [x] 1.2 for文をコンパイラ各段へ統合する
  - 明示的な統合タスクとしてFor AST、構文、型・scope、全visitor、名前収集、生成器を接続する。
  - 元Span、別body scope、保護loopを維持し、shadowが更新へ漏れないようにする。
  - 対象テストGREEN、Rust全件、fmt/clippy、ccccを確認し、独立レビューAPPROVEDで完了。
  - _Boundary: Parser, Semantic, EvaluationPlan, NameRegistry, CodeGenerator_
  - _Depends: 1.1_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, 2.4, 2.5, 3.1, 3.2, 3.3, 3.4, 3.5, 4.1, 4.2_

- [x] 2. 実行検証と仕様の同期
- [x] 2.1 生成Cを既存harnessで実行検証する
  - snapshot/E2Eへ初回false、順序trace・短絡、shadow・入れ子・配列struct・wrapping、衝突C名・評価storage、return更新停止、更新trapを追加する。
  - 16構成と標準14段を親1担当で実行し、完全log・終了コード・tested revision/hashを保存する。
  - 生成Cの全期待値が一致し独立レビューAPPROVEDで完了。
  - _Boundary: IntegrationValidation_
  - _Depends: 1.2_
  - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5, 3.1, 3.2, 3.3, 4.1, 4.2, 4.3_
- [x] 2.2 利用者仕様とfeature判定を同期する
  - LANGUAGE_SPEC/product/roadmapの現在地と実測件数を更新し、既存文書との差分を記録する。
  - 全18基準の証拠、承認待ち、既存PRの未merge状態を記録し、過去specの承認を変更しない。
  - kiro-validate-impl、kiro-verify-completionと独立レビューAPPROVEDで完了。
  - _Boundary: LanguageDocumentation, FeatureValidation_
  - _Depends: 2.1_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, 2.4, 2.5, 3.1, 3.2, 3.3, 3.4, 3.5, 4.1, 4.2, 4.3_

## Implementation Notes

- 基準HEADのRust全943件は新規targetで成功。既存targetのみの失敗は`research.md`参照。
