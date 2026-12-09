#include <errno.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

#ifdef ARITHMETIC_BOUNDS_HOSTED
#include <signal.h>

static void on_abort(int signum) {
    (void)signum;
    _Exit(43);
}
#endif

int32_t ab_run(int32_t mode);

static void trace(int mark) {
    fputc(mark, stdout);
    fflush(stdout);
}

void ab_begin(void) { trace('T'); }
void ab_end(void) { trace('E'); }
void ab_left(void) { trace('L'); }
void ab_right(void) { trace('R'); }
void ab_index(void) { trace('I'); }
void ab_negation(void) { trace('N'); }
void ab_cleanup_first(void) { trace('A'); }
void ab_cleanup_second(void) { trace('B'); }
void ab_deferred(void) { trace('D'); }

void ab_value(int32_t value) {
    printf("[%" PRId32 "]", value);
    fflush(stdout);
}

int main(int argc, char **argv) {
    if (argc != 2) {
        return 2;
    }
    char *end;
    errno = 0;
    long mode = strtol(argv[1], &end, 10);
    if (end == argv[1] || *end != '\0' || errno != 0 || mode < 0 || mode > INT32_MAX) {
        return 2;
    }
#ifdef ARITHMETIC_BOUNDS_HOSTED
    if (signal(SIGABRT, on_abort) == SIG_ERR) {
        return 3;
    }
#endif
    return ab_run((int32_t)mode);
}
