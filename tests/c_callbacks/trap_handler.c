#include <stdio.h>
#include <stdlib.h>

void cytlus_trap_handler(void) {
    fputs("CYTLUS_TRAP_HANDLER\n", stdout);
    exit(42);
}
