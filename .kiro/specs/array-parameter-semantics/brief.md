# Brief: array-parameter-semantics

## Problem

Cyanの固定長配列型をCのparameter宣言へそのまま出すと、Cでは配列parameterがpointerへ調整され、型に含まれる長さが失われる。現在は誤った意味で通さないため、semantic analysisが配列parameterと配列returnを一律に拒否している。

## Current State

- parser、`TypeSyntax`、`ResolvedType`は入れ子を含む固定長配列型を表現できる。
- 関数呼び出しの型検査は要素型と長さを含む完全一致を判定できる。
- `collect_params`に`array parameter is unsupported`という期限付きguardがある。
- C declaratorはparameter位置でも`T values[N]`を生成するため、guardを外すだけではCyanの型を保存できない。

## Desired Outcome

固定長配列parameterの要素型と全次元長を呼び出し側で検査し、生成CでもCyanで選んだparameterの意味を一貫して保存する。対応していない形はC生成へ流さず、明示的な診断で拒否する。

## Approach

既存の配列型と呼び出し型検査を再利用する。C loweringを決めるまでは期限付きguardを維持し、pointer decayへ黙って意味を落とさない。lowering後もCodegenは`ValidatedProgram`から確定済みの情報だけを読む。

## Scope

- **In**: 固定長・入れ子配列parameter、実引数の要素型と長さの検査、C宣言・呼び出し・callee側accessの一貫したlowering、parameter用guardの撤去、配列returnとそのguardの撤去
- **Out**: slice、dynamic array、bounds check、mutable parameter、一般参照、C ABI公開

## Boundary Candidates

- 配列型を保つfunction signatureとcall検査
- parameter declarator、call site、callee accessを結ぶC lowering
- 期限付きguardの撤去と診断順の維持

## Out of Boundary

- mutabilityとaliasの一般規則はこのspecで定めない。
- 新しい識別子を生成する方式を選んだ場合、名前安全性は`c-target-name-safety`で再検証する。

## Upstream / Downstream

- **Upstream**: `type-system-and-semantic-analysis`、`core-type-checking-and-inference`
- **Downstream**: bounds checking、slice、所有権・alias、C ABI

## Existing Spec Touchpoints

- **Extends**: `type-system-and-semantic-analysis` Requirement 5.1の期限付き拒否、`core-type-checking-and-inference`のcall typing
- **Adjacent**: `binding-mutability-and-assignment`、`c-target-name-safety`、将来のC interoperability

## Constraints

- 外部crateを追加しない。
- C99以降で配列長を黙って失わない。
- 既存の配列型比較を別実装として複製しない。
- 決定済み（2026-09-29）: parameterは値コピーとする。参照渡しは将来の参照specで明示構文として導入する。
- 決定済み（2026-09-29）: `array return`はこのspecに含める。
- parameter要素の更新は、既存のparameter不変規則が拒否する。
