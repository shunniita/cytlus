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
typedef struct PlacePair {
    i32 a;
    i32 b;
} PlacePair;

typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct PlaceCell {
    cytlus_array_i32_2 values;
} PlaceCell;

typedef struct cytlus_array_PlaceCell_2 {
    PlaceCell cytlus_items[2];
} cytlus_array_PlaceCell_2;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

typedef struct PlaceBox {
    cytlus_array_PlaceCell_2 cells;
    cytlus_array_i32_2x2 grid;
} PlaceBox;

typedef struct cytlus_array_PlacePair_2 {
    PlacePair cytlus_items[2];
} cytlus_array_PlacePair_2;

typedef struct cytlus_array_PlacePair_1 {
    PlacePair cytlus_items[1];
} cytlus_array_PlacePair_1;

// Function Prototypes
i32 pl_first(void);
i32 pl_second(void);
i32 pl_value(void);
i32 pl_choose(i32 a, i32 b);
PlacePair pl_pair(void);
PlaceBox pl_make(i32 a, i32 b);
i32 pl_scalar(void);
i32 pl_grid(void);
i32 pl_mixed(void);
i32 pl_struct(void);
i32 pl_struct_swap(void);
i32 pl_array_swap(void);
i32 pl_nested(void);
i32 pl_array_nested(void);
i32 pl_stable(void);
i32 pl_boom(void);
i32 pl_spin(void);
i32 pl_trap(void);
i32 pl_outer_trap(void);
i32 pl_rhs_trap(void);
i32 pl_spin_first(void);
static i32 cytlus_entry_body(void);

i32 pl_first(void) {
    return 0;
}

i32 pl_second(void) {
    return 1;
}

i32 pl_value(void) {
    return 7;
}

i32 pl_choose(i32 a, i32 b) {
    return a;
}

PlacePair pl_pair(void) {
    return (PlacePair){ .a = 6, .b = 7 };
}

PlaceBox pl_make(i32 a, i32 b) {
    return (PlaceBox){ .cells = { { (PlaceCell){ .values = { { 2, 3 } } }, (PlaceCell){ .values = { { 4, 5 } } } } }, .grid = { { { { 0, 1 } }, { { 1, 0 } } } } };
}

i32 pl_scalar(void) {
    i32 *cytlus_temp12;

    cytlus_array_i32_2 target = { { 2, 3 } };
    cytlus_temp12 = &target.cytlus_items[cytlus_index_i64(pl_first(), 2u)], (*cytlus_temp12) = pl_value();
    return target.cytlus_items[0];
}

i32 pl_grid(void) {
    i32 *cytlus_temp13;
    cytlus_array_i32_2 *cytlus_temp14;

    cytlus_array_i32_2x2 target = { { { { 2, 3 } }, { { 4, 5 } } } };
    cytlus_temp14 = &target.cytlus_items[cytlus_index_i64(pl_first(), 2u)], cytlus_temp13 = &(*cytlus_temp14).cytlus_items[cytlus_index_i64(pl_second(), 2u)], (*cytlus_temp13) = pl_value();
    return target.cytlus_items[0].cytlus_items[1];
}

i32 pl_mixed(void) {
    i32 *cytlus_temp15;
    PlaceCell *cytlus_temp16;

    PlaceBox target = pl_make(0, 1);
    cytlus_temp16 = &target.cells.cytlus_items[cytlus_index_i64(pl_first(), 2u)], cytlus_temp15 = &(*cytlus_temp16).values.cytlus_items[cytlus_index_i64(pl_second(), 2u)], (*cytlus_temp15) = pl_value();
    return target.cells.cytlus_items[0].values.cytlus_items[1];
}

i32 pl_struct(void) {
    PlacePair *cytlus_temp17;

    cytlus_array_PlacePair_2 target = { { (PlacePair){ .a = 2, .b = 3 }, (PlacePair){ .a = 4, .b = 5 } } };
    cytlus_temp17 = &target.cytlus_items[cytlus_index_i64(pl_first(), 2u)], (*cytlus_temp17) = pl_pair();
    const PlacePair copy = target.cytlus_items[0];
    target.cytlus_items[0].a = 9;
    return copy.a;
}

