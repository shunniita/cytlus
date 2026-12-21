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

// Struct Definitions
typedef struct FloatBox {
    f32 value;
} FloatBox;

typedef struct cytlus_array_f32_1 {
    f32 cytlus_items[1];
} cytlus_array_f32_1;

// Function Prototypes
static f32 identity_float(f32 x);
static f32 literal_float(void);
static i32 cytlus_entry_body(void);

static f32 identity_float(f32 x) {
    return x;
}

static f32 literal_float(void) {
    return 0xa66666p-22f;
}

static i32 cytlus_entry_body(void) {
    f32 a = 0xa66666p-22f;
    if (a < 0xa66666p-22f) {
        return 1;
    }
    if (-a > -0xa66666p-22f) {
        return 2;
    }
    if (a != 0xa66666p-22f) {
        return 3;
    }
    if (!(a == 0xa66666p-22f)) {
        return 4;
    }
    if (!(a <= 0xa66666p-22f)) {
        return 5;
    }
    if (!(a >= 0xa66666p-22f)) {
        return 6;
    }
    if (a > 0xa66666p-22f) {
        return 7;
    }
    a = 0xa66666p-22f;
    const FloatBox boxed = (FloatBox){ .value = 0xa66666p-22f };
    cytlus_array_f32_1 arr = { { 0xa66666p-22f } };
    arr.cytlus_items[0] = 0xa66666p-22f;
    if (boxed.value != a || arr.cytlus_items[0] != a || identity_float(0xa66666p-22f) != a || literal_float() != a) {
        return 8;
    }
    const f32 witness = 0x800001p-23f;
    if (witness != 0x800001p-23f) {
        return 9;
    }
    if (-0x0p+0f != 0x0p+0f || -0x0p+0 != 0x0p+0) {
        return 10;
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
