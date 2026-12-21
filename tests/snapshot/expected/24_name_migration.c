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
static inline i32 cytlus_cast_i64_to_i32(i64 cytlus_value_0) {
    if (cytlus_value_0 < (i64)(-2147483647 - 1)) { cytlus_trap(); }
    if (cytlus_value_0 > (i64)2147483647) { cytlus_trap(); }
    return (i32)cytlus_value_0;
}

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Struct Definitions
typedef struct cytlus___Point {
    i32 cytlus___x;
    i32 cytlus___y;
} cytlus___Point;

// Function Prototypes
static i32 cytlus___sum(i32 cytlus___a, i32 cytlus___b);
static i32 cytlus_remove(i32 cytlus___n);
static i32 cytlus_size_t(i32 cytlus___n);
static i32 cytlus_entry_body(void);

static i32 cytlus___sum(i32 cytlus___a, i32 cytlus___b) {
    i32 cytlus_temp0;

    const i32 cytlus___total = (cytlus_temp0 = cytlus___a, cytlus_checked_add_i32(cytlus_temp0, cytlus___b));
    return cytlus___total;
}

static i32 cytlus_remove(i32 cytlus___n) {
    return cytlus___n;
}

static i32 cytlus_size_t(i32 cytlus___n) {
    return cytlus___n;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;

    const i32 cytlus_value = 1;
    const cytlus___Point cytlus___p = (cytlus___Point){ .cytlus___x = 2, .cytlus___y = 3 };
    const i64 cytlus___wide = 4;
    const i32 cytlus___narrow = cytlus_cast_i64_to_i32(cytlus___wide);
    return cytlus_temp1 = (cytlus_temp2 = (cytlus_temp3 = (cytlus_temp4 = cytlus___sum(cytlus___p.cytlus___x, cytlus___p.cytlus___y), cytlus_checked_add_i32(cytlus_temp4, cytlus_remove(1))), cytlus_checked_add_i32(cytlus_temp3, cytlus_size_t(2))), cytlus_checked_add_i32(cytlus_temp2, cytlus___narrow)), cytlus_checked_add_i32(cytlus_temp1, cytlus_value);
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
