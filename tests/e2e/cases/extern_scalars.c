#include <stdint.h>
#include <stdbool.h>

static int32_t ticks;

int8_t c_i8(int8_t value) { return value; }
int16_t c_i16(int16_t value) { return value; }
int32_t c_i32(int32_t value) { return value; }
int64_t c_i64(int64_t value) { return value; }
uint8_t c_u8(uint8_t value) { return value; }
uint16_t c_u16(uint16_t value) { return value; }
uint32_t c_u32(uint32_t value) { return value; }
uint64_t c_u64(uint64_t value) { return value; }
bool c_flip(bool value) { return !value; }
void c_ping(void) { ++ticks; }
void c_pong(void) { ++ticks; }
int32_t c_ticks(void) { return ticks; }
