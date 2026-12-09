# Brief: generic-named-types

型引数を持つstructとenumを先に実用化し、型ごとに同じ容器や成功・失敗の定義を複製せずに済むようにする。汎用関数と標準Option/Resultは、この機能に続く別の単位とする。

## Problem

Cytlusで値の有無や成功・失敗を扱う利用者は、現在は`MaybeI32`や`MaybeBool`のような具体型を個別に定義する必要がある。enum/matchの実装は技術的GOへ達したが、payloadの型だけを変えて同じ宣言を使う手段がない。

## Current State

開始版は`4b3695a`。具体型のstruct・enum、module、参照引数、move分類、defer、評価計画、標準C出力は実装済み。型構文に型引数はなく、下流は具体的なStructId/EnumIdを使う。既存の単相化方針は`.kiro/steering/tech.md`とroadmapの承認記録にある。

## Desired Outcome

`enum Maybe<T> { None, Some(T) }`や`struct Pair<A, B> { first: A, second: B }`を宣言し、`Maybe<i32>`と`Maybe<bool>`を別の型として構築・受渡し・matchできる。move型を型引数へ渡した場合も、具体化したfield/payloadに既存の所有権規則を適用する。

## Approach

| 候補 | 得られるもの | 負担と選定理由 |
|---|---|---|
| 汎用関数を先に導入 | identityなどの共通処理 | 関数本体の位置をkeyにした検証情報を具体化別へ分ける必要があり、Option/Resultの定義は別に残る |
| 名前付き型を先に導入 | 利用者定義の容器・Maybe/Outcome | 具体型schemaを使う既存の構築・match・C出力へ接続できる。今回の仮選定 |
| 型と汎用関数を一括導入 | 型と操作の共通化 | 型置換に本体検査・推論・再帰の組合せが加わり、一つの検証単位が広くなる |

初版はstructとenum双方の明示的な型引数を扱う。型の位置には`Pair<i32, bool>`、式の構築には`Pair::<i32, bool> { first: 1, second: true }`、`Maybe::<i32>::Some(1)`と書く。式の`::<...>`で比較演算との区別を付ける。matchのvariant名は既存の`Maybe::Some(value)`の形を保ち、対象の具体型からpayload型を決める。これらは独立レビュー前のagentの提案で、利用者承認済みの構文ではない。

## Scope

- In: struct/enumの型仮引数、明示的な複数型引数、入れ子、module修飾、具体化ごとの型同一性・copy/move分類、既存の構築・match・参照・defer・到達可能性・C名との統合、診断と回帰検証。
- Out: 汎用関数、型引数推論、trait/bounds、const generics、既定型引数、特殊化、型alias、組込Option/Result、`?`、generic型のC ABI公開、参照の保存、heapと自動解放。

## Boundary Candidates

- GenericTypeSyntax: 宣言・型使用・構築で明示的な型引数を読む。
- TypeInstantiation: 宣言と型引数に対応する具体型、module解決、診断と包含関係を決める。
- ConcreteTypeIntegration: 具体型の構築・match・所有・参照・defer・C名・到達可能性を既存の契約へ接続する。
- Validation: 実生成C、受理/拒否、非generic互換性と利用例を検証する。

## Out of Boundary

既存のC ABIや所有権を拡張する仕様ではない。型引数を経由しても、参照保存・Unitのfield/payload・move配列・enumのC ABI公開などの禁止は維持する。

## Upstream / Downstream

- Upstream: core-type-checking-and-inference、module-imports、module-reachability、array-value-semantics、second-class-references、move-types、defer-statements、tagged-unions。
- Downstream: 標準Option/Result、汎用関数、checked演算、最小ライブラリ。これらの実装完了を今回の完了とはしない。

## Existing Spec Touchpoints

- Extends: 新しいgeneric宣言の契約は本specに置き、既存の承認済み仕様本文は変更しない。
- Adjacent: 型引数を持たないprogramの構文・型・診断・生成Cを維持する。`>>`のshiftと型引数の閉じを区別する。

## Constraints

外部crateを追加しない。単相化で標準C99以降へ変換する。型仮引数が残る型を検証済み境界へ渡さない。すべての工程は版とhashを固定して独立レビューし、正式human承認・merge・releaseは保留する。調査根拠と未決定点は[discovery.md](discovery.md)に記録する。
