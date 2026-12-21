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

// Struct Definitions
typedef struct cytlus_array_i32_3 {
    i32 cytlus_items[3];
} cytlus_array_i32_3;

typedef struct Holder {
    cytlus_array_i32_3 values;
} Holder;

typedef struct Point {
    i32 x;
    i32 y;
} Point;

typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct Wrapper {
    cytlus_array_i32_2 pair;
} Wrapper;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

typedef struct cytlus_array_Point_2 {
    Point cytlus_items[2];
} cytlus_array_Point_2;

typedef struct cytlus_array_i32_2x3 {
    cytlus_array_i32_3 cytlus_items[2];
} cytlus_array_i32_2x3;

// Function Prototypes
static i32 sum3(cytlus_array_i32_3 a);
static i32 sum_row(cytlus_array_i32_2x2 m);
static i32 pair_value(cytlus_array_i32_2 p);
static i32 point_x(cytlus_array_Point_2 points);
static i32 bump_local(cytlus_array_i32_3 a);
static i32 both(cytlus_array_i32_3 left, cytlus_array_i32_3 right);
static i32 nested(cytlus_array_i32_2x2 m, Wrapper w);
static i32 relay(cytlus_array_i32_3 a, cytlus_array_i32_2x2 m);
static i32 copies(cytlus_array_i32_3 a, cytlus_array_i32_2x2 m);
static cytlus_array_i32_3 make(void);
static i32 cytlus_entry_body(void);

static i32 sum3(cytlus_array_i32_3 a) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;

    return cytlus_temp0 = (cytlus_temp1 = a.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp1, (cytlus_temp2 = a.cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp2, 10)))), cytlus_checked_add_i32(cytlus_temp0, (cytlus_temp3 = a.cytlus_items[2], cytlus_checked_mul_i32(cytlus_temp3, 100)));
}

static i32 sum_row(cytlus_array_i32_2x2 m) {
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp6;
    i32 cytlus_temp7;
    i32 cytlus_temp8;
    i32 cytlus_temp9;

    return cytlus_temp4 = (cytlus_temp5 = (cytlus_temp6 = m.cytlus_items[0].cytlus_items[0], cytlus_checked_add_i32(cytlus_temp6, (cytlus_temp7 = m.cytlus_items[0].cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp7, 10)))), cytlus_checked_add_i32(cytlus_temp5, (cytlus_temp8 = m.cytlus_items[1].cytlus_items[0], cytlus_checked_mul_i32(cytlus_temp8, 100)))), cytlus_checked_add_i32(cytlus_temp4, (cytlus_temp9 = m.cytlus_items[1].cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp9, 1000)));
}

static i32 pair_value(cytlus_array_i32_2 p) {
    i32 cytlus_temp10;
    i32 cytlus_temp11;

    return cytlus_temp10 = (cytlus_temp11 = p.cytlus_items[0], cytlus_checked_mul_i32(cytlus_temp11, 10)), cytlus_checked_add_i32(cytlus_temp10, p.cytlus_items[1]);
}

static i32 point_x(cytlus_array_Point_2 points) {
    return points.cytlus_items[1].x;
}

static i32 bump_local(cytlus_array_i32_3 a) {
    i32 cytlus_temp12;

    cytlus_array_i32_3 local = a;
    local.cytlus_items[0] = 99;
    return cytlus_temp12 = local.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp12, a.cytlus_items[0]);
}

static i32 both(cytlus_array_i32_3 left, cytlus_array_i32_3 right) {
    i32 cytlus_temp13;
    i32 cytlus_temp14;
    i32 cytlus_temp15;
    i32 cytlus_temp16;

    cytlus_array_i32_3 copy = left;
    copy.cytlus_items[0] = 50;
    return cytlus_temp13 = (cytlus_temp14 = (cytlus_temp15 = copy.cytlus_items[0], cytlus_checked_mul_i32(cytlus_temp15, 1000)), cytlus_checked_add_i32(cytlus_temp14, (cytlus_temp16 = right.cytlus_items[0], cytlus_checked_mul_i32(cytlus_temp16, 100)))), cytlus_checked_add_i32(cytlus_temp13, left.cytlus_items[0]);
}

static i32 nested(cytlus_array_i32_2x2 m, Wrapper w) {
    i32 cytlus_temp17;
    i32 cytlus_temp18;

    cytlus_array_i32_2 row = m.cytlus_items[1];
    row.cytlus_items[0] = 70;
    return cytlus_temp17 = (cytlus_temp18 = row.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp18, m.cytlus_items[1].cytlus_items[0])), cytlus_checked_add_i32(cytlus_temp17, w.pair.cytlus_items[1]);
}

