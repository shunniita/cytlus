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
static inline i32 cytlus_checked_add_i32_0(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Function Prototypes
static i32 cytlus_abs_0(i32 value);
static i32 cytlus___abcdefghijklmnopqrst_1_more(void);
static i32 cytlus_entry_body(void);
extern i32 abcdefghijklmnopqrstuvwxyzabcde(i32 value);
extern i32 cytlus_checked_add_i32(i32 value);
extern i32 cytlus_abs(i32 value);
extern i32 cytlus___abcdefghijklmnopqrst_0(i32 value);

static i32 cytlus_abs_0(i32 value) {
    i32 cytlus_temp0;

    return cytlus_temp0 = value, cytlus_checked_add_i32_0(cytlus_temp0, 1);
}

static i32 cytlus___abcdefghijklmnopqrst_1_more(void) {
    return 3;
}

static i32 cytlus_entry_body(void) {
    const i32 cytlus___abcdefghijklmnopqrst_2 = 5;
    if (abcdefghijklmnopqrstuvwxyzabcde(17) != 17) {
        return 1;
    }
    if (cytlus_abs(cytlus_abs_0(cytlus_checked_add_i32(10))) != 14) {
        return 2;
    }
    if (cytlus___abcdefghijklmnopqrst_0(cytlus___abcdefghijklmnopqrst_2) != 5) {
        return 3;
    }
    if (cytlus___abcdefghijklmnopqrst_1_more() != 3) {
        return 4;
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
