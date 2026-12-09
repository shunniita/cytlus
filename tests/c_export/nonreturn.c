#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>

void export_nonreturn(void);
void c_nonreturn(void) {
    puts("ENTRY");
    fflush(stdout);
#ifndef CYTLUS_FINITE_CONTROL
    volatile unsigned counter = 0;
    for (;;) { ++counter; }
#endif
}
int main(void) {
    puts("BEFORE");
    fflush(stdout);
    export_nonreturn();
    puts("AFTER");
    return 0;
}
