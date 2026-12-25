#include <stdint.h>
#include <inttypes.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern int32_t run_case(int64_t index);
#if CYTLUS_TEST_HOSTED
extern int32_t run_heap(int64_t index);
#endif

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
    static const char *const fixed[] = { "normal", "chars", "fallback", "reserved", "growth-text", "growth-char", "empty", "bounds", "wrong-empty", "wrong-char", "wrong-growth", "rewrap" };
    if (signal(SIGABRT, on_abort) == SIG_ERR) { return 91; }
    if (argc != 2) { return 92; }
    for (size_t i = 0; i < sizeof fixed / sizeof *fixed; i++) {
        if (strcmp(argv[1], fixed[i]) == 0) { return (int)run_case((int64_t)i); }
    }
#if CYTLUS_TEST_HOSTED
    {
        static const char *const heap[] = { "heap-text", "heap-chars", "heap-same-value", "fixed-heap-spare", "fixed-heap-empty", "fixed-heap-char", "fixed-heap-growth", "heap-fixed-spare", "heap-fixed-empty", "heap-fixed-char", "heap-fixed-growth" };
        for (size_t i = 0; i < sizeof heap / sizeof *heap; i++) {
            if (strcmp(argv[1], heap[i]) == 0) { return (int)run_heap((int64_t)i); }
        }
    }
#endif
    return 95;
}
