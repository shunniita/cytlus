#include <stdio.h>
#include <stdlib.h>

void cytlus_trap_handler(void) {
    puts("CYTLUS_TRAP_HANDLER");
    fflush(stdout);
    exit(42);
}
