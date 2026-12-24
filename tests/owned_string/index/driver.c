#include <signal.h>
#include <stdint.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern int32_t run_case(int64_t mode);
#if CYTLUS_TEST_HOSTED
extern int32_t heap_case(void);
#endif
void note(int64_t value) { printf("%" PRId64 " ", value); fflush(stdout); }
void observe(const uint8_t *data, int64_t length) {
    note(data != NULL);
    note(length);
    for (int64_t i = 0; i < length; ++i) { note(data[i]); }
}
static void on_abort(int signum) {
    (void)signum; fputs("hosted-abort", stderr); fflush(stderr); _Exit(98);
}
void cytlus_trap_handler(void) { fputs("freestanding-handler", stderr); fflush(stderr); _Exit(99); }
int main(int argc, char **argv) {
    static const char *const cases[] = { "normal", "bounds", "empty", "clear", "negative", "unsigned-max", "signed-length", "unsigned-length", "bounds-before-later", "zero-capacity" };
    if (signal(SIGABRT, on_abort) == SIG_ERR) { return 91; }
    if (argc != 2) { return 92; }
    for (size_t i = 0; i < sizeof cases / sizeof *cases; ++i) {
        if (strcmp(argv[1], cases[i]) == 0) { return (int)run_case((int64_t)i); }
    }
#if CYTLUS_TEST_HOSTED
    if (strcmp(argv[1], "heap") == 0) { return (int)heap_case(); }
#endif
    return 95;
}