i32 pl_struct_swap(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    PlacePair *cytlus_temp18;
    PlacePair cytlus_temp19;

    cytlus_array_PlacePair_1 target = { { (PlacePair){ .a = 2, .b = 3 } } };
    cytlus_temp18 = &target.cytlus_items[cytlus_index_i64(pl_first(), 1u)], (*cytlus_temp18) = (cytlus_temp19.b = pl_choose(target.cytlus_items[0].a, pl_value()), cytlus_temp19.a = pl_choose(target.cytlus_items[0].b, pl_value()), cytlus_temp19);
    return cytlus_temp0 = (cytlus_temp1 = target.cytlus_items[0].a, cytlus_checked_mul_i32(cytlus_temp1, 10)), cytlus_checked_add_i32(cytlus_temp0, target.cytlus_items[0].b);
}

i32 pl_array_swap(void) {
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    cytlus_array_i32_2 *cytlus_temp4;
    cytlus_array_i32_2 cytlus_temp5;

    cytlus_array_i32_2x2 target = { { { { 2, 3 } }, { { 4, 5 } } } };
    cytlus_temp4 = &target.cytlus_items[cytlus_index_i64(pl_first(), 2u)], cytlus_temp5.cytlus_items[0] = pl_choose(target.cytlus_items[0].cytlus_items[1], pl_value()), cytlus_temp5.cytlus_items[1] = pl_choose(target.cytlus_items[0].cytlus_items[0], pl_value()), (*cytlus_temp4) = cytlus_temp5;
    cytlus_temp4 = &target.cytlus_items[cytlus_index_i64(pl_second(), 2u)], (*cytlus_temp4) = target.cytlus_items[0];
    cytlus_temp4 = &target.cytlus_items[cytlus_index_i64(pl_first(), 2u)], (*cytlus_temp4) = target.cytlus_items[0];
    return cytlus_temp2 = (cytlus_temp3 = target.cytlus_items[1].cytlus_items[0], cytlus_checked_mul_i32(cytlus_temp3, 10)), cytlus_checked_add_i32(cytlus_temp2, target.cytlus_items[1].cytlus_items[1]);
}

i32 pl_nested(void) {
    PlaceBox cytlus_temp6;
    i32 *cytlus_temp20;
    cytlus_array_i32_2 *cytlus_temp21;
    u64 cytlus_temp22;
    i32 cytlus_temp23;
    PlaceCell cytlus_temp24;
    cytlus_array_i32_2 cytlus_temp25;
    i32 cytlus_temp26;

    cytlus_array_i32_2x2 target = { { { { 2, 3 } }, { { 4, 5 } } } };
    cytlus_temp21 = &target.cytlus_items[cytlus_index_i64((cytlus_temp6 = (cytlus_temp23 = pl_first(), pl_make(cytlus_temp23, pl_second())), cytlus_temp22 = cytlus_index_i64(pl_first(), 2u), cytlus_temp6.grid.cytlus_items[cytlus_temp22].cytlus_items[cytlus_index_i64(pl_second(), 2u)]), 2u)], cytlus_temp20 = &(*cytlus_temp21).cytlus_items[cytlus_index_i64((cytlus_temp24.values = (cytlus_temp25.cytlus_items[0] = pl_first(), cytlus_temp25.cytlus_items[1] = pl_second(), cytlus_temp25), cytlus_temp24.values.cytlus_items[cytlus_index_i64(pl_second(), 2u)]), 2u)], (*cytlus_temp20) = (cytlus_temp26 = pl_value(), pl_choose(cytlus_temp26, pl_second()));
    return target.cytlus_items[1].cytlus_items[1];
}

