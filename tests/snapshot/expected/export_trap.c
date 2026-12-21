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

// Function Prototypes
static i32 boom(void);
i32 export_trap(void);
extern i32 c_later(void);
extern i32 c_pair(i32 a, i32 b);
extern void c_after(void);

static i32 boom(void) {
    i32 cytlus_temp0;

    const i32 maximum = 2147483647;
    return cytlus_temp0 = maximum, cytlus_checked_add_i32(cytlus_temp0, 1);
}

i32 export_trap(void) {
    i32 cytlus_temp1;

    const i32 result = (cytlus_temp1 = boom(), c_pair(cytlus_temp1, c_later()));
    c_after();
    return result;
}
