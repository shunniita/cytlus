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
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}
static inline i32 cytlus_checked_div_i32(i32 lhs, i32 rhs) {
    if (rhs == 0) { cytlus_trap(); }
    if (lhs == INT32_MIN && rhs == -1) { cytlus_trap(); }
    return (i32)(lhs / rhs);
}

// Struct Definitions
typedef struct cytlus_CHAR_BIT {
    i32 cytlus_SHRT_MAX;
} cytlus_CHAR_BIT;

// Function Prototypes
static i32 increment(i32 cytlus_SCHAR_MIN);
static void cytlus_entry_body(void);

static i32 increment(i32 cytlus_SCHAR_MIN) {
    i32 cytlus_temp0;

    return cytlus_temp0 = cytlus_SCHAR_MIN, cytlus_checked_add_i32(cytlus_temp0, 1);
}

static void cytlus_entry_body(void) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;

    const cytlus_CHAR_BIT cytlus_LONG_MAX = (cytlus_CHAR_BIT){ .cytlus_SHRT_MAX = increment(41) };
    if (cytlus_LONG_MAX.cytlus_SHRT_MAX == 42) {
        cytlus_temp2 = 1;
    } else {
        cytlus_temp2 = 0;
    }
    const i32 divisor = cytlus_temp2;
    cytlus_temp1 = 1, cytlus_checked_div_i32(cytlus_temp1, divisor);
}

int main(void) {
    cytlus_entry_body();
    return 0;
}
