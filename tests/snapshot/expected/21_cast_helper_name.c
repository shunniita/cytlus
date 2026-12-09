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
static inline u8 cytlus_cast_i32_to_u8_0(i32 cytlus_value) {
    if (cytlus_value < (i32)0) { cytlus_trap(); }
    if (cytlus_value > (i32)255) { cytlus_trap(); }
    return (u8)cytlus_value;
}
static inline i32 cytlus_cast_u8_to_i32(u8 cytlus_value) {
    return (i32)cytlus_value;
}

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Function Prototypes
i32 cytlus_cast_i32_to_u8(i32 v);
static i32 cytlus_entry_body(void);

i32 cytlus_cast_i32_to_u8(i32 v) {
    return v;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;

    const i32 cytlus_cast_i32_to_u8_ = 0;
    const i32 n = (cytlus_temp0 = 7, cytlus_checked_add_i32(cytlus_temp0, cytlus_cast_i32_to_u8_));
    const u8 small = cytlus_cast_i32_to_u8_0(n);
    return cytlus_cast_u8_to_i32(small);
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
