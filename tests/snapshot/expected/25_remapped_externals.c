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
static inline i32 cytlus_checked_mul_i32(i32 lhs, i32 rhs) {
    if (lhs > 0) {
        if (rhs > 0) { if (lhs > INT32_MAX / rhs) { cytlus_trap(); } }
        else { if (rhs < INT32_MIN / lhs) { cytlus_trap(); } }
    } else {
        if (rhs > 0) { if (lhs < INT32_MIN / rhs) { cytlus_trap(); } }
        else { if (lhs != 0 && rhs < INT32_MAX / lhs) { cytlus_trap(); } }
    }
    return (i32)(lhs * rhs);
}
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Function Prototypes
static i32 cytlus_gets(i32 n);
static i32 cytlus_time(i32 n);
static i32 cytlus_remove(i32 n);
static i32 cytlus_size_t(i32 n);
static i32 cytlus_memalignment(i32 n);
static i32 shadowed(void);
static i32 cytlus_entry_body(void);

static i32 cytlus_gets(i32 n) {
    i32 cytlus_temp0;

    return cytlus_temp0 = n, cytlus_checked_mul_i32(cytlus_temp0, 2);
}

static i32 cytlus_time(i32 n) {
    i32 cytlus_temp1;

    return cytlus_temp1 = n, cytlus_checked_add_i32(cytlus_temp1, 3);
}

static i32 cytlus_remove(i32 n) {
    i32 cytlus_temp2;

    return cytlus_temp2 = n, cytlus_checked_sub_i32(cytlus_temp2, 1);
}

static i32 cytlus_size_t(i32 n) {
    i32 cytlus_temp3;

    return cytlus_temp3 = n, cytlus_checked_mul_i32(cytlus_temp3, n);
}

static i32 cytlus_memalignment(i32 n) {
    i32 cytlus_temp4;

    return cytlus_temp4 = n, cytlus_checked_add_i32(cytlus_temp4, 1);
}

static i32 shadowed(void) {
    i32 cytlus_temp5;

    const i32 gets = 4;
    const i32 time = 5;
    return cytlus_temp5 = gets, cytlus_checked_add_i32(cytlus_temp5, time);
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp6;
    i32 cytlus_temp7;
    i32 cytlus_temp8;
    i32 cytlus_temp9;
    i32 cytlus_temp10;

    return cytlus_temp6 = (cytlus_temp7 = (cytlus_temp8 = (cytlus_temp9 = (cytlus_temp10 = cytlus_gets(4), cytlus_checked_add_i32(cytlus_temp10, cytlus_time(5))), cytlus_checked_add_i32(cytlus_temp9, cytlus_remove(5))), cytlus_checked_add_i32(cytlus_temp8, cytlus_size_t(3))), cytlus_checked_add_i32(cytlus_temp7, cytlus_memalignment(6))), cytlus_checked_add_i32(cytlus_temp6, shadowed());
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
