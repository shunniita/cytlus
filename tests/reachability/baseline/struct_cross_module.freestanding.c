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
static inline i32 cytlus_checked_mul_i32(i32 lhs, i32 rhs) {
    if (lhs > 0) {
        if (rhs > 0) { if (lhs > INT32_MAX / rhs) { cytlus_trap(); } }
        else { if (rhs < INT32_MIN / lhs) { cytlus_trap(); } }
    } else {
        if (rhs > 0) { if (lhs < INT32_MIN / rhs) { cytlus_trap(); } }
        else { if (lhs != 0 && rhs < INT32_MAX / lhs) { cytlus_trap(); } }
    }
    return (i32)(lhs * rhs);
}
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Struct Definitions
typedef struct Payload {
    i32 code;
    i32 amount;
} Payload;

// Function Prototypes
i32 main(void);
Payload create_payload(i32 code, i32 amount);
i32 process_payload(Payload p, i32 multiplier);
Payload update_payload(Payload p, i32 delta);

i32 main(void) {
    const Payload p = create_payload(10, 5);
    const Payload updated = update_payload(p, 3);
    return process_payload(updated, 5);
}

Payload create_payload(i32 code, i32 amount) {
    return (Payload){ .code = code, .amount = amount };
}

i32 process_payload(Payload p, i32 multiplier) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;

    return cytlus_temp0 = p.code, cytlus_checked_add_i32(cytlus_temp0, (cytlus_temp1 = p.amount, cytlus_checked_mul_i32(cytlus_temp1, multiplier)));
}

Payload update_payload(Payload p, i32 delta) {
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    Payload cytlus_temp4;

    return cytlus_temp4.code = (cytlus_temp2 = p.code, cytlus_checked_add_i32(cytlus_temp2, 1)), cytlus_temp4.amount = (cytlus_temp3 = p.amount, cytlus_checked_add_i32(cytlus_temp3, delta)), cytlus_temp4;
}

