#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <limits.h>
#include <float.h>
#if FLT_RADIX != 2 || FLT_MANT_DIG != 24 || FLT_MIN_EXP != -125 || FLT_MAX_EXP != 128
#error "Cytlus f32 requires C float to be IEEE 754 binary32; see docs/LANGUAGE_SPEC.md#c-float-format"
#endif
#if FLT_RADIX != 2 || DBL_MANT_DIG != 53 || DBL_MIN_EXP != -1021 || DBL_MAX_EXP != 1024
#error "Cytlus f64 requires C double to be IEEE 754 binary64; see docs/LANGUAGE_SPEC.md#c-float-format"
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
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Float Helpers
static inline float cytlus_float_div_f32(float lhs, float rhs) {
    if (rhs == 0.0f) { cytlus_trap(); }
    volatile float result = lhs / rhs;
    return result;
}
static inline double cytlus_float_div_f64(double lhs, double rhs) {
    if (rhs == 0.0) { cytlus_trap(); }
    volatile double result = lhs / rhs;
    return result;
}

// Struct Definitions
typedef struct Box {
    f32 value;
} Box;

typedef struct cytlus_array_f32_1 {
    f32 cytlus_items[1];
} cytlus_array_f32_1;

// Function Prototypes
static f32 divide(f32 a, f32 b);
static f32 recursive(i32 n);
static i32 cytlus_entry_body(void);

static f32 divide(f32 a, f32 b) {
    f32 cytlus_temp0;

    return cytlus_temp0 = a, cytlus_float_div_f32(cytlus_temp0, b);
}

static f32 recursive(i32 n) {
    f32 cytlus_temp1;
    i32 cytlus_temp2;

    if (n == 0) {
        return 0x800000p-19f;
    }
    return cytlus_temp1 = recursive((cytlus_temp2 = n, cytlus_checked_sub_i32(cytlus_temp2, 1))), cytlus_float_div_f32(cytlus_temp1, 0x800000p-22f);
}

static i32 cytlus_entry_body(void) {
    f32 cytlus_temp3;
    f32 cytlus_temp4;
    f32 cytlus_temp5;
    f64 cytlus_temp6;
    f64 cytlus_temp7;
    f64 cytlus_temp8;

    const cytlus_array_f32_1 xs = { { (cytlus_temp3 = divide(0x800000p-20f, 0x800000p-22f), cytlus_float_div_f32(cytlus_temp3, 0x800000p-22f)) } };
    const Box box = (Box){ .value = (cytlus_temp4 = 0x800000p-20f, cytlus_float_div_f32(cytlus_temp4, 0x800000p-22f)) };
    if ((cytlus_temp5 = box.value, cytlus_float_div_f32(cytlus_temp5, xs.cytlus_items[0])) != 0x800000p-22f) {
        return 1;
    }
    if (recursive(3) != 0x800000p-22f) {
        return 2;
    }
    if (false && divide(0x800000p-23f, 0x0p+0f) > 0x0p+0f) {
        return 3;
    }
    while (1) {
        if (!(false && divide(0x800000p-23f, -0x0p+0f) > 0x0p+0f)) {
            break;
        }
        return 4;
    }
    const f64 x = (cytlus_temp6 = (cytlus_temp7 = 0x10000000000000p-48, cytlus_float_div_f64(cytlus_temp7, 0x10000000000000p-51)), cytlus_float_div_f64(cytlus_temp6, (cytlus_temp8 = 0x10000000000000p-49, cytlus_float_div_f64(cytlus_temp8, 0x10000000000000p-51))));
    if (x != 0x10000000000000p-51) {
        return 5;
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
