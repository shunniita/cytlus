#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int32_t slice_docs_main(void);

static void on_abort(int signum) {
    (void)signum;
    puts("CYTLUS_ABORT");
    fflush(stdout);
    _Exit(43);
}

void cytlus_trap_handler(void) {
    puts("CYTLUS_TRAP");
    fflush(stdout);
    _Exit(42);
}

int main(void) {
    signal(SIGABRT, on_abort);
    return (int)slice_docs_main();
}
