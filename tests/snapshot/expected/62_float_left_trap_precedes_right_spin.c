#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <limits.h>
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

// Float Helpers
static inline float cytlus_float_div_f32(float lhs, float rhs) {
    if (rhs == 0.0f) { cytlus_trap(); }
    volatile float result = lhs / rhs;
    return result;
}

// Function Prototypes
static f32 boom(void);
static f32 spin(void);
static i32 cytlus_entry_body(void);

static f32 boom(void) {
    f32 cytlus_temp0;

    return cytlus_temp0 = 0x800000p-23f, cytlus_float_div_f32(cytlus_temp0, 0x0p+0f);
}

static f32 spin(void) {
    while (true) {
    }
    return 0x800000p-23f;
}

static i32 cytlus_entry_body(void) {
    f32 cytlus_temp1;

    const f32 x = (cytlus_temp1 = boom(), cytlus_float_div_f32(cytlus_temp1, spin()));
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
