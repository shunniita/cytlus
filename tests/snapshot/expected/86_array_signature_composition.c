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

// Function Prototypes
static cytlus_array_i32_2 make(void);
static cytlus_array_i32_2 make_n(i32 n);
static i32 take(cytlus_array_i32_2 a);
static i32 index(void);
static cytlus_array_i32_2 trap_array(void);
static cytlus_array_i32_2 rec(i32 n);
static i32 cytlus_entry_body(void);

static cytlus_array_i32_2 make(void) {
    cytlus_array_i32_2 cytlus_temp0;

    return cytlus_temp0.cytlus_items[0] = 3, cytlus_temp0.cytlus_items[1] = 4, cytlus_temp0;
}

static cytlus_array_i32_2 make_n(i32 n) {
    i32 cytlus_temp1;
    cytlus_array_i32_2 cytlus_temp2;

    return cytlus_temp2.cytlus_items[0] = n, cytlus_temp2.cytlus_items[1] = (cytlus_temp1 = n, cytlus_checked_add_i32(cytlus_temp1, 1)), cytlus_temp2;
}

static i32 take(cytlus_array_i32_2 a) {
    i32 cytlus_temp3;
    i32 cytlus_temp4;

    return cytlus_temp3 = (cytlus_temp4 = a.cytlus_items[0], cytlus_checked_mul_i32(cytlus_temp4, 10)), cytlus_checked_add_i32(cytlus_temp3, a.cytlus_items[1]);
}

static i32 index(void) {
    return 1;
}

static cytlus_array_i32_2 trap_array(void) {
    i32 cytlus_temp5;
    cytlus_array_i32_2 cytlus_temp6;

    const i32 maximum = 2147483647;
    const i32 trapped = (cytlus_temp5 = maximum, cytlus_checked_add_i32(cytlus_temp5, 1));
    return cytlus_temp6.cytlus_items[0] = trapped, cytlus_temp6.cytlus_items[1] = 0, cytlus_temp6;
}

static cytlus_array_i32_2 rec(i32 n) {
    i32 cytlus_temp7;
    i32 cytlus_temp8;
    cytlus_array_i32_2 cytlus_temp9;
    cytlus_array_i32_2 cytlus_temp10;
    cytlus_array_i32_2 cytlus_temp11;

    if (n == 0) {
        return cytlus_temp9.cytlus_items[0] = 0, cytlus_temp9.cytlus_items[1] = 1, cytlus_temp9;
    }
    return cytlus_temp9.cytlus_items[0] = n, cytlus_temp9.cytlus_items[1] = (cytlus_temp7 = take(make_n(n)), cytlus_checked_add_i32(cytlus_temp7, (cytlus_temp10 = rec((cytlus_temp8 = n, cytlus_checked_sub_i32(cytlus_temp8, 1))), cytlus_temp10.cytlus_items[cytlus_index_i64((cytlus_temp11 = make_n(0), cytlus_temp11.cytlus_items[1]), 2u)]))), cytlus_temp9;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp12;
    i32 cytlus_temp13;
    i32 cytlus_temp14;
    i32 cytlus_temp15;
    i32 cytlus_temp16;
    i32 cytlus_temp17;
    i32 cytlus_temp18;
    i32 cytlus_temp19;
    cytlus_array_i32_2 cytlus_temp20;
    cytlus_array_i32_2 cytlus_temp21;

    if (take(make()) != 34) {
        return 1;
    }
    if (take((cytlus_temp20.cytlus_items[0] = (cytlus_temp21 = make(), cytlus_temp21.cytlus_items[0]), cytlus_temp20.cytlus_items[1] = 1, cytlus_temp20)) != 31) {
        return 2;
    }
    const cytlus_array_i32_2 values = { { 70, 80 } };
    if (values.cytlus_items[cytlus_index_i64((cytlus_temp12 = (cytlus_temp13 = (cytlus_temp20 = make(), cytlus_temp20.cytlus_items[0]), cytlus_checked_sub_i32(cytlus_temp13, 3)), cytlus_checked_add_i32(cytlus_temp12, index())), 2u)] != 80) {
        return 3;
    }
    if (values.cytlus_items[cytlus_index_i64((cytlus_temp14 = (cytlus_temp20 = make_n(0), cytlus_temp20.cytlus_items[cytlus_index_i64(index(), 2u)]), cytlus_checked_sub_i32(cytlus_temp14, 1)), 2u)] != 70) {
        return 4;
    }
    i32 i = 0;
    i32 total = 0;
    while (1) {
        if (!(i < 3)) {
            break;
        }
        total = (cytlus_temp15 = (cytlus_temp16 = total, cytlus_checked_add_i32(cytlus_temp16, take(make_n(i)))), cytlus_checked_add_i32(cytlus_temp15, (cytlus_temp20 = make_n(i), cytlus_temp20.cytlus_items[1])));
        i = (cytlus_temp17 = i, cytlus_checked_add_i32(cytlus_temp17, 1));
    }
    if (total != 42) {
        return 5;
    }
    i32 last = 0;
    i = 1;
    while (1) {
        if (!(i <= 3)) {
            break;
        }
        const cytlus_array_i32_2 cur = make_n((cytlus_temp18 = i, cytlus_checked_mul_i32(cytlus_temp18, 10)));
        last = cur.cytlus_items[0];
        i = (cytlus_temp19 = i, cytlus_checked_add_i32(cytlus_temp19, 1));
    }
    if (last != 30) {
        return 6;
    }
    if ((cytlus_temp20 = rec(3), cytlus_temp20.cytlus_items[1]) != 70) {
        return 7;
    }
    if ((cytlus_temp20 = rec(3), cytlus_temp20.cytlus_items[0]) != 3) {
        return 8;
    }
    if (false && (cytlus_temp20 = trap_array(), cytlus_temp20.cytlus_items[0]) > 0) {
        return 9;
    }
    if (true || (cytlus_temp20 = trap_array(), cytlus_temp20.cytlus_items[0]) > 0) {
    } else {
        return 10;
    }
    if (false && take(trap_array()) > 0) {
        return 11;
    }
    if (true || take((cytlus_temp20.cytlus_items[0] = (cytlus_temp21 = trap_array(), cytlus_temp21.cytlus_items[0]), cytlus_temp20.cytlus_items[1] = 1, cytlus_temp20)) > 0) {
    } else {
        return 12;
    }
    return 86;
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
