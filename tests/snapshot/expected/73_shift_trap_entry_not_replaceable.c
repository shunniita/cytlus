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
static inline u8 cytlus_checked_shl_u8(u8 lhs, u8 rhs) {
    if (rhs >= 8) { cytlus_trap(); }
    return (u8)((u64)lhs << rhs);
}

// Function Prototypes
void cytlus_abort(void);
static i32 cytlus_entry_body(void);

void cytlus_abort(void) {
}

static i32 cytlus_entry_body(void) {
    u8 cytlus_temp0;

    const u8 value = 1;
    const u8 count = 8;
    const u8 result = (cytlus_temp0 = value, cytlus_checked_shl_u8(cytlus_temp0, count));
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
