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
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Function Prototypes
i32 cf_left(void);
i32 cf_right(void);
bool cf_yes(void);
bool cf_no(void);
i32 cf_pair(i32 a, i32 b);
bool cf_less(i32 a, i32 b);
i32 cf_index(i32 n);
i32 cf_limit(void);
i32 cf_step(i32 n);
i32 cf_after(void);
bool cf_boom(void);
bool cf_spin(bool flag);
i32 cf_dynamic(bool flag);
i32 cf_toggle(bool flag);
i32 cf_finite(void);
i32 cf_nested_loops(void);
bool cf_short_and(void);
bool cf_short_or(void);
bool cf_short_nested(void);
bool cf_short_traps(void);
i32 cf_branch(i32 which);
i32 cf_else(void);
i32 cf_recursive(i32 n);
i32 cf_loop_trap(void);
i32 cf_loop_spin(void);
i32 cf_loop_short(void);
static i32 cytlus_entry_body(void);

i32 cf_left(void) {
    return 1;
}

i32 cf_right(void) {
    return 2;
}

bool cf_yes(void) {
    return true;
}

bool cf_no(void) {
    return false;
}

i32 cf_pair(i32 a, i32 b) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;

    return cytlus_temp0 = (cytlus_temp1 = a, cytlus_checked_mul_i32(cytlus_temp1, 10)), cytlus_checked_add_i32(cytlus_temp0, b);
}

bool cf_less(i32 a, i32 b) {
    return a < b;
}

i32 cf_index(i32 n) {
    return n;
}

i32 cf_limit(void) {
    return 3;
}

i32 cf_step(i32 n) {
    i32 cytlus_temp2;

    return cytlus_temp2 = n, cytlus_checked_add_i32(cytlus_temp2, 1);
}

i32 cf_after(void) {
    return 9;
}

bool cf_boom(void) {
    i32 cytlus_temp3;

    const i32 max = 2147483647;
    return (cytlus_temp3 = max, cytlus_checked_add_i32(cytlus_temp3, 1)) == 0;
}

bool cf_spin(bool flag) {
    while (1) {
        if (!(flag)) {
            break;
        }
    }
    return false;
}

i32 cf_dynamic(bool flag) {
    while (1) {
        if (!(flag)) {
            break;
        }
    }
    return cf_after();
}

i32 cf_toggle(bool flag) {
    bool active = flag;
    i32 n = 0;
    while (1) {
        if (!(active)) {
            break;
        }
        n = cf_step(n);
        active = false;
    }
    return n;
}

i32 cf_finite(void) {
    i32 cytlus_temp7;

    i32 n = 0;
    while (1) {
        if (!(cytlus_temp7 = cf_index(n), cf_less(cytlus_temp7, cf_limit()))) {
            break;
        }
        n = cf_step(n);
    }
    return n;
}

i32 cf_nested_loops(void) {
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp8;

    i32 outer = 0;
    i32 total = 0;
    while (1) {
        if (!(cytlus_temp8 = cf_index(outer), cf_less(cytlus_temp8, cf_right()))) {
            break;
        }
        i32 inner = 0;
        while (1) {
            if (!(cytlus_temp8 = cf_index(inner), cf_less(cytlus_temp8, cf_right()))) {
                break;
            }
            total = cf_step(total);
            inner = (cytlus_temp4 = inner, cytlus_checked_add_i32(cytlus_temp4, 1));
        }
        outer = (cytlus_temp5 = outer, cytlus_checked_add_i32(cytlus_temp5, 1));
    }
    return total;
}

bool cf_short_and(void) {
    i32 cytlus_temp9;

    return cf_no() && (cytlus_temp9 = cf_left(), cf_less(cytlus_temp9, cf_right()));
}

bool cf_short_or(void) {
    i32 cytlus_temp10;

    return cf_yes() || (cytlus_temp10 = cf_left(), cf_less(cytlus_temp10, cf_right()));
}

bool cf_short_nested(void) {
    i32 cytlus_temp11;

    return cf_yes() && (cf_no() || (cytlus_temp11 = cf_left(), cytlus_temp11 < cf_right()));
}

bool cf_short_traps(void) {
    return (cf_no() && cf_boom()) || (cf_yes() || cf_boom());
}

i32 cf_branch(i32 which) {
    i32 cytlus_temp12;

    if (cf_left() == which) {
        return cf_after();
    } else if (cytlus_temp12 = cf_left(), cf_less(cytlus_temp12, cf_right())) {
        return cytlus_temp12 = cf_left(), cf_pair(cytlus_temp12, cf_right());
    } else if (cf_boom()) {
        return 0;
    }
    return 0;
}

i32 cf_else(void) {
    i32 cytlus_temp13;

    if (cf_no() && (cytlus_temp13 = cf_left(), cf_less(cytlus_temp13, cf_right()))) {
        return cf_after();
    } else if (cf_no()) {
        return cf_after();
    } else {
        return cytlus_temp13 = cf_left(), cf_pair(cytlus_temp13, cf_right());
    }
}

i32 cf_recursive(i32 n) {
    i32 cytlus_temp6;
    i32 cytlus_temp14;

    if (n == 0) {
        return cf_left();
    }
    return cytlus_temp14 = cf_index(n), cf_pair(cytlus_temp14, cf_recursive((cytlus_temp6 = n, cytlus_checked_sub_i32(cytlus_temp6, 1))));
}

i32 cf_loop_trap(void) {
    while (1) {
        if (!(cf_boom() && cf_spin(true))) {
            break;
        }
        return cf_after();
    }
    return cf_after();
}

i32 cf_loop_spin(void) {
    while (1) {
        if (!(cf_spin(true) && cf_boom())) {
            break;
        }
        return cf_after();
    }
    return cf_after();
}

i32 cf_loop_short(void) {
    i32 cytlus_temp15;

    while (1) {
        if (!(cf_no() && (cytlus_temp15 = cf_left(), cf_less(cytlus_temp15, cf_right())))) {
            break;
        }
        return cf_after();
    }
    return 4;
}

static i32 cytlus_entry_body(void) {
    if (cf_dynamic(false) != 9) {
        return 1;
    }
    if (cf_toggle(false) != 0) {
        return 2;
    }
    if (cf_toggle(true) != 1) {
        return 3;
    }
    if (cf_finite() != 3) {
        return 4;
    }
    if (cf_nested_loops() != 4) {
        return 5;
    }
    if (cf_short_and()) {
        return 6;
    }
    if (!cf_short_or()) {
        return 7;
    }
    if (!cf_short_nested()) {
        return 8;
    }
    if (!cf_short_traps()) {
        return 9;
    }
    if (cf_branch(1) != 9) {
        return 10;
    }
    if (cf_branch(0) != 12) {
        return 11;
    }
    if (cf_else() != 12) {
        return 12;
    }
    if (cf_recursive(2) != 31) {
        return 13;
    }
    if (cf_loop_short() != 4) {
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
