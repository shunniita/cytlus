#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
int32_t evaluate(int32_t);
int32_t tap(int32_t tag, int32_t value) { printf(" %d", (int)tag); return value; }
void note(int32_t tag) { printf(" %d", (int)tag); }
void cytlus_trap_handler(void) { exit(98); }
int main(void) {
    for (int32_t mode = 0; mode < 4; ++mode) {
        printf("%d:", (int)mode);
        int32_t value = evaluate(mode);
        printf(" => %d\n", (int)value);
    }
    return 0;
}
