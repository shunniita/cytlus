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

// Float Helpers
static inline float cytlus_float_add_f32(float lhs, float rhs) {
    volatile float result = lhs + rhs;
    return result;
}
static inline float cytlus_float_sub_f32(float lhs, float rhs) {
    volatile float result = lhs - rhs;
    return result;
}
static inline float cytlus_float_mul_f32(float lhs, float rhs) {
    volatile float result = lhs * rhs;
    return result;
}
static inline double cytlus_float_add_f64(double lhs, double rhs) {
    volatile double result = lhs + rhs;
    return result;
}
static inline double cytlus_float_sub_f64(double lhs, double rhs) {
    volatile double result = lhs - rhs;
    return result;
}
static inline double cytlus_float_mul_f64(double lhs, double rhs) {
    volatile double result = lhs * rhs;
    return result;
}

// Function Prototypes
static f32 calculate32(f32 a, f32 b);
static f64 calculate64(f64 a, f64 b);
static i32 cytlus_entry_body(void);

static f32 calculate32(f32 a, f32 b) {
    return cytlus_float_mul_f32(cytlus_float_add_f32(a, b), cytlus_float_sub_f32(a, b));
}

static f64 calculate64(f64 a, f64 b) {
    return cytlus_float_mul_f64(cytlus_float_add_f64(a, b), cytlus_float_sub_f64(a, b));
}

static i32 cytlus_entry_body(void) {
    if (calculate32(0xc00000p-22f, 0x800000p-23f) != 0x800000p-20f) {
        return 1;
    }
    if (calculate64(0x18000000000000p-51, 0x10000000000000p-52) != 0x10000000000000p-49) {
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
