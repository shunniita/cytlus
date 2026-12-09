# Brief: codegen-modularization

## Problem

`src/codegen.rs`には、生成処理とそのunit testが同居している。現在は全2425行のうち1654行が
testであり、本体771行にはC宣言子、cast helper、checked arithmetic helper、hosted環境の
停止入口、struct・関数・文・式の生成が並ぶ。今後の`c-target-fidelity`と整数shiftが同じ
ファイルを変更すると、レビュー範囲と回帰時の原因特定が広がる。

## Current State

- `CodeGenerator::new(&ValidatedProgram).generate()`がC生成の入口である。
- 意味解析は`ArithmeticPlan`や`CastPlan`を`ValidatedProgram`へ渡し、Codegenは型を再推論しない。
- `range_checks`、`cast_helper`、`checked_helper`、`trap_entry`は状態を持たず、入力から
  C文字列を作る。整数型の名前・幅・符号を得る親moduleの補助関数には依存する。
- `CodeGenerator`本体とunit testが同じ`src/codegen.rs`にあり、production codeだけを
  読み通しにくい。

## Desired Outcome

既存の生成C、診断、名前割当、評価順序、公開入口を変えずに、cast、checked arithmetic、
hosted runtime、unit testの変更をそれぞれ狭いファイルでレビューできる状態にする。

## Approach

一度に完成形へ移さず、挙動を固定したまま段階的に切り出す。最初に`src/codegen.rs`から
`#[cfg(test)] mod tests;`としてunit testを`src/codegen/tests.rs`へ移す。次にcast helperを
`casts.rs`、checked arithmetic helperを`arithmetic.rs`、`abort()`を呼ぶhosted停止入口を
`runtime.rs`へ移す。子moduleはprivateのままにし、親から呼ぶ関数だけを`pub(super)`にする。
`src/codegen.rs`は生成順序、整数型の共通補助関数、`CodeGenerator`を所有し続ける。
declarator・式・文は、最初の分割後に結合度と変更理由を再確認し、追加分割が必要な場合だけ
後続scopeにする。

## Scope

- **In**: unit testの子module化、cast helper、checked arithmetic helper、hosted trap entryの
  子module化、既存private関数をtest harnessから利用する経路、module間の可視性の最小化
- **Out**: 生成Cの変更、言語意味論の変更、release profile、freestanding handler、shift演算、
  `c-target-fidelity`の機能、semantic moduleの分割、外部crateの追加

## Boundary Candidates

- `CodeGenerator`が所有する生成順序と出力buffer
- `casts`が所有する整数castのrange checkとhelper本文
- `arithmetic`が所有する検査付き整数演算helper本文
- `runtime`が所有する現行hosted backendの停止入口
- `tests`が所有するunit testと算術harness生成

## Out of Boundary

- `ArithmeticPlan`と`CastPlan`の決定はsemantic側に残し、Codegenへ型判断を移さない。
- 生成識別子は`CNames`から受け取り、各子moduleで命名規則を作らない。
- `runtime`に将来用traitやhandler選択を先回りして追加しない。freestanding仕様が承認された
  時点で、実在する2つ目の実装として設計する。
- `expr.rs`、`stmt.rs`、`declarator.rs`の形を先に固定しない。

## Upstream / Downstream

- **Upstream**: `c-target-name-safety`、`checked-integer-arithmetic`、`core-type-checking-and-inference`
- **Downstream**: `c-target-fidelity`、`integer-shift-semantics`、Phase 3のhosted/freestanding profile

## Existing Spec Touchpoints

- **Extends**: なし。承認済みspecの意味と受入条件を変えない構造変更として扱う。
- **Adjacent**: `checked-integer-arithmetic`のhelper・trap・算術harness、
  `core-type-checking-and-inference`のcast helper、`c-target-name-safety`の`CNames`、
  `c-target-fidelity`が追加する生成処理

## Constraints

- 既存snapshotを文字単位で維持し、gcc/clangの`-O0`・`-O2` E2E結果を変えない。
- `CodeGenerator::new(&ValidatedProgram).generate()`を維持する。
- `codegen::tests::emit_arith_harness`のtest pathを維持し、`tests/arith/run_arith.ps1`からの
  名前指定実行を壊さない。
- semanticから`ValidatedProgram`を通ってCodegenへ流れる依存方向を維持する。
- production codeの移動とtest移動を小さい単位に分け、各段階で標準検証を通す。
- Cargoとsnapshot、gcc、clangの検証はbuild lockを避けるため逐次実行する。
- 本briefは方針案であり、requirements・design・tasksの承認前に実装を始めない。
