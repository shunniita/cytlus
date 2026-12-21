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
static inline i64 cytlus_checked_rem_i64(i64 lhs, i64 rhs) {
    if (rhs == 0) { cytlus_trap(); }
    if (lhs == INT64_MIN && rhs == -1) { cytlus_trap(); }
    return (i64)(lhs % rhs);
}
static inline i64 cytlus_checked_sub_i64(i64 lhs, i64 rhs) {
    if (rhs > 0 && lhs < INT64_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT64_MAX + rhs) { cytlus_trap(); }
    return (i64)(lhs - rhs);
}

// Function Prototypes
static i64 rem_by(i64 m, i64 d);
static i32 cytlus_entry_body(void);

static i64 rem_by(i64 m, i64 d) {
    i64 cytlus_temp0;

    return cytlus_temp0 = m, cytlus_checked_rem_i64(cytlus_temp0, d);
}

static i32 cytlus_entry_body(void) {
    i64 cytlus_temp1;

    const i64 m = (cytlus_temp1 = -9223372036854775807, cytlus_checked_sub_i64(cytlus_temp1, 1));
    const i64 d = -1;
    const i64 r = rem_by(m, d);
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
