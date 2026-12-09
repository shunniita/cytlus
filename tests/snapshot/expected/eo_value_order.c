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
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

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

// Struct Definitions
typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct ValueBox {
    i32 value;
    cytlus_array_i32_2 array;
} ValueBox;

// Function Prototypes
i32 eo_left(void);
i32 eo_right(void);
f32 eo_float_left(void);
f32 eo_float_right(void);
f64 eo_double_left(void);
f64 eo_double_right(void);
ValueBox eo_box(void);
cytlus_array_i32_2 eo_array(void);
i32 eo_three(i32 a, i32 b, i32 c);
i32 eo_mix(i32 a, ValueBox b, cytlus_array_i32_2 c);
ValueBox eo_build(i32 a, i32 b);
i32 eo_arrays(cytlus_array_i32_2 a, cytlus_array_i32_2 b);
i32 eo_identity(i32 a);
i32 eo_boom(void);
i32 eo_spin(void);
i32 eo_trap_first(void);
i32 eo_spin_first(void);
i32 eo_comparisons(void);
i32 eo_floats(void);
i32 eo_arguments(void);
bool eo_short_circuit(bool flag);
static i32 cytlus_entry_body(void);

i32 eo_left(void) {
    return 2;
}

i32 eo_right(void) {
    return 3;
}

f32 eo_float_left(void) {
    return 0x800000p-22f;
}

f32 eo_float_right(void) {
    return 0xc00000p-22f;
}

f64 eo_double_left(void) {
    return 0x10000000000000p-51;
}

f64 eo_double_right(void) {
    return 0x18000000000000p-51;
}

ValueBox eo_box(void) {
    return (ValueBox){ .value = 7, .array = { { 4, 5 } } };
}

cytlus_array_i32_2 eo_array(void) {
    cytlus_array_i32_2 cytlus_temp0;

    return cytlus_temp0.cytlus_items[0] = 6, cytlus_temp0.cytlus_items[1] = 7, cytlus_temp0;
}

i32 eo_three(i32 a, i32 b, i32 c) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;

    return cytlus_temp1 = (cytlus_temp2 = a, cytlus_checked_add_i32(cytlus_temp2, b)), cytlus_checked_add_i32(cytlus_temp1, c);
}

i32 eo_mix(i32 a, ValueBox b, cytlus_array_i32_2 c) {
    i32 cytlus_temp3;
    i32 cytlus_temp4;

    return cytlus_temp3 = (cytlus_temp4 = a, cytlus_checked_add_i32(cytlus_temp4, b.value)), cytlus_checked_add_i32(cytlus_temp3, c.cytlus_items[0]);
}

ValueBox eo_build(i32 a, i32 b) {
    return (ValueBox){ .value = a, .array = { { a, b } } };
}

i32 eo_arrays(cytlus_array_i32_2 a, cytlus_array_i32_2 b) {
    i32 cytlus_temp5;

    return cytlus_temp5 = a.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp5, b.cytlus_items[1]);
}

i32 eo_identity(i32 a) {
    return a;
}

i32 eo_boom(void) {
    i32 cytlus_temp6;

    const i32 maximum = 2147483647;
    return cytlus_temp6 = maximum, cytlus_checked_add_i32(cytlus_temp6, 1);
}

i32 eo_spin(void) {
    while (true) {
    }
    return 0;
}

i32 eo_trap_first(void) {
    i32 cytlus_temp8;

    return cytlus_temp8 = eo_boom(), eo_three(cytlus_temp8, eo_spin(), 0);
}

i32 eo_spin_first(void) {
    i32 cytlus_temp9;

    return cytlus_temp9 = eo_spin(), eo_three(cytlus_temp9, eo_boom(), 0);
}

