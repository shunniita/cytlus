# Brief: binding-mutability-and-assignment

## Problem

Cyanを書く開発者は、`let`で宣言した名前が不変かどうかを言語上判断できない。現在のコンパイラは再代入、field更新、配列要素更新を型だけで判定し、すべてのlocal bindingを変更可能なC変数として出力する。この挙動は「デフォルトで安全」という方針と一致しない。

## Current State

- lexerは`mut`を予約語として認識するが、parserとASTは`let mut`を受理・保持しない。
- semantic analysisはbindingの型と初期化状態を持つが、可変性を持たない。
- assignmentの型検査は左右の型一致を確認するが、代入先の形とroot bindingの可変性を確認しない。
- Codegenは`let`から常に非`const`のC宣言を生成する。

## Desired Outcome

`let`を不変、`let mut`を変更可能として扱う。`x`、`x.field`、`x[index]`の更新可否はroot binding `x`の可変性で決め、不正な更新は位置付き診断でC生成前に拒否する。生成CもCyanの可変性を読み取れる形にする。

## Approach

roadmapのroot-binding方式を採る。構文が可変性を保持し、semantic analysisが代入先のrootを解決して更新可否を決める。Codegenは検証済みの可変性だけを読み、C宣言に反映する。

## Scope

- **In**: `let mut`構文、ASTの可変性、bindingの可変性、代入可能な左辺、root binding検査、専用診断、Cの`const`出力、既存fixtureとexampleの移行
- **Out**: mutable parameterの実装、参照・alias越しの可変性、再宣言・shadowing規則、所有権、borrow、bounds check

## Boundary Candidates

- parserからASTへ可変性を渡す構文境界
- scopeとassignment typingがroot bindingの可変性を判定する意味境界
- 検証済みの可変性をC宣言へ写す生成境界

## Out of Boundary

- parameter位置の`mut`は実装せず、専用の未対応診断で拒否する。
- parameterや参照先のalias規則は定めない。
- `const`の具体的なC declarator配置はdesignで決める。

## Upstream / Downstream

- **Upstream**: `type-system-and-semantic-analysis`、`core-type-checking-and-inference`、`structured-error-reporting`
- **Downstream**: `array-parameter-semantics`、Phase 4の参照・所有権

## Existing Spec Touchpoints

- **Extends**: `core-type-checking-and-inference`が型だけを検査するassignment境界
- **Adjacent**: `type-system-and-semantic-analysis`のscope/name resolution、`c-target-fidelity`のC出力整形

## Constraints

- 外部crateを追加しない。
- `Diagnostic`、`Span`、表示形式を変更しない。
- Codegenは`ValidatedProgram`だけを受け取る。
- 生成Cは標準C99以降を対象とする。
- `const`導入とfixtureの`let mut`移行を同じ作業単位で完了させ、snapshot corpusを二度移行しない。
