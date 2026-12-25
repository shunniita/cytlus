#include <stdint.h>
#include <inttypes.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern int32_t run_case(int64_t index);

void note(int64_t value) {
    printf("%" PRId64 " ", value);
    fflush(stdout);
}

/* abort invokes this synchronously; C99 7.14.1.1 permits these library calls. */
static void on_abort(int signum) {
    (void)signum;
    fputs("hosted-abort", stderr);
    fflush(stderr);
    _Exit(98);
}

void cytlus_trap_handler(void) {
    fputs("freestanding-handler", stderr);
    fflush(stderr);
    _Exit(99);
}

int main(int argc, char **argv) {
    if (signal(SIGABRT, on_abort) == SIG_ERR) { return 91; }
    if (argc != 2) { return 92; }
    if (strcmp(argv[1], "normal") == 0) {
        if (run_case(2) != 7) { return 93; }
        /* Reuse the fixed region in this process after free and finish. */
        return (int)run_case(0);
    }
    if (strcmp(argv[1], "bounds") == 0) {
        (void)run_case(4);
        return 94;
    }
    return 95;
}
