# Implementation Plan

工程進行は`workflow-delegation.md`に基づく仮許可。人間レビューは保留。
全タスクは順次実行する。詳細なファイル所有と契約は`design.md`を参照。

- [x] 1. 文字列型のコンパイラ統合
- [x] 1.1 受理・拒否・元ソース位置の統合テストを準備する
  - 6種のエスケープと復号値、空・値0・多byte文字、未知エスケープと未閉鎖（改行・EOF）の位置・件数・後続回復を固定する。
  - 4注釈位置と配列要素、推論、4宣言位置の予約とfield名`str`の受理、型不一致・`as`・順序比較・算術の拒否、`len`以外のmember、非整数添字、byteと長さへの代入拒否を固定する。
  - 文字列を使わないプログラムにsupport sectionが出ないこと、使用時のhelperの有無、衝突するユーザー名の改名、`get()[k()]`・`make().name[k()]`・`get().len`・`f() == g()`のbackingとcaptureを生成Cで検証する。
  - 現実装で文字列未対応のREDを完全ログへ保存し、仕様に沿うテストと実測REDの独立レビューがAPPROVEDになったら完了。
  - _Boundary: IntegrationTests_
  - _Requirements: 1.1, 1.3, 1.4, 1.5, 1.6, 2.1, 2.2, 2.5, 2.6, 3.4, 3.5, 4.3, 5.2, 5.3_
- [x] 1.2 文字列型をコンパイラ各段へ統合する
  - 字句・AST・構文、`str`型と予約、型規則と文字列表、評価計画の`str`添字と感受性、全visitor、名前確保、support sectionと描画を接続する。
  - 文字列を使わない入力の名前割当てと出力を変えない。tracked `.cyan`全件を変更前後の`cyanc`で走査し、差分が`str`を使う入力に限られることを記録する。
  - 対象テストGREEN、Rust全件、fmt/clippy、ccccを確認し、独立レビューAPPROVEDで完了。
  - _Boundary: Lexer, Parser, Semantic, EvaluationPlan, NameRegistry, CodeGenerator_
  - _Depends: 1.1_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3, 4.4, 5.1, 5.2, 5.3_

- [x] 2. 実行検証と仕様の同期
- [x] 2.1 生成Cを既存harnessで実行検証する
  - snapshot/E2Eへ、エスケープ・値0・多byte文字の長さとbyte、受け渡しのコピー、比較、符号付き・符号なし添字、範囲外停止、`?`を含むリテラルを追加する。
  - 評価順序harnessへ、比較の左右、関数結果と構造体fieldを起点とする添字のroot→添字、`len`、範囲外停止とrootの非終了の順序ケースを追加する。
  - 16構成と標準14段を親1担当で実行し、完全log・終了コード・tested revision/hashを保存する。
  - 生成Cの全期待値が一致し独立レビューAPPROVEDで完了。
  - _Boundary: IntegrationValidation_
  - _Depends: 1.2_
  - _Requirements: 1.2, 1.3, 1.6, 2.3, 2.4, 3.1, 3.2, 3.3, 3.6, 4.1, 4.2, 4.4, 5.1, 5.2, 5.4_
- [x] 2.2 利用者仕様とfeature判定を同期する
  - LANGUAGE_SPEC/product/roadmap/techの現在地と実測件数を更新し、既存文書との差分を記録する。
  - 全26基準の証拠、承認待ち、PR #39の未merge状態を記録し、過去specの承認を変更しない。
  - kiro-validate-impl、kiro-verify-completionと独立レビューAPPROVEDで完了。
  - _Boundary: LanguageDocumentation, FeatureValidation_
  - _Depends: 2.1_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3, 4.4, 5.1, 5.2, 5.3, 5.4_

## Implementation Notes

- 開始HEAD `f7477cb`のRust全953件は成功（`target/str-work/baseline-rust.log`）。
- 計画審査の指摘により、fieldの名前は`Unit`と同じく予約しない。
- `str`添字の停止は評価計画の`access`の戻り値にだけ含める。分岐を外すと`a_string_index_can_stop_so_it_is_evaluated_before_a_later_operand`が失敗する。
