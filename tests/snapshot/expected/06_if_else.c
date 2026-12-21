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
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Function Prototypes
static i32 cytlus_abs(i32 x);
static i32 cytlus_entry_body(void);

static i32 cytlus_abs(i32 x) {
    i32 cytlus_temp0;

    if (x < 0) {
        return cytlus_temp0 = 0, cytlus_checked_sub_i32(cytlus_temp0, x);
    } else {
        return x;
    }
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp1;

    const i32 a = cytlus_abs(1);
    const i32 b = cytlus_abs((cytlus_temp1 = 0, cytlus_checked_sub_i32(cytlus_temp1, 1)));
    if (a == b) {
        return 1;
    } else {
        return 0;
    }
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
