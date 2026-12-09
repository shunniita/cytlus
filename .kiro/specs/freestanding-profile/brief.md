# Brief: freestanding-profile

## Problem

組み込み向けのCプロジェクトの保守者は、OSや標準Cライブラリのない環境（freestanding実装）でCytlusの生成Cを使いたい。
現行の生成Cは常に`<stdio.h>`と`<stdlib.h>`をincludeし、停止の入口`cytlus_trap`が`abort()`を呼ぶ。
C99–C23のfreestanding実装はこの2つのheaderと`abort`を提供する義務を持たないため、そのままではbuildできない。

## Current State

開始点は`651af0fa9fa8c5a4fb4d620390e957a5331004ea`（PR #43・#44を含む`feat/repr-c-structs`）。
CLIは`cytlusc <source>`の1引数だけを受け取る。生成Cのheaderは`creserved::HEADERS`（stdint・stdio・stdbool・stdlib）が正本で、停止の入口は`creserved::RUNTIME_DEPENDENCIES`（`abort`）から組み立てる。
2026-11-05の実測では、`tests/e2e/cases`の全120ケースの生成Cから`<stdio.h>`・`<stdlib.h>`を除き、停止の入口の本体を無限loopに置き換えると、`gcc -std=c99 -ffreestanding -fno-builtin -pedantic-errors -Werror=implicit-function-declaration -c`で全件成功した。生成Cが依存するhosted機能は`abort`だけで、`<stdio.h>`はどの生成Cも使っていない。

## Desired Outcome

`cytlusc --freestanding <source>`で、freestanding実装だけで受理されるCを出力する。headerは`<stdint.h>`と`<stdbool.h>`だけにし、停止の入口は利用者が定義する固定名の関数`cytlus_trap_handler`を呼んだ後、戻らずに停止し続ける。従来の1引数の呼び出しの出力は変えない。

## Approach

担当agentの仮案:

- CLIに`--freestanding`を追加する。名前は実行環境を表し、debug/releaseのビルドprofileを選ぶ将来のflagとは別の軸にする。
- 停止の入口は1つのまま（`SHIFT-TRAP-SHARING`等の共有停止入口を保つ）、freestandingでは本体だけを「`cytlus_trap_handler()`を呼び、`for (;;) {}`で戻らない」に変える。利用者のhandlerが戻っても、検査に失敗した演算の後続は実行されない。
- handler名は固定の外部名とし、利用者の宣言と衝突しないよう既存の名前安全化（ファイルスコープでの改名）に加える。予約名の集合はprofileで変えない。
- headerの集合は`creserved`の正本にprofileの次元として持たせ、別の一覧を作らない。

## Scope

- In: CLIのflag、freestandingの出力（header・handlerの宣言・停止の入口）、handler名の名前安全化、全E2E入力のfreestanding出力の構文検査、handlerの呼び出しと非復帰の実行検証、利用手順。
- Out: debug/releaseのビルドprofile、恒常的なC99検証lane、module/import・到達可能性、hosted出力からの未使用`<stdio.h>`の削除、handlerのheader生成、freestanding用の標準library。

## Boundary Candidates

- CLIとcompile APIのprofile指定。
- 生成Cのprelude（header・handler宣言）と停止の入口。
- handler名の名前安全化。
- freestanding出力の構文検査と実行検証の入口。

## Out of Boundary

handlerを定義し、適切に停止させる（reset・無限loop・debugger停止等）ことは利用者の責任。freestanding環境のstartup・linker script・`main`の扱いは利用者のtoolchainに従う。

## Upstream / Downstream

- Upstream: c-target-name-safety、checked-integer-arithmetic、integer-shift-semantics、c-target-fidelity、c-export-functions、repr-c-structs。
- Downstream: ビルドprofile、module/reachability、freestanding向けlibrary tier。

## Constraints

2026-11-05、利用者の`/goal`による工程進行の委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮案。新crateは追加しない。正式承認・merge・releaseを代行しない。
