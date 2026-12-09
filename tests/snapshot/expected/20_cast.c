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

// Runtime
static void cytlus_trap(void) { abort(); }

// Conversion Helpers
static inline i32 cytlus_cast_i8_to_i32(i8 cytlus_value) {
    return (i32)cytlus_value;
}
static inline i8 cytlus_cast_i32_to_i8(i32 cytlus_value) {
    if (cytlus_value < (i32)(-127 - 1)) { cytlus_trap(); }
    if (cytlus_value > (i32)127) { cytlus_trap(); }
    return (i8)cytlus_value;
}
static inline u8 cytlus_cast_i32_to_u8(i32 cytlus_value) {
    if (cytlus_value < (i32)0) { cytlus_trap(); }
    if (cytlus_value > (i32)255) { cytlus_trap(); }
    return (u8)cytlus_value;
}
static inline i32 cytlus_cast_u8_to_i32(u8 cytlus_value) {
    return (i32)cytlus_value;
}
static inline u32 cytlus_cast_u8_to_u32(u8 cytlus_value) {
    return (u32)cytlus_value;
}
static inline u8 cytlus_cast_u32_to_u8(u32 cytlus_value) {
    if (cytlus_value > (u32)255) { cytlus_trap(); }
    return (u8)cytlus_value;
}
static inline i64 cytlus_cast_u64_to_i64(u64 cytlus_value) {
    if (cytlus_value > (u64)9223372036854775807) { cytlus_trap(); }
    return (i64)cytlus_value;
}

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;

    i32 total = 0;
    const i32 s_min = -128;
    const i32 s_max = 127;
    if (cytlus_cast_i8_to_i32(cytlus_cast_i32_to_i8(s_min)) == -128 && cytlus_cast_i8_to_i32(cytlus_cast_i32_to_i8(s_max)) == 127) {
        total = (cytlus_temp0 = total, cytlus_checked_add_i32(cytlus_temp0, 1));
    }
    const u32 u_max = 255;
    if (cytlus_cast_u8_to_u32(cytlus_cast_u32_to_u8(u_max)) == 255) {
        total = (cytlus_temp1 = total, cytlus_checked_add_i32(cytlus_temp1, 2));
    }
    const i32 zero = 0;
    if (cytlus_cast_u8_to_i32(cytlus_cast_i32_to_u8(zero)) == 0) {
        total = (cytlus_temp2 = total, cytlus_checked_add_i32(cytlus_temp2, 4));
    }
    const u64 small = 5;
    if (cytlus_cast_u64_to_i64(small) == 5) {
        total = (cytlus_temp3 = total, cytlus_checked_add_i32(cytlus_temp3, 8));
    }
    const u64 boundary = 9223372036854775807;
    const i64 converted = cytlus_cast_u64_to_i64(boundary);
    if (converted == 9223372036854775807) {
        total = (cytlus_temp4 = total, cytlus_checked_add_i32(cytlus_temp4, 16));
    }
    return total;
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
