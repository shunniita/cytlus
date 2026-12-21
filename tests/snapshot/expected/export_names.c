#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>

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
static inline i32 cytlus_checked_add_i32_0(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Function Prototypes
i32 abcdefghijklmnopqrstuvwxyzabcde(void);
i32 api(void);
i32 api_more(void);
i32 cytlus_checked_add_i32(i32 value);
i32 cytlus_abs(i32 value);
i32 cytlus_temp0(void);
static i32 cytlus_abs_0(i32 value);
static i32 ordinary_visible(i32 value);
i32 cytlus___abcdefghijklmnopqrst_0(void);
static i32 cytlus___abcdefghijklmnopqrst_1_more(void);
i32 export_names(void);
extern i32 c_roundtrip(i32 value);

i32 abcdefghijklmnopqrstuvwxyzabcde(void) {
    return 31;
}

i32 api(void) {
    return 2;
}

i32 api_more(void) {
    return 3;
}

i32 cytlus_checked_add_i32(i32 value) {
    return value;
}

i32 cytlus_abs(i32 value) {
    return value;
}

i32 cytlus_temp0(void) {
    return 5;
}

static i32 cytlus_abs_0(i32 value) {
    i32 cytlus_temp0_0;

    return cytlus_temp0_0 = value, cytlus_checked_add_i32_0(cytlus_temp0_0, 1);
}

static i32 ordinary_visible(i32 value) {
    i32 cytlus_temp1;

    return cytlus_temp1 = c_roundtrip(cytlus_abs(cytlus_abs_0(cytlus_checked_add_i32(value)))), cytlus_checked_add_i32_0(cytlus_temp1, cytlus_temp0());
}

i32 cytlus___abcdefghijklmnopqrst_0(void) {
    return 7;
}

static i32 cytlus___abcdefghijklmnopqrst_1_more(void) {
    return 11;
}

i32 export_names(void) {
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp6;

    const i32 cytlus___abcdefghijklmnopqrst_2 = 1;
    return cytlus_temp2 = (cytlus_temp3 = (cytlus_temp4 = (cytlus_temp5 = (cytlus_temp6 = ordinary_visible(cytlus___abcdefghijklmnopqrst_2), cytlus_checked_add_i32_0(cytlus_temp6, abcdefghijklmnopqrstuvwxyzabcde())), cytlus_checked_add_i32_0(cytlus_temp5, api())), cytlus_checked_add_i32_0(cytlus_temp4, api_more())), cytlus_checked_add_i32_0(cytlus_temp3, cytlus___abcdefghijklmnopqrst_0())), cytlus_checked_add_i32_0(cytlus_temp2, cytlus___abcdefghijklmnopqrst_1_more());
}
