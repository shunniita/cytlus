#include <stdint.h>
#include <stdio.h>

/* 戻るhandlerは契約違反の利用者実装。生成Cが戻りを許さず停止し続けることを見る。 */
void record(int32_t v) {
    printf("%d\n", (int)v);
    fflush(stdout);
}

void cytlus_trap_handler(void) {
    printf("CYTLUS_TRAP_HANDLER\n");
    fflush(stdout);
}
