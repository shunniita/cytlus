#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int32_t record_value(int32_t v);
int32_t for_step(int32_t v);
int32_t same_block(int32_t v);
int32_t branches(int32_t v);
int32_t nested_return(int32_t v);
int32_t while_each(int32_t v);
int32_t for_each(int32_t v);
int32_t return_value(int32_t v);
int32_t unreached(int32_t v);
int32_t late_value(int32_t v);
int32_t trap_after(int32_t v);
int32_t trap_deferred(int32_t v);
int32_t stop_after(int32_t v);
int32_t stop_deferred(int32_t v);
int32_t return_while(int32_t v);
int32_t return_for(int32_t v);
int32_t ordered_args(int32_t v);

/* C11 7.14.1.1p5 permits library calls in handlers invoked by abort. */
static void on_abort(int signum) {
    (void)signum;
    printf("CYTLUS_ABORT\n");
    fflush(stdout);
    _Exit(43);
}

void c_stop(void) {
    printf("C_STOP\n");
    fflush(stdout);
    exit(44);
}

int main(int argc, char **argv) {
    signal(SIGABRT, on_abort);
    const struct { const char *name; int32_t (*call)(int32_t); } functions[] = {
        { "record_value", record_value },
        { "for_step", for_step },
        { "same_block", same_block },
        { "branches", branches },
        { "nested_return", nested_return },
        { "while_each", while_each },
        { "for_each", for_each },
        { "return_value", return_value },
        { "unreached", unreached },
        { "late_value", late_value },
        { "trap_after", trap_after },
        { "trap_deferred", trap_deferred },
        { "stop_after", stop_after },
        { "stop_deferred", stop_deferred },
        { "return_while", return_while },
        { "return_for", return_for },
        { "ordered_args", ordered_args },
    };
    const size_t count = sizeof(functions) / sizeof(functions[0]);
    size_t selected;
    const char *digits;
    char *end;
    long long value;
    int32_t r;
    if (argc != 3) {
        fprintf(stderr, "usage: %s function decimal-value\n", argv[0]);
        return 2;
    }
    for (selected = 0; selected < count; selected++) {
        if (strcmp(argv[1], functions[selected].name) == 0) { break; }
    }
    if (selected == count) {
        fprintf(stderr, "unknown function: %s\n", argv[1]);
        return 2;
    }
    digits = argv[2];
    if (*digits == '-') { digits++; }
    if (*digits == '\0') {
        fprintf(stderr, "empty decimal value: %s\n", argv[2]);
        return 2;
    }
    for (; *digits != '\0'; digits++) {
        if (*digits < '0' || *digits > '9') {
            fprintf(stderr, "invalid decimal value: %s\n", argv[2]);
            return 2;
        }
    }
    errno = 0;
    value = strtoll(argv[2], &end, 10);
    if (errno != 0 || end == argv[2] || *end != '\0' || value < INT32_MIN || value > INT32_MAX) {
        fprintf(stderr, "signed value out of range: %s\n", argv[2]);
        return 2;
    }
    r = functions[selected].call((int32_t)value);
    printf("%d\n", (int)r);
    fflush(stdout);
    return 0;
}
