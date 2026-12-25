#include <signal.h>
#include <stdint.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern int32_t run_case(int64_t mode);
void note(int64_t value) { printf("%" PRId64 " ", value); fflush(stdout); }
static void on_abort(int signum) {
    (void)signum; fputs("hosted-abort", stderr); fflush(stderr); _Exit(98);
}
void cytlus_trap_handler(void) { fputs("freestanding-handler", stderr); fflush(stderr); _Exit(99); }
int main(int argc, char **argv) {
    static const char *const cases[] = { "move-return", "errdefer-failure", "defer-success", "defer-propagation", "bounds", "normal" };
    if (signal(SIGABRT, on_abort) == SIG_ERR) { return 91; }
    if (argc != 2) { return 92; }
    for (size_t i = 0; i < sizeof cases / sizeof *cases; ++i) {
        if (strcmp(argv[1], cases[i]) == 0) { return (int)run_case((int64_t)i); }
    }
    return 95;
}
