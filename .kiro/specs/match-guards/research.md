# match ガードの設計調査

調査対象は `spec/match-patterns` の `8de05047bf356c8db637646ec1d856abb51d86a5`。既存の Rust コンパイラへの拡張として、型付け・所有検査・標準C出力の接続点を確認した。グラフの世代は `2026-11-25T15:34:49Z`。主要パスが `metadata_changed` だったため、実ソースを読んで補った。

| 調査した実装 | 設計に反映する点 |
|---|---|
| `src/parser/tagged_unions.rs` の `parse_match_arms`、`src/parser/patterns.rs` の先読み | 既存のガード予約位置を使う。型引数のコンマを飛ばす先読みを維持する |
| `src/semantic/tagged_unions.rs` の `MatchTyping` と `src/semantic.rs` の文match | パターン束縛を登録したスコープで、ガードを本体より先に型付けする |
| `src/semantic/patterns/coverage.rs` の `CoverageChecker` | ガードの成否は網羅性の行列に入れない。パターン集合の空判定を所有検査でも再利用する |
| `src/semantic/moves/flow.rs` の `check_match_arms` と `src/semantic/references.rs` | 現在は各armを同じ状態から検査する。ガード付きでは、前に実行した処理の状態を、そのパターンに合う値の経路にだけ引き継ぐ |
| `src/semantic/evaluation.rs` の `plan_match` と `src/codegen/tagged_unions.rs` の式・文生成 | 既存の捕捉とC99の短絡評価を使い、ガードの前と本体の前の束縛代入を分ける |

## 比較した案

- 残りの全armへ単一の所有状態を渡す案では、`true` のガードで move した値を `false` の arm が使う有効な入力を拒否する。照合済みの値の範囲を状態に対応させる。
- Cの文に変換して一時結果に入れる方法は、呼び出し引数や短絡式の内部にも文の前置きを要する。既存の条件演算子、論理積、コンマ式の組み合わせで、式が現れる位置と評価順を維持できる。
- ガード専用のインタプリタやライブラリは不要。既存の式から評価計画を作り、既存の place の重なり判定を再利用する。

## C出力の追加レビュー

Gemini 4 Neon が要件とC出力・評価計画のソースを読み、既存のC99の分岐を再利用する案を支持した。パターン側とガード側の括弧、複数の無条件パターンでの対象の未使用、値式での置換情報の伝達、最後のarmの検証を設計に反映した。既存の走査からガードが漏れないことは、Unit式・`defer`、汎用関数、ネストする式と到達性のテストで確認する。
