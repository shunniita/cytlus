#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int32_t scalar_update(int32_t v);
int32_t pair_replace(int32_t v);
int32_t field_update(int32_t v);
int32_t array_replace(int32_t v);
int32_t element_update(int32_t v);
int32_t read_current(int32_t v);
int32_t scalar_copies(int32_t v);
int32_t pair_copies(int32_t v);
int32_t array_copies(int32_t v);
int32_t ordered_mut(int32_t v);
int32_t ordered_read(int32_t v);
int32_t nested_outer(int32_t v);
int32_t nested_inner(int32_t v);
int32_t referent_read(int32_t v);
int32_t referent_write(int32_t v);
int32_t reborrow(int32_t v);
int32_t recursive_places(int32_t v);
int32_t defer_call(int32_t v);
int32_t defer_assign(int32_t v);
int32_t defer_index(int32_t v);
int32_t module_call(int32_t v);
int32_t unsigned_place(int32_t v);
int32_t unsigned_referent(int32_t v);
int32_t wide_referent(int32_t v);
int32_t short_and(int32_t v);
int32_t short_or(int32_t v);
int32_t text_replace(int32_t v);

int32_t value_parameter_read(int32_t v);

int32_t distinct_field_call(int32_t v);

int32_t shared_overlap(int32_t v);

int32_t module_order(int32_t v);

/* C11 7.14.1.1p5 permits library calls in handlers invoked by abort. */
static void on_abort(int signum) {
    (void)signum;
    printf("CYTLUS_ABORT\n");
    fflush(stdout);
    _Exit(43);
}

int main(int argc, char **argv) {
    signal(SIGABRT, on_abort);
    const struct { const char *name; int32_t (*call)(int32_t); } functions[] = {
        { "value_parameter_read", value_parameter_read },
        { "distinct_field_call", distinct_field_call },
        { "shared_overlap", shared_overlap },
        { "module_order", module_order },
        { "scalar_update", scalar_update },
        { "pair_replace", pair_replace },
        { "field_update", field_update },
        { "array_replace", array_replace },
        { "element_update", element_update },
        { "read_current", read_current },
        { "scalar_copies", scalar_copies },
        { "pair_copies", pair_copies },
        { "array_copies", array_copies },
        { "ordered_mut", ordered_mut },
        { "ordered_read", ordered_read },
        { "nested_outer", nested_outer },
        { "nested_inner", nested_inner },
        { "referent_read", referent_read },
        { "referent_write", referent_write },
        { "reborrow", reborrow },
        { "recursive_places", recursive_places },
        { "defer_call", defer_call },
        { "defer_assign", defer_assign },
        { "defer_index", defer_index },
        { "module_call", module_call },
        { "unsigned_place", unsigned_place },
        { "unsigned_referent", unsigned_referent },
        { "wide_referent", wide_referent },
        { "short_and", short_and },
        { "short_or", short_or },
        { "text_replace", text_replace },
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
