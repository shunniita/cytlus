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

// Struct Definitions
typedef struct Accumulator {
    i32 total;
} Accumulator;

// Function Prototypes
i32 main(void);
Accumulator make_acc(i32 init);
Accumulator add_val(Accumulator acc, i32 val);
Accumulator step_left(Accumulator acc);
Accumulator step_right(Accumulator acc);

i32 main(void) {
    const Accumulator a0 = make_acc(5);
    const Accumulator a1 = step_left(a0);
    const Accumulator a2 = step_right(a1);
    return a2.total;
}

Accumulator make_acc(i32 init) {
    return (Accumulator){ .total = init };
}

Accumulator add_val(Accumulator acc, i32 val) {
    i32 cytlus_temp0;

    return (Accumulator){ .total = (cytlus_temp0 = acc.total, cytlus_checked_add_i32(cytlus_temp0, val)) };
}

Accumulator step_left(Accumulator acc) {
    return add_val(acc, 10);
}

Accumulator step_right(Accumulator acc) {
    return add_val(acc, 20);
}

