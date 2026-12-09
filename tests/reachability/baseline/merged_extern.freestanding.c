#include <stdint.h>
#include <stdbool.h>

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
void cytlus_trap_handler(void);
static void cytlus_trap(void) { cytlus_trap_handler(); for (;;) {} }

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Function Prototypes
i32 main(void);
i32 left_sum(i32 x);
i32 right_sum(i32 x);
extern i32 external_sum(i32 a, i32 b);

i32 main(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;

    const i32 l = left_sum(10);
    const i32 r = right_sum(20);
    const i32 total = (cytlus_temp0 = l, cytlus_checked_add_i32(cytlus_temp0, r));
    return cytlus_temp1 = total, cytlus_checked_sub_i32(cytlus_temp1, 307);
}

i32 left_sum(i32 x) {
    return external_sum(x, 100);
}

i32 right_sum(i32 x) {
    return external_sum(x, 200);
}

