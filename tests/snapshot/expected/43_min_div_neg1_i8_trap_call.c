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
static inline i8 cytlus_checked_div_i8(i8 lhs, i8 rhs) {
    if (rhs == 0) { cytlus_trap(); }
    if (lhs == INT8_MIN && rhs == -1) { cytlus_trap(); }
    return (i8)(lhs / rhs);
}

// Function Prototypes
static i8 div_by(i8 m, i8 d);
static i32 cytlus_entry_body(void);

static i8 div_by(i8 m, i8 d) {
    i8 cytlus_temp0;

    return cytlus_temp0 = m, cytlus_checked_div_i8(cytlus_temp0, d);
}

static i32 cytlus_entry_body(void) {
    const i8 m = -128;
    const i8 d = -1;
    const i8 r = div_by(m, d);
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
