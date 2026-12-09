#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <limits.h>

// Basic Type Definitions
typedef int8_t i8;
typedef int16_t i16;
typedef int32_t i32;
typedef int64_t i64;
typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef uint64_t u64;
typedef float f32;
typedef double f64;

// Function Prototypes
static i32 cytlus_entry_body(void);
extern i8 c_i8(i8 value);
extern i16 c_i16(i16 value);
extern i32 c_i32(i32 value);
extern i64 c_i64(i64 value);
extern u8 c_u8(u8 value);
extern u16 c_u16(u16 value);
extern u32 c_u32(u32 value);
extern u64 c_u64(u64 value);
extern bool c_flip(bool value);
extern void c_ping(void);
extern void c_pong(void);
extern i32 c_ticks(void);

static i32 cytlus_entry_body(void) {
    if (c_i8(-128) != -128 || c_i8(127) != 127) {
        return 1;
    }
    if (c_i16(-32768) != -32768 || c_i16(32767) != 32767) {
        return 2;
    }
    if (c_i32((INT32_MIN)) != (INT32_MIN) || c_i32(2147483647) != 2147483647) {
        return 3;
    }
    if (c_i64(INT64_MIN) != INT64_MIN || c_i64(9223372036854775807) != 9223372036854775807) {
        return 4;
    }
    if (c_u8(0) != 0 || c_u8(255) != 255) {
        return 5;
    }
    if (c_u16(0) != 0 || c_u16(65535) != 65535) {
        return 6;
    }
    if (c_u32(0) != 0 || c_u32(4294967295) != 4294967295) {
        return 7;
    }
    if (c_u64(0) != 0 || c_u64(UINT64_C(18446744073709551615)) != UINT64_C(18446744073709551615)) {
        return 8;
    }
    if (c_flip(true) || !c_flip(false)) {
        return 9;
    }
    c_ping();
    c_pong();
    if (c_ticks() != 2) {
        return 10;
    }
    return 0;
}

int main(void) {
    i32 cytlus_entry_result = cytlus_entry_body();
#if INT_MIN > INT32_MIN
    if (cytlus_entry_result < INT_MIN) { return EXIT_FAILURE; }
#endif
#if INT_MAX < INT32_MAX
    if (cytlus_entry_result > INT_MAX) { return EXIT_FAILURE; }
#endif
    return (int)cytlus_entry_result;
}
