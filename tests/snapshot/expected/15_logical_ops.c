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

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;

    const i32 a = 1;
    const i32 b = 0;
    i32 total = 0;
    if (a == 1 && b == 0) {
        total = (cytlus_temp0 = total, cytlus_checked_add_i32(cytlus_temp0, 1));
    }
    if (a == 0 || b == 0) {
        total = (cytlus_temp1 = total, cytlus_checked_add_i32(cytlus_temp1, 2));
    }
    if (!(a == 0)) {
        total = (cytlus_temp2 = total, cytlus_checked_add_i32(cytlus_temp2, 4));
    }
    if (a == 1 || (a == 0 && b == 1)) {
        total = (cytlus_temp3 = total, cytlus_checked_add_i32(cytlus_temp3, 8));
    }
    if (a == 0 && b == 0) {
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
