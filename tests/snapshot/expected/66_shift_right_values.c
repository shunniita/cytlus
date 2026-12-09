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
static inline u8 cytlus_checked_shr_u8(u8 lhs, u8 rhs) {
    if (rhs >= 8) { cytlus_trap(); }
    return (u8)(lhs >> rhs);
}
static inline i8 cytlus_checked_shr_i8(i8 lhs, i8 rhs) {
    if (rhs < 0 || rhs >= 8) { cytlus_trap(); }
    if (lhs >= 0) { return (i8)(lhs >> rhs); }
    return (i8)(-(-(lhs + 1) >> rhs) - 1);
}
static inline i64 cytlus_checked_shr_i64(i64 lhs, i64 rhs) {
    if (rhs < 0 || rhs >= 64) { cytlus_trap(); }
    if (lhs >= 0) { return (i64)(lhs >> rhs); }
    return (i64)(-(-(lhs + 1) >> rhs) - 1);
}
static inline i32 cytlus_checked_div_i32(i32 lhs, i32 rhs) {
    if (rhs == 0) { cytlus_trap(); }
    if (lhs == INT32_MIN && rhs == -1) { cytlus_trap(); }
    return (i32)(lhs / rhs);
}

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    u8 cytlus_temp3;
    i8 cytlus_temp4;
    i8 cytlus_temp5;
    i64 cytlus_temp6;
    i64 cytlus_temp7;
    i64 cytlus_temp8;
    i32 cytlus_temp9;
    i32 cytlus_temp10;

    if ((cytlus_temp0 = -1, cytlus_checked_shr_i32(cytlus_temp0, 1)) != -1) {
        return 1;
    }
    if ((cytlus_temp1 = -8, cytlus_checked_shr_i32(cytlus_temp1, 1)) != -4) {
        return 2;
    }
    if ((cytlus_temp2 = -7, cytlus_checked_shr_i32(cytlus_temp2, 1)) != -4) {
        return 3;
    }
    if ((cytlus_temp3 = 255, cytlus_checked_shr_u8(cytlus_temp3, 4)) != 15) {
        return 4;
    }
    if ((cytlus_temp4 = -128, cytlus_checked_shr_i8(cytlus_temp4, 7)) != -1) {
        return 5;
    }
    if ((cytlus_temp5 = 127, cytlus_checked_shr_i8(cytlus_temp5, 7)) != 0) {
        return 6;
    }
    if ((cytlus_temp6 = INT64_MIN, cytlus_checked_shr_i64(cytlus_temp6, 63)) != -1) {
        return 7;
    }
    if ((cytlus_temp7 = 9223372036854775807, cytlus_checked_shr_i64(cytlus_temp7, 63)) != 0) {
        return 8;
    }
    if ((cytlus_temp8 = -9, cytlus_checked_shr_i64(cytlus_temp8, 2)) != -3) {
        return 9;
    }
    if ((cytlus_temp9 = -1, cytlus_checked_div_i32(cytlus_temp9, 2)) != 0) {
        return 10;
    }
    if ((cytlus_temp10 = -1, cytlus_checked_shr_i32(cytlus_temp10, 1)) != -1) {
        return 11;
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
