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
static inline u8 cytlus_checked_add_u8(u8 lhs, u8 rhs) {
    if (lhs > UINT8_MAX - rhs) { cytlus_trap(); }
    return (u8)(lhs + rhs);
}

// Function Prototypes
static u8 overflow_add_u8(void);
static i32 cytlus_entry_body(void);

static u8 overflow_add_u8(void) {
    u8 cytlus_temp0;

    const u8 a = 200;
    const u8 b = 100;
    return cytlus_temp0 = a, cytlus_checked_add_u8(cytlus_temp0, b);
}

static i32 cytlus_entry_body(void) {
    const u8 r = overflow_add_u8();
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
