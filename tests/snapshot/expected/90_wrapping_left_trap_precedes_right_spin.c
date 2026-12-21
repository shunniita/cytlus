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
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Wrapping Helpers
static inline i32 cytlus_wrapping_add_i32(i32 cytlus_wrapping_value, i32 cytlus_wrapping_rhs) {
    u32 cytlus_wrapping_bits = (u32)(0u + (u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);
    if (cytlus_wrapping_bits <= (u32)INT32_MAX) { return (i32)cytlus_wrapping_bits; }
    return (i32)(cytlus_wrapping_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i32 cytlus_wrapping_div_i32(i32 cytlus_wrapping_value, i32 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT32_MIN && cytlus_wrapping_rhs == -1) { return cytlus_wrapping_value; }
    return (i32)(cytlus_wrapping_value / cytlus_wrapping_rhs);
}

// Function Prototypes
static i32 boom(void);
static i32 spin(void);
static i32 cytlus_entry_body(void);

static i32 boom(void) {
    i32 cytlus_temp0;

    const i32 maximum = 2147483647;
    return cytlus_temp0 = maximum, cytlus_checked_add_i32(cytlus_temp0, 1);
}

static i32 spin(void) {
    while (true) {
    }
    return 0;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;

    return cytlus_temp1 = (cytlus_temp2 = boom(), cytlus_wrapping_add_i32(cytlus_temp2, spin())), cytlus_wrapping_div_i32(cytlus_temp1, spin());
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
