#include <stdint.h>
#include <stdio.h>
#include <string.h>

#ifdef BUILTIN_BOUNDS_HOSTED
#include <signal.h>
#include <stdlib.h>

static void on_abort(int signum) {
    (void)signum;
    _Exit(43);
}
#endif

int32_t bb_run_order(int32_t mode, int32_t index);

int32_t bb_trace_left(int32_t index) {
    fputc('L', stdout);
    fflush(stdout);
    return index;
}

void bb_trace_right(void) {
    fputc('R', stdout);
    fflush(stdout);
}

int main(int argc, char **argv) {
    if (argc != 3 || strlen(argv[1]) != 1 || strlen(argv[2]) != 1 ||
        argv[1][0] < '0' || argv[1][0] > '2' ||
        argv[2][0] < '0' || argv[2][0] > '9') {
        return 2;
    }
#ifdef BUILTIN_BOUNDS_HOSTED
    if (signal(SIGABRT, on_abort) == SIG_ERR) {
        return 3;
    }
#endif
    return bb_run_order(argv[1][0] - '0', argv[2][0] - '0');
}
