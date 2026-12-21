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
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Struct Definitions
typedef struct Report {
    i32 cytlus_errno;
    i32 cytlus_EDOM;
} Report;

// Function Prototypes
static i32 check(i32 cytlus_errno_0);
static i32 cytlus_entry_body(void);

static i32 check(i32 cytlus_errno_0) {
    i32 cytlus_temp0;

    const i32 cytlus_EINVAL = (cytlus_temp0 = cytlus_errno_0, cytlus_checked_add_i32(cytlus_temp0, 1));
    return cytlus_EINVAL;
}

static i32 cytlus_entry_body(void) {
    const Report r = (Report){ .cytlus_errno = check(1), .cytlus_EDOM = 3 };
    if (r.cytlus_errno != 2) {
        return 1;
    }
    if (r.cytlus_EDOM != 3) {
        return 2;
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
