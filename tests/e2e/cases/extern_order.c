#include <stdint.h>
#include <stdbool.h>

static int32_t ticks;

int32_t c_step(int32_t expected) {
    ++ticks;
    return ticks == expected ? ticks : -100;
}

int32_t c_pack(int32_t a, int32_t b, int32_t c) {
    if (a != ticks - 2 || b != ticks - 1 || c != ticks) { return -100; }
    return ++ticks;
}

int32_t c_count(void) { return ticks; }
