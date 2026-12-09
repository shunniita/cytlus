# Brief: defer-statements

## Problem

Cytlusで外部Cの資源（file descriptor、lock、確保した領域のhandleなど）を扱う開発者は、関数の途中の`return`を含むすべての経路で後始末を書く必要がある。後始末を経路ごとに複製すると、経路を足したときに書き忘れる。`tech.md`はGCなしの手動管理の後始末を`defer`で書く方針を持つが、現行の`cytlusc`に`defer`はない。

## Current State

開始点は`b2a2c2e`（`feat/array-bounds-checks`の上）。関数の中の制御の脱出は、blockの終わり、`return`、検査の失敗による停止、外部Cの関数から戻らないこと、の4つで、`break`・`continue`はない。`defer`は予約語ではなく、識別子として使える（既存のtest・fixtureに使用例はない）。`.kiro/steering/ownership-review.md`が`OWN-DEFER`（仮決定、利用者は未承認）としてdeferの規則を定めている。move型と参照はまだない。

## Desired Outcome

`defer`に続く文またはblockを、そのdeferを書いたblockを抜けるときに実行する。同じblockの複数のdeferは逆順に実行する。blockの終わりと`return`の両方で実行し、`return`では戻り値を先に評価する。検査の失敗による停止や外部Cの非復帰では実行しない。deferを使わない入力の受理・診断・生成Cは変えない。

## Approach

担当agentの仮案（`OWN-DEFER`に従う。各項目は利用者の正式承認を受けていない）:

- 実行に到達したdeferだけを実行する。deferした文の式は実行の時点で評価する。
- deferの中に`return`と`defer`は書けない。
- 標準Cでは、deferした文を各脱出点（blockの終わり、各`return`）へ複製する。`return`では戻り値を一時領域に置いてから、内側のblockから順にdeferを実行する。
- `defer`を予約語にする。`defer`という名前の宣言は新たに誤りになる（意図した受理の変更）。

## Scope

- In: `defer`文の構文・意味解析・生成C（hosted・freestanding）、関数本体・if・while・forの本体を含む全てのblock、検証と文書。
- Out: `errdefer`、`break`・`continue`、move型と`OWN-DEFER-MOVE`、参照、deferを関数単位で溜める形（Go方式）。

## Constraints

2026-11-09、利用者の`/goal`による工程進行の委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮案。新crateは追加しない。deferを含まない入力の生成Cは変えない。評価順序（`expression-evaluation-order`）と停止の規則（`checked-integer-arithmetic`、`freestanding-profile`）を変えない。正式承認・merge・releaseを代行しない。
