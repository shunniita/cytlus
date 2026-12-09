#include <stdint.h>
#include <stdio.h>

int cytlus_observed_startup(void);
#if SCENARIO <= 2
void call_entry(void);
#else
int32_t call_entry(void);
#endif

static int32_t trace[32];
static int used;
static int calls;
static int phase_calls;
static int32_t state;

static const int32_t unit_fall[] = {1, 3, 6, 9, 4, 1, 3, 6, 9, 5};
static const int32_t unit_branch[] = {1, 2, 6, 9, 4, 1, 2, 6, 9, 5};
static const int32_t integer_early[] = {1, 2, 9, 4, 1, 2, 9, 5};
static const int32_t integer_tail[] = {1, 3, 9, 4, 1, 3, 9, 5};
static const int32_t recursive_trace[] = {1, 3, 2, 1, 3, 2};
static const int32_t closure_wide_trace[] = {1, 2, 3, 1, 2, 4};
static const struct {
    int32_t initial;
    int32_t result;
    int calls;
    int state_delta;
    int count;
    const int32_t *trace;
} oracles[] = {
    {0, 0, 2, 0, 10, unit_fall},
    {1, 0, 2, 0, 10, unit_branch},
    {7, 7, 4, 100, 8, integer_early},
    {65536, 65536, 4, 100, 8, integer_tail},
    {7, 65536, 4, 0, 6, recursive_trace},
    {0, 65536, 0, 0, 6, closure_wide_trace}
};

void mark(int32_t value) { if (used < 32) { trace[used] = value; } ++used; }
void bump(void) { mark(9); state += 100; }
int32_t next_value(void) {
    ++calls;
    if (SCENARIO == 5) { return phase_calls++; }
    return state;
}

int main(void) {
    const int index = SCENARIO - 1;
    state = oracles[index].initial;
    const int startup = cytlus_observed_startup();
    const int32_t after_startup = state;
    state = oracles[index].initial;
    phase_calls = 0;
#if SCENARIO <= 2
    call_entry();
    const int32_t direct = 0;
#else
    const int32_t direct = call_entry();
#endif
    printf("startup=%ld direct=%ld calls=%d state=%ld trace=", (long)startup, (long)direct, calls, (long)state);
    for (int i = 0; i < used && i < 32; ++i) { printf("%s%ld", i ? "," : "", (long)trace[i]); }
    puts("");
    if (startup != oracles[index].result || direct != oracles[index].result || used != oracles[index].count) { return 1; }
    if (calls != oracles[index].calls) { return 2; }
    if (after_startup != oracles[index].initial + oracles[index].state_delta || state != after_startup) { return 3; }
    for (int i = 0; i < oracles[index].count; ++i) {
        int32_t expected = oracles[index].trace[i];
#ifdef NEGATIVE_CONTROL
        if (i == 0) { expected = 99; }
#endif
        if (trace[i] != expected) { return 5; }
    }
    return 0;
}
