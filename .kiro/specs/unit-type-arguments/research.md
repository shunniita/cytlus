# Unit 型引数と値の調査記録

## 概要

公開版 `9ca568d` と[要件書](requirements.md)を基準に、既存機能の拡張として `kiro-spec-design` の軽量調査を行った。新しいライブラリは使わない。調査の中心は型の解決、推論、評価順、Cへの受け渡しである。以下はソースと既存試験の確認結果で、新しいプログラムの実行結果ではない。

## 調査記録

### 式の入り口と非値

- `src/parser.rs` の反復解析は1745行付近でグループを開き、2041行付近の括弧解析も内部の式を要求する。後者だけ直すと空の括弧が前者で消費される。`src/ast.rs` の `Expression` に両括弧を保持する葉を追加する。
- `src/semantic/typing.rs` の2978行付近は型だけで値を拒否する。同じファイルの代入と複合代入も `Unit` を返す。`src/semantic/typing/call_inference.rs` の298、332、477行付近に推論独自の拒否がある。型判定を単純に削除すると代入まで候補になる。
- `src/semantic.rs` の4687、5060行付近は返却の検査が分かれている。`src/semantic/tagged_unions.rs` の699行付近は候補から `Unit` を外す。通常経路だけ変更しても具体化と分岐に旧制限が残る。

### 型位置と組み込み境界

- `src/semantic.rs` の `TypePosition` と `src/semantic/generic_types.rs` の記号型解決に同じ許可規則が必要である。記号型は既に `Unit` を表現できる。`src/semantic/typing.rs` の `BuiltinBound::accepts_concrete` はコピー可否にmove判定、等値比較に `BinaryKind::Equality` を使う。新しい比較トレイトは不要である。
- `src/semantic.rs` の1695行付近はオブジェクトの `Unit` を到達不能とし、`src/semantic/generic_types/functions/sizes.rs` の106行付近はサイズ未確定とする。`src/cnames.rs` の1710行付近も配列の最内要素に `Unit` が来ないと仮定している。直接指定と置換後を同じ試験で比較する。

### 評価計画と生成C

- `src/types.rs` の `EvaluationPlan` の説明と `src/semantic/evaluation.rs` の `assert_value_type` は `Unit` を格納から除外する。`src/semantic/evaluation/propagation.rs` の124、126行付近でも分岐結果を除外する。`src/codegen/tagged_unions.rs` の334行付近で腕の出力が結果型に依存する。値を要求する経路を一緒に変更する。
- `src/codegen.rs` の343行付近は `Unit` を `void` に変換する。関数ポインター、ABI宣言、`generate_return` でも出力位置の区別が必要である。`src/codegen/export_header.rs` の既存試験は明示・省略どちらも `void` で固定している。
- `tests/postfix_propagation.rs` には `unit()?` の拒否例がある。成功側の型が `Unit` の場合と、伝播元自体が `Unit` の場合を分けて維持する。

## 方式の比較

| 候補 | 利点 | 採否 |
|---|---|---|
| 全ての `Unit` を消去 | 格納を省ける | 配列の要素、引数個数、入れ子の副作用に専用処理が必要になるため見送る |
| 内部関数も値を返す | 一部の呼び出しが直接値になる | 暗黙の末尾到達、関数ポインター、外部境界の変換箇所が増えるため見送る |
| 格納は1 Cバイト、返却は `void` | 現在の戻り規約と通常の格納処理を再利用できる | 採用する。呼び出しから値への変換を生成器に集約する |

## 設計判断

共通化するのは型位置の許可、代入の識別、Cの戻り宣言である。型推論の別実装、`Unit` 専用の所有権規則、標準列挙型の特別なレイアウトは増やさない。`unsigned char` は既存の標準C出力だけで使え、追加ヘッダーも不要である。Cの格納型が同じでも言語上の `u8` と型同一性を共有しない。

## リスクと対策

- 副作用のある式が消える危険には、順序の記録、失敗時の打ち切り、最適化別の実行結果で対処する。
- 配列では要素数に応じた容量が必要になる。従来のサイズ上限とオーバーフロー検査を適用し、ゼロサイズを仮定しない。
- 古い拒否試験のうち参照や関数型などの範囲外の制限は残す。拒否理由を確認して移行し、まとめて削除しない。

## 参照と調査範囲

[ロードマップ](../../steering/roadmap.md)、[構成と責務](../../steering/structure.md)、[言語仕様](../../../docs/LANGUAGE_SPEC.md)、[前の推論要件](../generic-type-argument-inference/requirements.md)を参照した。公開版のコード索引（2026-12-12T17:37:42Z）で `infer_call` の定義と呼び出し関係を調べた。対象に更新情報の差があったため、判断にはチェックアウトの該当ソースを直接使用した。
