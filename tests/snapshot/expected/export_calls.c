#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <float.h>
#if FLT_RADIX != 2 || FLT_MANT_DIG != 24 || FLT_MIN_EXP != -125 || FLT_MAX_EXP != 128
#error "Cytlus f32 requires C float to be IEEE 754 binary32; see docs/LANGUAGE_SPEC.md#c-float-format"
#endif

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
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}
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

// Float Helpers
static inline float cytlus_float_add_f32(float lhs, float rhs) {
    volatile float result = lhs + rhs;
    return result;
}

// Struct Definitions
typedef struct LocalBox {
    f32 value;
} LocalBox;

typedef struct cytlus_array_f32_2 {
    f32 cytlus_items[2];
} cytlus_array_f32_2;

// Function Prototypes
static i32 forward_call(i32 n);
static i32 normal_step(i32 expected);
i32 export_calls(void);
i32 export_factorial(i32 n);
bool export_even(i32 n);
bool export_odd(i32 n);
i32 export_capture(i32 n);
extern i32 c_step(i32 expected);
extern i32 c_pack(i32 a, i32 b, i32 c);
extern bool c_bool(i32 expected, bool value);
extern bool c_loop_condition(void);
extern void c_loop_body(void);
extern void c_for(i32 value);
extern i32 c_next(void);
extern i32 c_sum(i32 a, i32 b);

static i32 forward_call(i32 n) {
    return export_factorial(n);
}

static i32 normal_step(i32 expected) {
    return c_step(expected);
}

i32 export_calls(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp6;
    i32 cytlus_temp7;

    if ((cytlus_temp6 = c_step(1), cytlus_temp7 = normal_step(2), c_pack(cytlus_temp6, cytlus_temp7, c_step(3))) != 4) {
        return 1;
    }
    if (false && c_bool(99, true)) {
        return 2;
    }
    if (!(true || c_bool(99, false))) {
        return 3;
    }
    if (!(true && c_bool(5, true))) {
        return 4;
    }
    if (!(false || c_bool(6, true))) {
        return 5;
    }
    if (c_bool(7, true)) {
        c_step(8);
    } else {
        c_step(99);
    }
    while (1) {
        if (!(c_loop_condition())) {
            break;
        }
        c_loop_body();
    }
    {
        i32 i = 0;
        while (1) {
            if (!(i < 3)) {
                break;
            }
            {
                c_for(i);
            }
            i = (cytlus_temp0 = i, cytlus_checked_add_i32(cytlus_temp0, 1));
        }
    }
    const cytlus_array_f32_2 values = { { 0xc00000p-23f, 0xa00000p-22f } };
    const LocalBox box = (LocalBox){ .value = cytlus_float_add_f32(values.cytlus_items[0], values.cytlus_items[1]) };
    if (box.value != 0x800000p-21f) {
        return 6;
    }
    const i32 export = forward_call(5);
    if (export != 120 || !export_even(8) || export_even(7)) {
        return 7;
    }
    return export_capture(4);
}

i32 export_factorial(i32 n) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;

    if (n <= 1) {
        return 1;
    }
    return cytlus_temp1 = n, cytlus_checked_mul_i32(cytlus_temp1, export_factorial((cytlus_temp2 = n, cytlus_checked_sub_i32(cytlus_temp2, 1))));
}

bool export_even(i32 n) {
    i32 cytlus_temp3;

    if (n == 0) {
        return true;
    }
    return export_odd((cytlus_temp3 = n, cytlus_checked_sub_i32(cytlus_temp3, 1)));
}

bool export_odd(i32 n) {
    i32 cytlus_temp4;

    if (n == 0) {
        return false;
    }
    return export_even((cytlus_temp4 = n, cytlus_checked_sub_i32(cytlus_temp4, 1)));
}

i32 export_capture(i32 n) {
    i32 cytlus_temp5;
    i32 cytlus_temp8;

    if (n == 0) {
        return 0;
    }
    return cytlus_temp8 = c_next(), c_sum(cytlus_temp8, export_capture((cytlus_temp5 = n, cytlus_checked_sub_i32(cytlus_temp5, 1))));
}
