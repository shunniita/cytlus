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

// Wrapping Helpers
static inline u8 cytlus_wrapping_rem_u8(u8 cytlus_wrapping_value, u8 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    return (u8)(cytlus_wrapping_value % cytlus_wrapping_rhs);
}

// Function Prototypes
static u8 zero(void);
static i32 cytlus_entry_body(void);

static u8 zero(void) {
    return 0;
}

static i32 cytlus_entry_body(void) {
    const u8 result = cytlus_wrapping_rem_u8(7, zero());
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
