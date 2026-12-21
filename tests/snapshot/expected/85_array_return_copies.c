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
typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct Box {
    cytlus_array_i32_2 values;
} Box;

typedef struct Point {
    i32 x;
    i32 y;
} Point;

typedef struct Shelf {
    cytlus_array_i32_2 rows;
    i32 tag;
} Shelf;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

typedef struct cytlus_array_Point_2 {
    Point cytlus_items[2];
} cytlus_array_Point_2;

// Function Prototypes
static cytlus_array_i32_2 make(void);
static cytlus_array_i32_2 from_local(void);
static cytlus_array_i32_2 echo(cytlus_array_i32_2 a);
static cytlus_array_i32_2 from_field(Box b);
static cytlus_array_i32_2 from_row(cytlus_array_i32_2x2 m);
static cytlus_array_i32_2x2 grid(void);
static cytlus_array_Point_2 points(void);
static i32 sum(cytlus_array_i32_2 a);
static cytlus_array_i32_2 forward(void);
static i32 cytlus_entry_body(void);

static cytlus_array_i32_2 make(void) {
    cytlus_array_i32_2 cytlus_temp0;

    return cytlus_temp0.cytlus_items[0] = 1, cytlus_temp0.cytlus_items[1] = 2, cytlus_temp0;
}

static cytlus_array_i32_2 from_local(void) {
    cytlus_array_i32_2 a = { { 3, 4 } };
    const cytlus_array_i32_2 r = a;
    a.cytlus_items[0] = 0;
    return r;
}

static cytlus_array_i32_2 echo(cytlus_array_i32_2 a) {
    return a;
}

static cytlus_array_i32_2 from_field(Box b) {
    return b.values;
}

static cytlus_array_i32_2 from_row(cytlus_array_i32_2x2 m) {
    return m.cytlus_items[0];
}

static cytlus_array_i32_2x2 grid(void) {
    cytlus_array_i32_2x2 cytlus_temp1;

    return cytlus_temp1.cytlus_items[0].cytlus_items[0] = 10, cytlus_temp1.cytlus_items[0].cytlus_items[1] = 11, cytlus_temp1.cytlus_items[1].cytlus_items[0] = 12, cytlus_temp1.cytlus_items[1].cytlus_items[1] = 13, cytlus_temp1;
}

static cytlus_array_Point_2 points(void) {
    cytlus_array_Point_2 cytlus_temp2;

    return cytlus_temp2.cytlus_items[0] = (Point){ .x = 21, .y = 22 }, cytlus_temp2.cytlus_items[1] = (Point){ .x = 23, .y = 24 }, cytlus_temp2;
}

static i32 sum(cytlus_array_i32_2 a) {
    i32 cytlus_temp3;
    i32 cytlus_temp4;

    return cytlus_temp3 = (cytlus_temp4 = a.cytlus_items[0], cytlus_checked_mul_i32(cytlus_temp4, 10)), cytlus_checked_add_i32(cytlus_temp3, a.cytlus_items[1]);
}

static cytlus_array_i32_2 forward(void) {
    return make();
}

static i32 cytlus_entry_body(void) {
    cytlus_array_i32_2 cytlus_temp5;
    cytlus_array_i32_2 cytlus_temp6;
    cytlus_array_i32_2x2 cytlus_temp7;
    cytlus_array_i32_2x2 cytlus_temp8;
    cytlus_array_Point_2 cytlus_temp9;
    cytlus_array_Point_2 cytlus_temp10;

    cytlus_array_i32_2 src = { { 5, 6 } };
    const cytlus_array_i32_2 got = echo(src);
    src.cytlus_items[0] = 50;
    if (got.cytlus_items[0] != 5 || got.cytlus_items[1] != 6) {
        return 1;
    }
    src.cytlus_items[0] = 7;
    const cytlus_array_i32_2 again = echo(src);
    src.cytlus_items[1] = 60;
    if (again.cytlus_items[0] != 7 || again.cytlus_items[1] != 6) {
        return 2;
    }
    const cytlus_array_i32_2 lit = make();
    if (lit.cytlus_items[0] != 1 || lit.cytlus_items[1] != 2) {
        return 3;
    }
    const cytlus_array_i32_2 loc = from_local();
    if (loc.cytlus_items[0] != 3 || loc.cytlus_items[1] != 4) {
        return 4;
    }
    Box b = (Box){ .values = { { 8, 9 } } };
    cytlus_array_i32_2 from_f = from_field(b);
    b.values.cytlus_items[0] = 80;
    if (from_f.cytlus_items[0] != 8 || from_f.cytlus_items[1] != 9) {
        return 5;
    }
    from_f.cytlus_items[1] = 90;
    if (b.values.cytlus_items[1] != 9) {
        return 6;
    }
    cytlus_array_i32_2x2 m = { { { { 14, 15 } }, { { 16, 17 } } } };
    const cytlus_array_i32_2 row = from_row(m);
    m.cytlus_items[0].cytlus_items[0] = 140;
    if (row.cytlus_items[0] != 14 || row.cytlus_items[1] != 15) {
        return 7;
    }
    const cytlus_array_i32_2 typed = make();
    cytlus_array_i32_2 target = { { 0, 0 } };
    target = make();
    if (typed.cytlus_items[1] != 2 || target.cytlus_items[0] != 1 || target.cytlus_items[1] != 2) {
        return 8;
    }
    const cytlus_array_i32_2x2 nested = { { make(), { { 3, 4 } } } };
    if (nested.cytlus_items[0].cytlus_items[1] != 2 || nested.cytlus_items[1].cytlus_items[0] != 3) {
        return 9;
    }
    const Shelf shelf = (Shelf){ .rows = make(), .tag = 1 };
    if (shelf.rows.cytlus_items[1] != 2 || shelf.tag != 1) {
        return 10;
    }
    if (sum(make()) != 12) {
        return 11;
    }
    const cytlus_array_i32_2 fwd = forward();
    if (fwd.cytlus_items[0] != 1 || fwd.cytlus_items[1] != 2) {
        return 12;
    }
    if ((cytlus_temp5 = make(), cytlus_temp5.cytlus_items[0]) != 1 || (cytlus_temp6 = make(), cytlus_temp6.cytlus_items[1]) != 2) {
        return 13;
    }
    if ((cytlus_temp7 = grid(), cytlus_temp7.cytlus_items[1].cytlus_items[0]) != 12 || (cytlus_temp8 = grid(), cytlus_temp8.cytlus_items[0].cytlus_items[1]) != 11) {
        return 14;
    }
    if ((cytlus_temp9 = points(), cytlus_temp9.cytlus_items[0].x) != 21 || (cytlus_temp10 = points(), cytlus_temp10.cytlus_items[1].y) != 24) {
        return 15;
    }
    return 85;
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
