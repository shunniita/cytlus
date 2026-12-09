# Brief: second-class-references

## Problem

Cytlusで関数に呼び出し元の値を更新させたい開発者は、いまは値を返して代入し直すしかない。仮引数は不変のコピーで（roadmapのMutability Policy）、structや固定長配列も値でコピーして渡す（`array-parameter-semantics`）。大きな配列を読むだけの関数でもコピーが起き、外部Cの`T*`を受け取る関数（出力用の仮引数）も呼べない。`array-parameter-semantics`は参照渡しを「将来の参照specで明示構文として導入する」とし、`tech.md`は参照を読み取り専用と可変の2種とする方針を持つ。

## Current State

開始点は`4934276`（`feat/defer-statements`の上）。pointer・参照・heapはない。`&`は二項のbit積（`TokenType::BitAnd`）で、前置の`&`はない。`.kiro/steering/ownership-review.md`が`OWN-REF`（仮決定、利用者は未承認）として参照の規則を定めている: 参照は仮引数の型にだけ書け、変数・field・要素・戻り値にできない。呼び出しの実引数の排他性を静的に検査する。

## Desired Outcome

関数の仮引数に`&T`（読み取り専用）と`&mut T`（可変）を書け、呼び出しでは場所への`&x`・`&mut x`（`x.f`・`x[i]`を含む）を渡せる。可変参照を通した更新は呼び出し元の場所に反映される。参照は呼び出しの外へ出ないので、danglingは起きない。1つの呼び出しの中で、可変参照が指す場所と、同じ呼び出しのほかの参照の実引数の場所が重なる呼び出しは誤りになる（値の実引数は呼び出しの前にコピーを終えるので対象外）。参照を使わない入力の受理・診断・生成Cは変えない。

## Approach

担当agentの仮案（`OWN-REF`に従う。各項目は利用者の正式承認を受けていない）:

- 参照は通常の関数（Cytlus同士の呼び出し）の仮引数だけに書ける。変数・field・配列の要素・戻り値・`let`の型注釈には書けない。
- 場所を`&mut`で渡せるのは、rootの束縛が`let mut`か、rootが`&mut T`の仮引数のとき。`&T`の仮引数から`&mut`は作れない。
- 参照の仮引数の束縛は不変で、別の場所を指し直せない。`&mut T`の仮引数は参照先とそのfield・要素を更新でき、同じかより弱い権限で別の呼び出しへ渡せる。
- 排他性は、同じ呼び出しの参照の実引数どうしについて、rootの束縛とfield・添字の経路で静的に判定する。異なるfieldか値の異なる定数の添字の段があれば重ならず、実行時に決まる添字はどの添字とも同じでありうるとみなす。
- 標準Cでは`const T*`と`T*`の仮引数、実引数は`&場所`になる。参照の仮引数の読み書きは`(*p)`を通す。

## 利用者の判断を待つ点（仮決定にしない）

- `extern "C"`関数と`#[export]`関数の仮引数に参照を許すか。許す場合、Cから`NULL`が渡されたときの扱い（未定義とするか、検査して停止するか）と、C側のprototypeの書き方。本specの初版では、どちらにも参照を許さない（Cytlus同士の呼び出しだけ）案を仮に置き、上の扱いを決めるまで広げない。
- 参照越しのmove型の移動と置き換え（`OWN-REF`の初版の禁止）は、move型が無いので本specでは扱わない。

## Scope

- In: `&T`・`&mut T`の仮引数、`&x`・`&mut x`の実引数、参照越しの読み書き、権限と排他性の診断、生成C（hosted・freestanding）、検証と文書。
- Out: 参照の変数・field・戻り値（第一級参照）、pointer・unsafe、`extern "C"`・`#[export]`の参照（利用者の判断待ち）、move型、lifetime。

## Constraints

2026-11-09、利用者の`/goal`による工程進行の委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮案。新crateは追加しない。参照を使わない入力の生成Cは変えない。評価順序（`expression-evaluation-order`）、可変性（`binding-mutability-and-assignment`）、配列の値の表現（`array-value-semantics`）、境界検査（`array-bounds-checks`）を変えない。正式承認・merge・releaseを代行しない。
