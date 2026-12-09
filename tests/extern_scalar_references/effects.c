#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <signal.h>

int32_t run_case(int32_t mode);

void record(int32_t n) {
    printf("%d ", (int)n);
    fflush(stdout);
}

bool same_place(const int32_t *a, const int32_t *b) {
    record(80);
    return a == b;
}

void adjust(int32_t first, int32_t *n, int32_t last) {
    record(40);
    *n += first + last;
}

void cytlus_trap_handler(void) { _Exit(42); }

static void on_abort(int sig) {
    (void)sig;
    _Exit(43);
}

int main(int argc, char **argv) {
    if (argc != 2) { return 98; }
    signal(SIGABRT, on_abort);
    int32_t result = run_case((int32_t)atoi(argv[1]));
    printf("=> %d\n", (int)result);
    return 0;
}
