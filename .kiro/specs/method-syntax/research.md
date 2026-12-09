# Research and Design Decisions: method-syntax

## Summary

`spec/method-syntax` の開始版 `e67b4f849d4aa6b2fad525025d009662e771d807` のソースを確認した。`kiro-spec-design` の既存機能拡張の調査と `writing` の文書記述規則を用いた。外部依存の追加はない。

## Research Log

- 構文と診断。`parse_expression_inner` は後置式の構築ごとに `check_const_height` を呼ぶ。`const_depth_error` はその時点の現在トークンを指す。`p.f(...)` の一体化ではフィールド名と閉じ `)` の両方で高さを検査する。通常式の `type_call` と定数式の `check_syntax` はともに `p.f` 全体を指すが、後者はcalleeのレシーバに降りない。
- 具体化。`src/semantic/generic_types/functions/worklist.rs:trait_call_dependency` は、明示した型引数のspanを `SourceTypeUses` で引く。メソッド構文にはそのspanがない。宣言時に選んだトレイトと型仮引数位置を渡せば、既存の実装表と再入検査を使える。
- 参照と順序。`EvaluationPlanner::values` は既存の呼び出しで停止し得るオペランドの一部を退避する。`validate_completeness_with` と `render_ordered_values` は式のspanから明示参照ノードを引く。暗黙参照を追加する際は、呼び出しのオペランドから参照事実とアドレス計画を引く。`propagation.rs:Planner::action` の添字分類もこの参照事実を使う。

## Design Decisions

- 暗黙参照は呼び出しの第0オペランドとして記録し、既存の引数検査、place、呼び出し辺を使う。再借用は `ReferenceParameterUse` が示す参照先に対する `Address` で表す。
- `pub fn` の署名は、型の `impl` に限ってルートでも公開性を検査する。`src/semantic.rs:resolve_globals` と `src/semantic/generic_types/globals.rs:check_globals` の既存のルート例外は、他の関数に維持する。
- 兄弟仕様の設計は互換検査に `tests/traits/compat.ps1` とRustテスト内の例を挙げる。現行の入口は `tests/traits/compat.py` で、使用する凍結一覧にRustテストのインライン例はない。本仕様は現行のPythonスクリプトと既存一覧を利用する。旧スクリプトが一覧から除いた `specialization` は、本仕様の検査一覧に残し、開始版と実装版それぞれの診断を照合する。[trait-boundsの設計](../trait-bounds/design.md)・[実装検証](../trait-bounds/validation.md)

## Risks & Mitigations

- 2.6の診断互換性は、通常の式と定数文脈で開始版とのバイト比較を行う。
- 無効な宣言、未具体化の本体、トレイトと型の関数が同名の具体化を検証して、誤ったフォールバックを検出する。
- 添字の境界検査で停止する時の副作用と、`defer` 実行時の評価結果を固定し、生成Cを実行して検証する。
