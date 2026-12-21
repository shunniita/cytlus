#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <limits.h>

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
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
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
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Struct Definitions
typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct Result {
    i32 value;
    i32 index;
    cytlus_array_i32_2 values;
} Result;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

// Function Prototypes
static Result make(i32 value);
static i32 pair(i32 left, i32 right);
static Result trap_result(void);
static Result recursive(i32 value);
static i32 cytlus_entry_body(void);

static Result make(i32 value) {
    i32 cytlus_temp0;

    return (Result){ .value = value, .index = value, .values = { { value, (cytlus_temp0 = value, cytlus_checked_add_i32(cytlus_temp0, 1)) } } };
}

static i32 pair(i32 left, i32 right) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;

    return cytlus_temp1 = (cytlus_temp2 = left, cytlus_checked_mul_i32(cytlus_temp2, 10)), cytlus_checked_add_i32(cytlus_temp1, right);
}

static Result trap_result(void) {
    i32 cytlus_temp3;

    const i32 maximum = 2147483647;
    const i32 trapped = (cytlus_temp3 = maximum, cytlus_checked_add_i32(cytlus_temp3, 1));
    return (Result){ .value = trapped, .index = 0, .values = { { 0, 0 } } };
}

static Result recursive(i32 value) {
    i32 cytlus_temp4;
    Result cytlus_temp5;
    Result cytlus_temp6;

    if (value == 0) {
        return (Result){ .value = 0, .index = 1, .values = { { 0, 0 } } };
    }
    return (Result){ .value = (cytlus_temp5 = make(value), cytlus_temp5.values.cytlus_items[cytlus_index_i64((cytlus_temp6 = recursive((cytlus_temp4 = value, cytlus_checked_sub_i32(cytlus_temp4, 1))), cytlus_temp6.index), 2u)]), .index = 1, .values = { { value, value } } };
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp7;
    i32 cytlus_temp8;
    i32 cytlus_temp9;
    cytlus_array_i32_2 *cytlus_temp10;
    Result cytlus_temp11;
    Result cytlus_temp12;
    Result cytlus_temp13;
    i32 cytlus_temp14;

    cytlus_array_i32_2x2 matrix = { { { { 0, 0 } }, { { 0, 0 } } } };
    cytlus_temp10 = &matrix.cytlus_items[cytlus_index_i64((cytlus_temp11 = make(1), cytlus_temp11.index), 2u)], (*cytlus_temp10) = (cytlus_temp12 = make(20), cytlus_temp12.values);
    if (matrix.cytlus_items[0].cytlus_items[0] != 0 || matrix.cytlus_items[0].cytlus_items[1] != 0 || matrix.cytlus_items[1].cytlus_items[0] != 20 || matrix.cytlus_items[1].cytlus_items[1] != 21) {
        return 1;
    }
    const i32 composed = (cytlus_temp14 = (cytlus_temp11 = make(10), cytlus_temp11.values.cytlus_items[cytlus_index_i64((cytlus_temp12 = make(1), cytlus_temp12.index), 2u)]), pair(cytlus_temp14, (cytlus_temp13 = make(2), cytlus_temp13.value)));
    if (composed != 112) {
        return 2;
    }
    if (false && (cytlus_temp11 = trap_result(), cytlus_temp11.value) > 0) {
        return 3;
    }
    if (true || (cytlus_temp11 = trap_result(), cytlus_temp11.value) > 0) {
    } else {
        return 4;
    }
    i32 iteration = 0;
    i32 total = 0;
    while (1) {
        if (!(iteration < 4 && (cytlus_temp11 = make(iteration), cytlus_temp11.value) == iteration)) {
            break;
        }
        total = (cytlus_temp7 = total, cytlus_checked_add_i32(cytlus_temp7, (cytlus_temp11 = make((cytlus_temp8 = iteration, cytlus_checked_add_i32(cytlus_temp8, 1))), cytlus_temp11.value)));
        iteration = (cytlus_temp9 = iteration, cytlus_checked_add_i32(cytlus_temp9, 1));
    }
    if (iteration != 4 || total != 10) {
        return 5;
    }
    if ((cytlus_temp11 = recursive(3), cytlus_temp11.value) != 4) {
        return 6;
    }
    return 83;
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