static i32 relay(cytlus_array_i32_3 a, cytlus_array_i32_2x2 m) {
    i32 cytlus_temp19;
    i32 cytlus_temp20;

    return cytlus_temp19 = (cytlus_temp20 = sum3(a), cytlus_checked_mul_i32(cytlus_temp20, 10000)), cytlus_checked_add_i32(cytlus_temp19, pair_value(m.cytlus_items[1]));
}

static i32 copies(cytlus_array_i32_3 a, cytlus_array_i32_2x2 m) {
    i32 cytlus_temp21;
    i32 cytlus_temp22;
    i32 cytlus_temp23;
    i32 cytlus_temp24;
    i32 cytlus_temp25;
    i32 cytlus_temp26;
    i32 cytlus_temp27;
    i32 cytlus_temp28;
    i32 cytlus_temp29;
    i32 cytlus_temp30;
    i32 cytlus_temp31;
    i32 cytlus_temp32;
    i32 cytlus_temp33;
    i32 cytlus_temp34;
    i32 cytlus_temp35;
    i32 cytlus_temp36;
    i32 cytlus_temp37;
    i32 cytlus_temp38;
    i32 cytlus_temp39;
    i32 cytlus_temp40;
    i32 cytlus_temp41;
    i32 cytlus_temp42;
    i32 cytlus_temp43;
    i32 cytlus_temp44;
    i32 cytlus_temp45;
    i32 cytlus_temp46;
    i32 cytlus_temp47;
    i32 cytlus_temp48;
    i32 cytlus_temp49;
    i32 cytlus_temp50;
    i32 cytlus_temp51;
    i32 cytlus_temp52;
    i32 cytlus_temp53;
    i32 cytlus_temp54;
    i32 cytlus_temp55;
    i32 cytlus_temp56;
    i32 cytlus_temp57;
    i32 cytlus_temp58;
    i32 cytlus_temp59;
    i32 cytlus_temp60;

    cytlus_array_i32_3 typed = a;
    cytlus_array_i32_2 typed_row = m.cytlus_items[1];
    cytlus_array_i32_3 dst = { { 0, 0, 0 } };
    dst = a;
    cytlus_array_i32_2 dst_row = { { 0, 0 } };
    dst_row = m.cytlus_items[1];
    cytlus_array_i32_2x3 lit = { { a, a } };
    cytlus_array_i32_2x2 lit_rows = { { m.cytlus_items[1], m.cytlus_items[0] } };
    Holder h = (Holder){ .values = a };
    Wrapper w = (Wrapper){ .pair = m.cytlus_items[1] };
    typed.cytlus_items[1] = 50;
    typed_row.cytlus_items[0] = 40;
    dst.cytlus_items[0] = 90;
    dst_row.cytlus_items[1] = 80;
    lit.cytlus_items[0].cytlus_items[1] = 60;
    lit_rows.cytlus_items[1].cytlus_items[0] = 70;
    h.values.cytlus_items[2] = 30;
    w.pair.cytlus_items[0] = 20;
    if ((cytlus_temp21 = (cytlus_temp22 = typed.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp22, (cytlus_temp23 = typed.cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp23, 10)))), cytlus_checked_add_i32(cytlus_temp21, (cytlus_temp24 = typed.cytlus_items[2], cytlus_checked_mul_i32(cytlus_temp24, 100)))) != 801) {
        return 1;
    }
    if ((cytlus_temp25 = typed_row.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp25, (cytlus_temp26 = typed_row.cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp26, 10)))) != 80) {
        return 2;
    }
    if ((cytlus_temp27 = (cytlus_temp28 = dst.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp28, (cytlus_temp29 = dst.cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp29, 10)))), cytlus_checked_add_i32(cytlus_temp27, (cytlus_temp30 = dst.cytlus_items[2], cytlus_checked_mul_i32(cytlus_temp30, 100)))) != 410) {
        return 3;
    }
    if ((cytlus_temp31 = dst_row.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp31, (cytlus_temp32 = dst_row.cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp32, 10)))) != 803) {
        return 4;
    }
    if ((cytlus_temp33 = (cytlus_temp34 = lit.cytlus_items[0].cytlus_items[0], cytlus_checked_add_i32(cytlus_temp34, (cytlus_temp35 = lit.cytlus_items[0].cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp35, 10)))), cytlus_checked_add_i32(cytlus_temp33, (cytlus_temp36 = lit.cytlus_items[0].cytlus_items[2], cytlus_checked_mul_i32(cytlus_temp36, 100)))) != 901) {
        return 5;
    }
    if ((cytlus_temp37 = (cytlus_temp38 = lit.cytlus_items[1].cytlus_items[0], cytlus_checked_add_i32(cytlus_temp38, (cytlus_temp39 = lit.cytlus_items[1].cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp39, 10)))), cytlus_checked_add_i32(cytlus_temp37, (cytlus_temp40 = lit.cytlus_items[1].cytlus_items[2], cytlus_checked_mul_i32(cytlus_temp40, 100)))) != 321) {
        return 6;
    }
    if ((cytlus_temp41 = lit_rows.cytlus_items[0].cytlus_items[0], cytlus_checked_add_i32(cytlus_temp41, (cytlus_temp42 = lit_rows.cytlus_items[0].cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp42, 10)))) != 43) {
        return 7;
    }
    if ((cytlus_temp43 = lit_rows.cytlus_items[1].cytlus_items[0], cytlus_checked_add_i32(cytlus_temp43, (cytlus_temp44 = lit_rows.cytlus_items[1].cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp44, 10)))) != 90) {
        return 8;
    }
    if ((cytlus_temp45 = (cytlus_temp46 = h.values.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp46, (cytlus_temp47 = h.values.cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp47, 10)))), cytlus_checked_add_i32(cytlus_temp45, (cytlus_temp48 = h.values.cytlus_items[2], cytlus_checked_mul_i32(cytlus_temp48, 100)))) != 3021) {
        return 9;
    }
    if ((cytlus_temp49 = w.pair.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp49, (cytlus_temp50 = w.pair.cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp50, 10)))) != 60) {
        return 10;
    }
    if ((cytlus_temp51 = (cytlus_temp52 = a.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp52, (cytlus_temp53 = a.cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp53, 10)))), cytlus_checked_add_i32(cytlus_temp51, (cytlus_temp54 = a.cytlus_items[2], cytlus_checked_mul_i32(cytlus_temp54, 100)))) != 321) {
        return 11;
    }
    if ((cytlus_temp55 = (cytlus_temp56 = (cytlus_temp57 = m.cytlus_items[0].cytlus_items[0], cytlus_checked_add_i32(cytlus_temp57, (cytlus_temp58 = m.cytlus_items[0].cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp58, 10)))), cytlus_checked_add_i32(cytlus_temp56, (cytlus_temp59 = m.cytlus_items[1].cytlus_items[0], cytlus_checked_mul_i32(cytlus_temp59, 100)))), cytlus_checked_add_i32(cytlus_temp55, (cytlus_temp60 = m.cytlus_items[1].cytlus_items[1], cytlus_checked_mul_i32(cytlus_temp60, 1000)))) != 4321) {
        return 12;
    }
    return 0;
}

