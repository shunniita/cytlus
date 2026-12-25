#include <signal.h>
#include <stdint.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
extern int32_t run_case(int64_t op);
extern int32_t run_poison(int64_t kind);
extern int stopped_unchanged(void);
#if CYTLUS_TEST_HOSTED
extern int32_t run_heap(int64_t direction, int64_t op);
#endif
void note(int64_t v) { printf("%" PRId64 " ", v); fflush(stdout); }
static void on_abort(int sig) {
    (void)sig; if (!stopped_unchanged()) { _Exit(97); }
    fputs("hosted-abort", stderr); fflush(stderr); _Exit(98);
}
void cytlus_trap_handler(void) {
    if (!stopped_unchanged()) { _Exit(97); }
    fputs("freestanding-handler", stderr); fflush(stderr); _Exit(99);
}
int main(int argc, char **argv) {
    static const char *const ops[] = { "growth", "spare", "empty", "zero", "negative", "overflow", "free", "free-zero", "char-growth", "char-spare" };
    static const char *const poison[] = { "valid-tail", "invalid-lead", "lone-continuation", "bad-continuation", "cut-two", "cut-three", "cut-four", "overlong-two", "overlong-three", "overlong-four", "surrogate", "out-of-range", "lead-above-range", "bad-third", "bad-fourth" };
    if (signal(SIGABRT, on_abort) == SIG_ERR) { return 91; }
    if (argc != 2) { return 92; }
    if (strcmp(argv[1], "normal") == 0) { return (int)run_case(-1); }
    if (strcmp(argv[1], "bounds") == 0) { return (int)run_poison(1); }
    for (size_t i = 0; i < sizeof poison / sizeof *poison; ++i) {
        if (strcmp(argv[1], poison[i]) == 0) { return (int)run_poison((int64_t)i); }
    }
    for (size_t i = 0; i < sizeof ops / sizeof *ops; ++i) {
        char name[80]; snprintf(name, sizeof name, "fixed-%s", ops[i]);
        if (strcmp(argv[1], name) == 0) { return (int)run_case((int64_t)i); }
#if CYTLUS_TEST_HOSTED
        snprintf(name, sizeof name, "fixed-heap-%s", ops[i]);
        if (strcmp(argv[1], name) == 0) { return (int)run_heap(0, (int64_t)i); }
        snprintf(name, sizeof name, "heap-fixed-%s", ops[i]);
        if (strcmp(argv[1], name) == 0) { return (int)run_heap(1, (int64_t)i); }
#endif
    }
#if CYTLUS_TEST_HOSTED
    if (strcmp(argv[1], "heap-same-value") == 0) { return (int)run_heap(2, 0); }
#endif
    return 95;
}
