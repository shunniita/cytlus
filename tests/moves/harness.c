#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int32_t transfer_chain(int32_t v);
int32_t construction_order(int32_t v);
int32_t ordered_arguments(int32_t v);
int32_t borrow_fields(int32_t v);
int32_t recursive_move(int32_t v);
int32_t module_move(int32_t v);
int32_t branch_reinitialize(int32_t v);
int32_t branch_return(int32_t v);
int32_t short_and(int32_t v);
int32_t short_or(int32_t v);
int32_t while_reinitialize(int32_t v);
int32_t for_defer_discard(int32_t v);
int32_t defer_return(int32_t v);
int32_t defer_reassign(int32_t v);
int32_t defer_reinitialize(int32_t v);
int32_t defer_shadow(int32_t v);
int32_t discard_values(int32_t v);
int32_t empty_move(int32_t v);
int32_t copy_control(int32_t v);
int32_t trap_skips_defer(int32_t v);
int32_t stop_skips_defer(int32_t v);

/* C11 7.14.1.1p5 permits library calls in handlers invoked by abort. */
static void on_abort(int signum) {
    (void)signum;
    printf("CYTLUS_ABORT\n");
    fflush(stdout);
    _Exit(43);
}

void c_stop(void) { printf("C_STOP\n"); fflush(stdout); exit(44); }

int main(int argc, char **argv) {
    signal(SIGABRT, on_abort);
    const struct { const char *name; int32_t (*call)(int32_t); } functions[] = {
        { "transfer_chain", transfer_chain },
        { "construction_order", construction_order },
        { "ordered_arguments", ordered_arguments },
        { "borrow_fields", borrow_fields },
        { "recursive_move", recursive_move },
        { "module_move", module_move },
        { "branch_reinitialize", branch_reinitialize },
        { "branch_return", branch_return },
        { "short_and", short_and },
        { "short_or", short_or },
        { "while_reinitialize", while_reinitialize },
        { "for_defer_discard", for_defer_discard },
        { "defer_return", defer_return },
        { "defer_reassign", defer_reassign },
        { "defer_reinitialize", defer_reinitialize },
        { "defer_shadow", defer_shadow },
        { "discard_values", discard_values },
        { "empty_move", empty_move },
        { "copy_control", copy_control },
        { "trap_skips_defer", trap_skips_defer },
        { "stop_skips_defer", stop_skips_defer },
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
