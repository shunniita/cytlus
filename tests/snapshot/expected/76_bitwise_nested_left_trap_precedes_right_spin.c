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

// Arithmetic Helpers
static inline i32 cytlus_checked_shr_i32(i32 lhs, i32 rhs) {
    if (rhs < 0 || rhs >= 32) { cytlus_trap(); }
    if (lhs >= 0) { return (i32)(lhs >> rhs); }
    return (i32)(-(-(lhs + 1) >> rhs) - 1);
}

// Bitwise Helpers
static inline i32 cytlus_bitwise_and_i32(i32 cytlus_bitwise_value, i32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u32)INT32_MAX) { return (i32)cytlus_bitwise_bits; }
    return (i32)(cytlus_bitwise_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i32 cytlus_bitwise_or_i32(i32 cytlus_bitwise_value, i32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u32)INT32_MAX) { return (i32)cytlus_bitwise_bits; }
    return (i32)(cytlus_bitwise_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i32 cytlus_bitwise_xor_i32(i32 cytlus_bitwise_value, i32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u32)INT32_MAX) { return (i32)cytlus_bitwise_bits; }
    return (i32)(cytlus_bitwise_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}

// Function Prototypes
static i32 boom(void);
static i32 spin(void);
static i32 cytlus_entry_body(void);

static i32 boom(void) {
    i32 cytlus_temp0;

    const i32 value = 1;
    const i32 count = -1;
    return cytlus_temp0 = value, cytlus_checked_shr_i32(cytlus_temp0, count);
}

static i32 spin(void) {
    while (true) {
    }
    return 0;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;

    const i32 result = (cytlus_temp1 = (cytlus_temp2 = (cytlus_temp3 = boom(), cytlus_bitwise_and_i32(cytlus_temp3, spin())), cytlus_bitwise_or_i32(cytlus_temp2, spin())), cytlus_bitwise_xor_i32(cytlus_temp1, spin()));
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
