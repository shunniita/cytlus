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

static uint64_t cytlus_index_i64(int64_t index, uint64_t length) {
    if (index < 0 || (uint64_t)index >= length) { cytlus_trap(); }
    return (uint64_t)index;
}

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
static inline i32 cytlus_checked_div_i32(i32 lhs, i32 rhs) {
    if (rhs == 0) { cytlus_trap(); }
    if (lhs == INT32_MIN && rhs == -1) { cytlus_trap(); }
    return (i32)(lhs / rhs);
}
static inline i32 cytlus_checked_rem_i32(i32 lhs, i32 rhs) {
    if (rhs == 0) { cytlus_trap(); }
    if (lhs == INT32_MIN && rhs == -1) { cytlus_trap(); }
    return (i32)(lhs % rhs);
}
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Struct Definitions
typedef struct Box {
    i32 value;
} Box;

typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

// Function Prototypes
static i32 id(i32 value);
static i32 pair(i32 a, i32 b);
static bool logic(bool a, bool b, bool c);
static bool compare(i32 a, i32 b, i32 c);
static i32 left(void);
static i32 right(void);
static i32 cytlus_entry_body(void);

static i32 id(i32 value) {
    return value;
}

static i32 pair(i32 a, i32 b) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;

    return cytlus_temp0 = (cytlus_temp1 = a, cytlus_checked_mul_i32(cytlus_temp1, 10)), cytlus_checked_add_i32(cytlus_temp0, b);
}

static bool logic(bool a, bool b, bool c) {
    return (a || b) && c;
}

static bool compare(i32 a, i32 b, i32 c) {
    return (a < b) == (b >= c);
}

static i32 left(void) {
    return 16;
}

static i32 right(void) {
    return 8;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp6;
    i32 cytlus_temp7;
    i32 cytlus_temp8;
    i32 cytlus_temp9;
    i32 cytlus_temp10;
    i32 cytlus_temp11;
    i32 cytlus_temp12;
    i32 cytlus_temp13;
    i32 cytlus_temp14;
    i32 cytlus_temp15;
    i32 cytlus_temp16;
    i32 cytlus_temp17;
    i32 cytlus_temp18;
    cytlus_array_i32_2 cytlus_temp19;

    i32 x = 0;
    i32 n = (cytlus_temp2 = (cytlus_temp3 = left(), cytlus_checked_div_i32(cytlus_temp3, right())), cytlus_checked_div_i32(cytlus_temp2, (cytlus_temp4 = left(), cytlus_checked_div_i32(cytlus_temp4, right()))));
    if (n != 1) {
        return 1;
    }
    n = (cytlus_temp5 = 3, cytlus_checked_add_i32(cytlus_temp5, 4));
    if (n != 7) {
        return 2;
    }
    if (id((cytlus_temp6 = 12, cytlus_checked_div_i32(cytlus_temp6, 3))) != 4) {
        return 3;
    }
    if ((cytlus_temp18 = (cytlus_temp7 = 8, cytlus_checked_div_i32(cytlus_temp7, 2)), pair(cytlus_temp18, (cytlus_temp8 = 9, cytlus_checked_rem_i32(cytlus_temp8, 4)))) != 41) {
        return 4;
    }
    const cytlus_array_i32_2 xs = (cytlus_temp19.cytlus_items[0] = (cytlus_temp9 = 12, cytlus_checked_div_i32(cytlus_temp9, 3)), cytlus_temp19.cytlus_items[1] = (cytlus_temp10 = 10, cytlus_checked_sub_i32(cytlus_temp10, (cytlus_temp11 = 3, cytlus_checked_mul_i32(cytlus_temp11, 2)))), cytlus_temp19);
    const Box box = (Box){ .value = (cytlus_temp12 = 16, cytlus_checked_div_i32(cytlus_temp12, (cytlus_temp13 = 8, cytlus_checked_div_i32(cytlus_temp13, 2)))) };
    if (xs.cytlus_items[0] != box.value || xs.cytlus_items[cytlus_index_i64((cytlus_temp14 = 0, cytlus_checked_add_i32(cytlus_temp14, 1)), 2u)] != 4) {
        return 5;
    }
    if ((Box){ .value = (cytlus_temp15 = 8, cytlus_checked_div_i32(cytlus_temp15, 2)) }.value != 4) {
        return 6;
    }
    if (logic(true, false, false)) {
        return 7;
    }
    if (!compare(1, 2, 2)) {
        return 8;
    }
    if ((true == false) == false && !(2 < 1)) {
        x = 9;
    } else {
        return 9;
    }
    if (x != 9) {
        return 10;
    }
    if (false) {
        return 11;
    } else if (1 <= 2 && 3 > 2) {
        x = 10;
    }
    while (1) {
        if (!(false && (cytlus_temp16 = left(), cytlus_checked_div_i32(cytlus_temp16, right())) > 0)) {
            break;
        }
        return 12;
    }
    if ((false && (cytlus_temp17 = left(), cytlus_checked_div_i32(cytlus_temp17, right())) == 99) || (true && x == 10)) {
        x = 11;
    }
    if (x != 11) {
        return 13;
    }
    const f32 f = - -0x800000p-22f;
    if (f != 0x800000p-22f) {
        return 14;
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