static cytlus_array_i32_3 make(void) {
    cytlus_array_i32_3 cytlus_temp61;

    return cytlus_temp61.cytlus_items[0] = 4, cytlus_temp61.cytlus_items[1] = 5, cytlus_temp61.cytlus_items[2] = 6, cytlus_temp61;
}

static i32 cytlus_entry_body(void) {
    cytlus_array_i32_3 cytlus_temp62;

    cytlus_array_i32_3 local = { { 1, 2, 3 } };
    if (sum3((cytlus_temp62.cytlus_items[0] = 1, cytlus_temp62.cytlus_items[1] = 2, cytlus_temp62.cytlus_items[2] = 3, cytlus_temp62)) != 321) {
        return 1;
    }
    if (sum3(local) != 321) {
        return 2;
    }
    const Holder holder = (Holder){ .values = { { 7, 8, 9 } } };
    if (sum3(holder.values) != 987) {
        return 3;
    }
    const cytlus_array_i32_2x2 matrix = { { { { 1, 2 } }, { { 3, 4 } } } };
    if (pair_value(matrix.cytlus_items[1]) != 34) {
        return 4;
    }
    if (sum_row(matrix) != 4321) {
        return 5;
    }
    if (sum3(make()) != 654) {
        return 6;
    }
    const cytlus_array_Point_2 points = { { (Point){ .x = 1, .y = 2 }, (Point){ .x = 3, .y = 4 } } };
    if (point_x(points) != 3) {
        return 7;
    }
    if (bump_local(local) != 100) {
        return 8;
    }
    if (local.cytlus_items[0] != 1) {
        return 9;
    }
    if (both(local, local) != 50101) {
        return 10;
    }
    if (local.cytlus_items[0] != 1 || local.cytlus_items[1] != 2 || local.cytlus_items[2] != 3) {
        return 11;
    }
    const Wrapper wrapper = (Wrapper){ .pair = { { 5, 6 } } };
    if (nested(matrix, wrapper) != 79) {
        return 12;
    }
    if (matrix.cytlus_items[1].cytlus_items[0] != 3 || wrapper.pair.cytlus_items[1] != 6) {
        return 13;
    }
    if (copies(local, matrix) != 0) {
        return 16;
    }
    if (local.cytlus_items[0] != 1 || local.cytlus_items[1] != 2 || local.cytlus_items[2] != 3 || matrix.cytlus_items[1].cytlus_items[0] != 3 || matrix.cytlus_items[1].cytlus_items[1] != 4) {
        return 17;
    }
    local.cytlus_items[1] = 20;
    if (sum3(local) != 501) {
        return 14;
    }
    if (relay(local, matrix) != 5010034) {
        return 15;
    }
    return 84;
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
