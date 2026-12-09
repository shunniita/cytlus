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
static inline u64 cytlus_checked_div_u64(u64 lhs, u64 rhs) {
    if (rhs == 0) { cytlus_trap(); }
    return (u64)(lhs / rhs);
}

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    u64 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;
    u64 cytlus_temp5;
    i32 cytlus_temp6;

    const i32 hex_lower = 485;
    const i32 hex_upper = 485;
    const u64 maximum = UINT64_C(18446744073709551615);
    const u64 parenthesized = UINT64_C(18446744073709551615);
    const u64 half = 9223372036854775807;
    const u64 fifth = 3689348814741910323;
    i32 total = 0;
    if (hex_lower == 485 && hex_upper == 485) {
        total = (cytlus_temp0 = total, cytlus_checked_add_i32(cytlus_temp0, 1));
    }
    if (maximum == parenthesized) {
        total = (cytlus_temp1 = total, cytlus_checked_add_i32(cytlus_temp1, 2));
    }
    if ((cytlus_temp2 = maximum, cytlus_checked_div_u64(cytlus_temp2, 2)) == half) {
        total = (cytlus_temp3 = total, cytlus_checked_add_i32(cytlus_temp3, 4));
    }
    if (maximum > half) {
        total = (cytlus_temp4 = total, cytlus_checked_add_i32(cytlus_temp4, 8));
    }
    if ((cytlus_temp5 = parenthesized, cytlus_checked_div_u64(cytlus_temp5, 5)) == fifth) {
        total = (cytlus_temp6 = total, cytlus_checked_add_i32(cytlus_temp6, 16));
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
