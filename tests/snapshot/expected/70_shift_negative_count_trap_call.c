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

// Function Prototypes
static i32 shift_right(i32 value, i32 count);
static i32 cytlus_entry_body(void);

static i32 shift_right(i32 value, i32 count) {
    i32 cytlus_temp0;

    return cytlus_temp0 = value, cytlus_checked_shr_i32(cytlus_temp0, count);
}

static i32 cytlus_entry_body(void) {
    const i32 result = shift_right(-8, -1);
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
