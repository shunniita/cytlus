#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int32_t values(void);
int32_t effects(void);
int32_t projections(void);
int32_t bound_values(void);
int32_t trap_signed(void);
int32_t trap_unsigned(void);
int32_t trap_equal(void);
int32_t trap_huge_constant(void);
int32_t trap_outer(void);
int32_t trap_argument(void);
int32_t trap_element_reference(void);
int32_t trap_projection(void);
int32_t trap_reference_huge(void);
int32_t trap_deferred(void);
int32_t trap_generic(void);
int32_t trap_forwarded(void);
int32_t trap_constant_nested(void);

int32_t event(int32_t n) {
    printf("O%d\n", (int)n);
    fflush(stdout);
    return n == 3 ? 0 : n;
}

static void on_abort(int signum) {
    (void)signum;
    puts("CYTLUS_ABORT");
    fflush(stdout);
    _Exit(43);
}

void cytlus_trap_handler(void) {
    puts("CYTLUS_TRAP");
    fflush(stdout);
    _Exit(42);
}

int main(int argc, char **argv) {
    #define CASE(name) { #name, name }
    const struct { const char *name; int32_t (*run)(void); } cases[] = {
        CASE(values), CASE(effects), CASE(projections), CASE(bound_values),
        CASE(trap_signed), CASE(trap_unsigned), CASE(trap_equal), CASE(trap_huge_constant),
        CASE(trap_outer), CASE(trap_argument), CASE(trap_element_reference), CASE(trap_projection),
        CASE(trap_reference_huge), CASE(trap_deferred), CASE(trap_generic), CASE(trap_forwarded),
        CASE(trap_constant_nested)
    };
    #undef CASE
    signal(SIGABRT, on_abort);
    if (argc != 2) return 2;
    for (size_t i = 0; i < sizeof(cases) / sizeof(cases[0]); ++i) {
        if (strcmp(argv[1], cases[i].name) == 0) {
            printf("RESULT %d\n", (int)cases[i].run());
            return 0;
        }
    }
    return 2;
}
