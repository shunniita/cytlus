#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

/* 出力のたびに fflush する: 終了コード42のexitやtimeoutでのkillでも行が残るため。 */
void record(int32_t v) {
    printf("%d\n", (int)v);
    fflush(stdout);
}

void cytlus_trap_handler(void) {
    printf("CYTLUS_TRAP_HANDLER\n");
    fflush(stdout);
    exit(42);
}
