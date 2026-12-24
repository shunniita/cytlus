#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int32_t handle(void);

void cytlus_trap_handler(void) { exit(99); }

int main(void) {
    for (int call = 0; call < 5; call++) {
        int32_t status = handle();
        if (status != EXPECTED) {
            fprintf(stderr, "call %d returned %d\n", call, (int)status);
            return 1;
        }
    }
    return 0;
}