i32 eo_comparisons(void) {
    i32 cytlus_temp10;

    if (cytlus_temp10 = eo_left(), cytlus_temp10 < eo_right()) {
    } else {
        return 1;
    }
    if (cytlus_temp10 = eo_left(), cytlus_temp10 <= eo_right()) {
    } else {
        return 2;
    }
    if (cytlus_temp10 = eo_left(), cytlus_temp10 > eo_right()) {
        return 3;
    }
    if (cytlus_temp10 = eo_left(), cytlus_temp10 >= eo_right()) {
        return 4;
    }
    if (cytlus_temp10 = eo_left(), cytlus_temp10 == eo_right()) {
        return 5;
    }
    if (cytlus_temp10 = eo_left(), cytlus_temp10 != eo_right()) {
    } else {
        return 6;
    }
    return 0;
}

i32 eo_floats(void) {
    f32 cytlus_temp11;
    f64 cytlus_temp12;

    if ((cytlus_temp11 = eo_float_left(), cytlus_float_add_f32(cytlus_temp11, eo_float_right())) != 0xa00000p-21f) {
        return 1;
    }
    if ((cytlus_temp11 = eo_float_left(), cytlus_float_sub_f32(cytlus_temp11, eo_float_right())) != -0x800000p-23f) {
        return 2;
    }
    if ((cytlus_temp11 = eo_float_left(), cytlus_float_mul_f32(cytlus_temp11, eo_float_right())) != 0xc00000p-21f) {
        return 3;
    }
    if ((cytlus_temp12 = eo_double_left(), cytlus_float_add_f64(cytlus_temp12, eo_double_right())) != 0x14000000000000p-50) {
        return 4;
    }
    if ((cytlus_temp12 = eo_double_left(), cytlus_float_sub_f64(cytlus_temp12, eo_double_right())) != -0x10000000000000p-52) {
        return 5;
    }
    if ((cytlus_temp12 = eo_double_left(), cytlus_float_mul_f64(cytlus_temp12, eo_double_right())) != 0x18000000000000p-50) {
        return 6;
    }
    return 0;
}

i32 eo_arguments(void) {
    ValueBox cytlus_temp7;
    i32 cytlus_temp13;
    i32 cytlus_temp14;
    i32 cytlus_temp15;
    i32 cytlus_temp16;
    ValueBox cytlus_temp17;
    cytlus_array_i32_2 cytlus_temp18;

    const i32 value = (cytlus_temp13 = eo_left(), cytlus_temp14 = (cytlus_temp15 = eo_right(), cytlus_temp16 = eo_left(), eo_three(cytlus_temp15, cytlus_temp16, eo_right())), eo_three(cytlus_temp13, cytlus_temp14, eo_left()));
    if (value != 12) {
        return 1;
    }
    if ((cytlus_temp13 = eo_left(), cytlus_temp17 = eo_box(), eo_mix(cytlus_temp13, cytlus_temp17, eo_array())) != 15) {
        return 2;
    }
    if ((cytlus_temp18 = (cytlus_temp7 = (cytlus_temp13 = eo_left(), eo_build(cytlus_temp13, eo_right())), cytlus_temp7.array), eo_arrays(cytlus_temp18, eo_array())) != 9) {
        return 3;
    }
    cytlus_temp13 = eo_left(), eo_three(cytlus_temp13, eo_right(), 1);
    return eo_identity(eo_left());
}

bool eo_short_circuit(bool flag) {
    i32 cytlus_temp19;
    i32 cytlus_temp20;

    return (flag && (cytlus_temp19 = eo_boom(), cytlus_temp19 < eo_spin())) || (!flag || (cytlus_temp20 = eo_boom(), cytlus_temp20 == eo_spin()));
}

static i32 cytlus_entry_body(void) {
    if (eo_comparisons() != 0) {
        return 1;
    }
    if (eo_floats() != 0) {
        return 2;
    }
    if (eo_arguments() != 2) {
        return 3;
    }
    if (eo_short_circuit(false)) {
    } else {
        return 4;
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
