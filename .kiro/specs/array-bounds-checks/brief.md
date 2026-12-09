# Brief: array-bounds-checks

## Problem

Cytlusで固定長配列を使う開発者は、範囲外の添字でprogramが黙って壊れないことを期待する。product steeringは「境界検査を既定で有効にする」を掲げ、tech steeringも配列の境界検査を既定とするが、現行の`cytlusc`は配列の添字を検査しない。`a[5]`（長さ3）や`a[-1]`のような定数の添字も診断せず、生成Cは`a.cytlus_items[5]`となってCの未定義動作になる。代入先の`a[i] = v`も同じである。

## Current State

開始点は`847f506`（PR #52の上）。添字の型はすべての整数型を受け付ける。`str`の添字（`string-literals`）は既に、実行時の範囲外を共通の停止の入口で止めている。整数定数式（整数リテラル、括弧、単項の`-`）から判定できる誤りは、`core-type-checking-and-inference`が診断する仕組みを持つ。評価順序は`expression-evaluation-order`が「左から各1回、場所→右辺→store」と定める。

## Desired Outcome

配列の添字が整数定数式で範囲外なら診断し、Cを出力しない。実行時に範囲外（負または長さ以上）になる添字は、読み出しでも書き込みでも、配列へ触れる前に共通の停止の入口で止める。hostedとfreestandingの両方で同じに止める。添字が整数定数式で範囲内なら検査を出さない（生成Cを変えない）。

## Approach

担当agentの仮案（各項目は利用者の正式承認を受けていない）:

- 範囲は`0 <= index < 長さ`。添字の型は従来どおり任意の整数型とし、比較は値で行う（符号と幅の違いで範囲を誤らない）。
- 停止は既存の停止の入口（hostedは`abort`、freestandingは`cytlus_trap_handler`）を使う。新しい停止の経路は作らない。
- 検査は評価順序の規則を変えない。配列の式と添字をそれぞれ1回評価し、検査はその後、要素へ触れる前に行う。代入では、場所（配列と添字）の評価と検査を右辺より先に行う。
- `str`の添字の既存の検査は変えない。
- release時に検査を外すprofileは作らない（roadmapの決定どおり、ビルドprofileと同時に扱う）。

## Scope

- In: 配列の読み出し・書き込み・入れ子（`a[i][j]`、`a[i].f`、`s.items[i]`）の添字の検査、整数定数式の範囲外の診断、hosted・freestanding、検証と文書。
- Out: sliceと可変長の配列、`str`の添字、release時の無効化、添字の型の制限の変更、範囲の静的な証明による検査の省略（整数定数式以外）。

## Constraints

2026-11-07、利用者の`/goal`による工程進行の委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮案。新crateは追加しない。添字が整数定数式で範囲内の入力の生成Cは変えない。正式承認・merge・releaseを代行しない。