i32 pl_array_nested(void) {
    cytlus_array_i32_2 *cytlus_temp7;
    PlaceBox cytlus_temp8;
    cytlus_array_i32_2 cytlus_temp9;
    u64 cytlus_temp27;
    i32 cytlus_temp28;
    i32 cytlus_temp29;

    cytlus_array_i32_2x2 target = { { { { 2, 3 } }, { { 4, 5 } } } };
    cytlus_temp7 = &target.cytlus_items[cytlus_index_i64((cytlus_temp8 = (cytlus_temp28 = pl_first(), pl_make(cytlus_temp28, pl_second())), cytlus_temp27 = cytlus_index_i64(pl_first(), 2u), cytlus_temp8.grid.cytlus_items[cytlus_temp27].cytlus_items[cytlus_index_i64(pl_second(), 2u)]), 2u)], cytlus_temp9.cytlus_items[0] = pl_value(), cytlus_temp9.cytlus_items[1] = (cytlus_temp29 = pl_first(), pl_choose(cytlus_temp29, pl_second())), (*cytlus_temp7) = cytlus_temp9;
    return target.cytlus_items[1].cytlus_items[0];
}

i32 pl_stable(void) {
    i32 cytlus_temp10;
    cytlus_array_i32_2 *cytlus_temp30;
    i32 *cytlus_temp31;

    cytlus_array_i32_2x2 target = { { { { 2, 3 } }, { { 4, 5 } } } };
    target.cytlus_items[0].cytlus_items[1] = pl_value();
    cytlus_temp30 = &target.cytlus_items[cytlus_index_i64(pl_first(), 2u)], (*cytlus_temp30).cytlus_items[0] = 8;
    cytlus_temp30 = &target.cytlus_items[cytlus_index_i64(pl_first(), 2u)], cytlus_temp31 = &(*cytlus_temp30).cytlus_items[cytlus_index_i64(pl_second(), 2u)], (*cytlus_temp31) = 9;
    return cytlus_temp10 = target.cytlus_items[0].cytlus_items[0], cytlus_checked_add_i32(cytlus_temp10, target.cytlus_items[0].cytlus_items[1]);
}

i32 pl_boom(void) {
    i32 cytlus_temp11;

    const i32 maximum = 2147483647;
    return cytlus_temp11 = maximum, cytlus_checked_add_i32(cytlus_temp11, 1);
}

i32 pl_spin(void) {
    while (true) {
    }
    return 0;
}

i32 pl_trap(void) {
    i32 *cytlus_temp32;

    cytlus_array_i32_2 target = { { 2, 3 } };
    cytlus_temp32 = &target.cytlus_items[cytlus_index_i64(pl_boom(), 2u)], (*cytlus_temp32) = pl_spin();
    return 0;
}

i32 pl_outer_trap(void) {
    i32 *cytlus_temp33;
    cytlus_array_i32_2 *cytlus_temp34;

    cytlus_array_i32_2x2 target = { { { { 2, 3 } }, { { 4, 5 } } } };
    cytlus_temp34 = &target.cytlus_items[cytlus_index_i64(pl_boom(), 2u)], cytlus_temp33 = &(*cytlus_temp34).cytlus_items[cytlus_index_i64(pl_spin(), 2u)], (*cytlus_temp33) = pl_value();
    return 0;
}

i32 pl_rhs_trap(void) {
    i32 *cytlus_temp35;

    cytlus_array_i32_2 target = { { 2, 3 } };
    cytlus_temp35 = &target.cytlus_items[cytlus_index_i64(pl_first(), 2u)], (*cytlus_temp35) = pl_boom();
    return 0;
}

i32 pl_spin_first(void) {
    i32 *cytlus_temp36;

    cytlus_array_i32_2 target = { { 2, 3 } };
    cytlus_temp36 = &target.cytlus_items[cytlus_index_i64(pl_spin(), 2u)], (*cytlus_temp36) = pl_boom();
    return 0;
}

static i32 cytlus_entry_body(void) {
    if (pl_scalar() != 7) {
        return 1;
    }
    if (pl_grid() != 7) {
        return 2;
    }
    if (pl_mixed() != 7) {
        return 3;
    }
    if (pl_struct() != 6) {
        return 4;
    }
    if (pl_struct_swap() != 32) {
        return 5;
    }
    if (pl_array_swap() != 32) {
        return 6;
    }
    if (pl_nested() != 7) {
        return 7;
    }
    if (pl_array_nested() != 7) {
        return 8;
    }
    if (pl_stable() != 17) {
        return 9;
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
