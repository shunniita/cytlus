#include <stdint.h>
#include <stdbool.h>

static int32_t ticks;
static int32_t bodies;

bool c_touch(bool value) { ++ticks; return value; }
bool c_next(void) { return ++ticks <= 3; }
void c_body(void) { ++bodies; }
int32_t c_count(void) { return ticks; }
int32_t c_bodies(void) { return bodies; }
void c_reset(void) { ticks = 0; bodies = 0; }
