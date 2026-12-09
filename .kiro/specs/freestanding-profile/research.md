# Research Log: freestanding-profile

## Findings

- 2026-11-05の実測: `tests/e2e/cases`の全120件の生成Cから`<stdio.h>`・`<stdlib.h>`を除き、停止の入口の本体を`for (;;) {}`へ置き換えると、`gcc -std=c99 -ffreestanding -fno-builtin -pedantic-errors -Werror=implicit-function-declaration -c`で全件成功した。生成Cのhosted依存は`abort`だけ。
- C規格: `<stdint.h>`・`<stdbool.h>`はC99 4p6、C11/C17 4p6、C23 4p7でfreestandingの必須header。`for (;;)`はC11 6.8.5p6・C23 6.8.5p4の終了の仮定の対象外。
- `creserved::RULES`はC規格由来の予約の正本で、Cytlusが定める名前は入れない前例がある（`semantic.rs::is_reserved_overflow_name`）。
- 設計レビュー中のprobe: MinGWのgcc/clang×c99/c23×O0/O2で、freestandingの生成CとhostedのC handlerのlink・実行が成功した。戻るhandlerではgcc -O2が`for(;;){}`で停止し続けた（clangの戻るhandlerは未確認）。
- 作業上の注意: Claude CodeのPowerShellツールのsandboxではgccが出力なしに失敗するため、gccを使うrunnerはBashから`pwsh`で起動する。

## Design Decisions

- handler名の予約は`RULES`ではなく`TRAP_HANDLER`定数と`is_remapped`の例外で表す。
- `CompileInput`へfieldを足さず、`compile_with_profile`を加える（55か所の構築を変えない）。
- 引数なしのCLIの文言は変えない。
