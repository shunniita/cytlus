#include <inttypes.h>
#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int64_t test_allocations, test_releases, test_attempts;
uint64_t test_fail_mask;

void *test_malloc(size_t size) {
    int fail = test_attempts < 64 && (test_fail_mask >> test_attempts & 1u);
    test_attempts++;
    void *pointer = fail ? NULL : malloc(size);
    test_allocations += pointer != NULL;
    return pointer;
}

void test_free(void *pointer) {
    test_releases++;
    free(pointer);
}

void note(int64_t value) {
    printf("%" PRId64 " ", value);
    fflush(stdout);
}

/* 評価された順を記録し、値をそのまま返す。 */
int64_t mark(int64_t value) {
    note(value);
    return value;
}

/* abort から同期して呼ばれる。C99 7.14.1.1 はこの呼び出しを許す。 */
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

int run_case(const char *name);

int main(int argc, char **argv) {
    if (signal(SIGABRT, on_abort) == SIG_ERR) { return 91; }
    if (argc != 2) { return 92; }
    return run_case(argv[1]);
}
