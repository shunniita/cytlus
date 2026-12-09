#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef TU_NAME
#define TU_NAME "tu_run"
#endif
#ifndef TU_CASE_COUNT
#define TU_CASE_COUNT 44
#endif

int32_t tu_run(int32_t code);

/* The enum is entirely in generated C; this driver uses only the scalar ABI. */
void tu_stop(void) {
    puts("C_STOP");
    fflush(stdout);
    exit(44);
}

/* abort raises SIGABRT synchronously; distinguish it from arbitrary crashes. */
static void on_abort(int signal_number) {
    (void)signal_number;
    puts("CYTLUS_ABORT");
    fflush(stdout);
    _Exit(43);
}

int main(int argc, char **argv) {
    char *end;
    long long code;
    if (argc != 3 || strcmp(argv[1], TU_NAME) != 0) { return 2; }
    errno = 0;
    code = strtoll(argv[2], &end, 10);
    if (errno || end == argv[2] || *end || code < 0 || code >= TU_CASE_COUNT) { return 2; }
    if (signal(SIGABRT, on_abort) == SIG_ERR) { return 3; }
    printf("%d\n", (int)tu_run((int32_t)code));
    fflush(stdout);
    return 0;
}
