#include <stdint.h>
#include <stdbool.h>

int32_t export_calls(void);
int32_t export_factorial(int32_t n);
bool export_even(int32_t n);
bool export_odd(int32_t n);
int32_t export_capture(int32_t n);

static int32_t ticks, conditions, bodies, fors, nexts, sum;
static int32_t unwind = 4;
static bool failed;
int32_t c_step(int32_t expected) {
    ++ticks;
    if (ticks != expected) failed = true;
    return ticks;
}
int32_t c_pack(int32_t a, int32_t b, int32_t c) {
    if (a != 1 || b != 2 || c != 3 || ticks != 3) failed = true;
    return ++ticks;
}
bool c_bool(int32_t expected, bool value) { c_step(expected); return value; }
bool c_loop_condition(void) { return ++conditions <= 3; }
void c_loop_body(void) {
    ++bodies;
    if (conditions != bodies) failed = true;
}
void c_for(int32_t value) { if (value != fors++) failed = true; }
int32_t c_next(void) { return ++nexts; }
int32_t c_sum(int32_t a, int32_t b) {
    if (nexts != 4 || a != unwind || b != sum) failed = true;
    --unwind;
    sum += a;
    return sum;
}
int main(void) {
    if (export_calls() != 10) return 1;
    if (failed || ticks != 8 || conditions != 4 || bodies != 3 || fors != 3) return 2;
    if (nexts != 4 || sum != 10 || unwind != 0) return 3;
    if (export_factorial(6) != 720 || export_even(3) || !export_odd(3)) return 4;
    return 0;
}
