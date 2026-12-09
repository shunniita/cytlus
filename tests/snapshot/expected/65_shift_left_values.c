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
static inline u8 cytlus_checked_shl_u8(u8 lhs, u8 rhs) {
    if (rhs >= 8) { cytlus_trap(); }
    return (u8)((u64)lhs << rhs);
}
static inline i8 cytlus_checked_shl_i8(i8 lhs, i8 rhs) {
    if (rhs < 0 || rhs >= 8) { cytlus_trap(); }
    u8 bits = (u8)((u64)lhs << rhs);
    if (bits <= (u8)INT8_MAX) { return (i8)bits; }
    return (i8)(bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline i32 cytlus_checked_shl_i32(i32 lhs, i32 rhs) {
    if (rhs < 0 || rhs >= 32) { cytlus_trap(); }
    u32 bits = (u32)((u64)lhs << rhs);
    if (bits <= (u32)INT32_MAX) { return (i32)bits; }
    return (i32)(bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i64 cytlus_checked_shl_i64(i64 lhs, i64 rhs) {
    if (rhs < 0 || rhs >= 64) { cytlus_trap(); }
    u64 bits = (u64)((u64)lhs << rhs);
    if (bits <= (u64)INT64_MAX) { return (i64)bits; }
    return (i64)(bits - (u64)INT64_MAX - 1) + INT64_MIN;
}
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    u8 cytlus_temp0;
    i8 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i8 cytlus_temp4;
    i8 cytlus_temp5;
    i8 cytlus_temp6;
    i64 cytlus_temp7;
    i64 cytlus_temp8;
    i32 cytlus_temp9;
    i32 cytlus_temp10;
    i32 cytlus_temp11;
    i32 cytlus_temp12;

    if ((cytlus_temp0 = 3, cytlus_checked_shl_u8(cytlus_temp0, 7)) != 128) {
        return 1;
    }
    if ((cytlus_temp1 = 1, cytlus_checked_shl_i8(cytlus_temp1, 7)) != -128) {
        return 2;
    }
    if ((cytlus_temp2 = 1, cytlus_checked_shl_i32(cytlus_temp2, 31)) != (INT32_MIN)) {
        return 3;
    }
    if ((cytlus_temp3 = -3, cytlus_checked_shl_i32(cytlus_temp3, 30)) != 1073741824) {
        return 4;
    }
    if ((cytlus_temp4 = -7, cytlus_checked_shl_i8(cytlus_temp4, 7)) != -128) {
        return 5;
    }
    if ((cytlus_temp5 = -1, cytlus_checked_shl_i8(cytlus_temp5, 2)) != -4) {
        return 6;
    }
    if ((cytlus_temp6 = -128, cytlus_checked_shl_i8(cytlus_temp6, 0)) != -128) {
        return 7;
    }
    if ((cytlus_temp7 = 1, cytlus_checked_shl_i64(cytlus_temp7, 63)) != INT64_MIN) {
        return 8;
    }
    if ((cytlus_temp8 = -3, cytlus_checked_shl_i64(cytlus_temp8, 62)) != 4611686018427387904) {
        return 9;
    }
    if ((cytlus_temp9 = (cytlus_temp10 = 1, cytlus_checked_add_i32(cytlus_temp10, 2)), cytlus_checked_shl_i32(cytlus_temp9, 3)) != 24) {
        return 10;
    }
    if ((cytlus_temp11 = 1, cytlus_checked_shl_i32(cytlus_temp11, (cytlus_temp12 = 2, cytlus_checked_add_i32(cytlus_temp12, 3)))) != 32) {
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
