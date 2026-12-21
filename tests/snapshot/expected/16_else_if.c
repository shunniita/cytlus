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
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}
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

// Function Prototypes
static i32 grade(i32 n);
static i32 sign(i32 n);
static i32 cytlus_entry_body(void);

static i32 grade(i32 n) {
    if (n >= 90) {
        return 4;
    } else if (n >= 80) {
        return 3;
    } else if (n >= 70) {
        return 2;
    } else {
        return 1;
    }
}

static i32 sign(i32 n) {
    if (n > 0) {
        return 2;
    } else if (n < 0) {
        return 1;
    }
    return 0;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp6;
    i32 cytlus_temp7;

    const i32 a = grade(95);
    const i32 b = grade(85);
    const i32 c = grade(75);
    const i32 d = grade(10);
    const i32 sum = (cytlus_temp0 = (cytlus_temp1 = (cytlus_temp2 = a, cytlus_checked_add_i32(cytlus_temp2, b)), cytlus_checked_add_i32(cytlus_temp1, c)), cytlus_checked_add_i32(cytlus_temp0, d));
    const i32 s = (cytlus_temp3 = (cytlus_temp4 = sign(5), cytlus_checked_add_i32(cytlus_temp4, sign((cytlus_temp5 = 0, cytlus_checked_sub_i32(cytlus_temp5, 5))))), cytlus_checked_add_i32(cytlus_temp3, sign(0)));
    return cytlus_temp6 = (cytlus_temp7 = sum, cytlus_checked_mul_i32(cytlus_temp7, 2)), cytlus_checked_add_i32(cytlus_temp6, s);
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
