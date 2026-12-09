#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <limits.h>
#include <float.h>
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
static inline i32 cytlus_checked_shl_i32(i32 lhs, i32 rhs) {
    if (rhs < 0 || rhs >= 32) { cytlus_trap(); }
    u32 bits = (u32)((u64)lhs << rhs);
    if (bits <= (u32)INT32_MAX) { return (i32)bits; }
    return (i32)(bits - (u32)INT32_MAX - 1) + INT32_MIN;
}

// Float Helpers
static inline double cytlus_float_div_f64(double lhs, double rhs) {
    if (rhs == 0.0) { cytlus_trap(); }
    volatile double result = lhs / rhs;
    return result;
}

// Bitwise Helpers
static inline i32 cytlus_bitwise_or_i32(i32 cytlus_bitwise_value, i32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u32)INT32_MAX) { return (i32)cytlus_bitwise_bits; }
    return (i32)(cytlus_bitwise_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}

// Struct Definitions
typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct ReadCell {
    cytlus_array_i32_2 values;
} ReadCell;

typedef struct cytlus_array_ReadCell_2 {
    ReadCell cytlus_items[2];
} cytlus_array_ReadCell_2;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

typedef struct ReadBox {
    cytlus_array_ReadCell_2 cells;
    cytlus_array_i32_2x2 grid;
    i32 scalar;
} ReadBox;

typedef struct cytlus_array_f64_2 {
    f64 cytlus_items[2];
} cytlus_array_f64_2;

typedef struct cytlus_array_f64_2x2 {
    cytlus_array_f64_2 cytlus_items[2];
} cytlus_array_f64_2x2;

// Function Prototypes
i32 rd_first(void);
i32 rd_second(void);
i32 rd_value(void);
i32 rd_choose(i32 a, i32 b);
ReadBox rd_make(i32 a, i32 b);
i32 rd_binding(void);
i32 rd_mixed(void);
i32 rd_call(void);
i32 rd_member(void);
i32 rd_literal(void);
i32 rd_literal_member(void);
i32 rd_nested(void);
i32 rd_index_literal(void);
i32 rd_tail_nested(void);
i32 rd_ordered_member(void);
bool rd_short_and(bool flag);
bool rd_short_or(bool flag);
cytlus_array_i32_2 rd_array_return(void);
i32 rd_contexts(bool flag);
i32 rd_numeric(void);
f64 rd_float(void);
i32 rd_assignment_index(void);
i32 rd_scalar_assignment_index(void);
i32 rd_boom(void);
i32 rd_spin(void);
i32 rd_trap(void);
i32 rd_call_trap(void);
i32 rd_spin_first(void);
static i32 cytlus_entry_body(void);

i32 rd_first(void) {
    return 0;
}

i32 rd_second(void) {
    return 1;
}

i32 rd_value(void) {
    return 7;
}

i32 rd_choose(i32 a, i32 b) {
    return a;
}

ReadBox rd_make(i32 a, i32 b) {
    return (ReadBox){ .cells = { { (ReadCell){ .values = { { 2, 3 } } }, (ReadCell){ .values = { { 4, 5 } } } } }, .grid = { { { { 0, 1 } }, { { 2, 3 } } } }, .scalar = b };
}

i32 rd_binding(void) {
    u64 cytlus_temp16;

    const cytlus_array_i32_2x2 grid = { { { { 2, 3 } }, { { 4, 5 } } } };
    return cytlus_temp16 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp16].cytlus_items[cytlus_index_i64(rd_second(), 2u)];
}

i32 rd_mixed(void) {
    u64 cytlus_temp17;

    const ReadBox box = rd_make(0, 1);
    return cytlus_temp17 = cytlus_index_i64(rd_first(), 2u), box.cells.cytlus_items[cytlus_temp17].values.cytlus_items[cytlus_index_i64(rd_second(), 2u)];
}

i32 rd_call(void) {
    ReadBox cytlus_temp0;
    u64 cytlus_temp18;
    i32 cytlus_temp19;

    return cytlus_temp0 = (cytlus_temp19 = rd_first(), rd_make(cytlus_temp19, rd_second())), cytlus_temp18 = cytlus_index_i64(rd_first(), 2u), cytlus_temp0.cells.cytlus_items[cytlus_temp18].values.cytlus_items[cytlus_index_i64(rd_second(), 2u)];
}

i32 rd_member(void) {
    ReadBox cytlus_temp1;
    i32 cytlus_temp20;

    return cytlus_temp1 = (cytlus_temp20 = rd_first(), rd_make(cytlus_temp20, rd_second())), cytlus_temp1.scalar;
}

i32 rd_literal(void) {
    u64 cytlus_temp21;
    ReadBox cytlus_temp22;
    cytlus_array_i32_2 cytlus_temp23;

    return cytlus_temp22.scalar = rd_value(), cytlus_temp22.grid.cytlus_items[0] = (cytlus_temp23.cytlus_items[0] = rd_first(), cytlus_temp23.cytlus_items[1] = rd_second(), cytlus_temp23), cytlus_temp22.grid.cytlus_items[1].cytlus_items[0] = 2, cytlus_temp22.grid.cytlus_items[1].cytlus_items[1] = 3, cytlus_temp22.cells.cytlus_items[0] = (ReadCell){ .values = { { 2, 3 } } }, cytlus_temp22.cells.cytlus_items[1] = (ReadCell){ .values = { { 4, 5 } } }, cytlus_temp21 = cytlus_index_i64(rd_first(), 2u), cytlus_temp22.cells.cytlus_items[cytlus_temp21].values.cytlus_items[cytlus_index_i64(rd_second(), 2u)];
}

i32 rd_literal_member(void) {
    cytlus_array_i32_2 cytlus_temp24;

    return (ReadCell){ .values = (cytlus_temp24.cytlus_items[0] = rd_first(), cytlus_temp24.cytlus_items[1] = rd_second(), cytlus_temp24) }.values.cytlus_items[1];
}

i32 rd_nested(void) {
    ReadBox cytlus_temp2;
    ReadBox cytlus_temp3;
    u64 cytlus_temp25;
    i32 cytlus_temp26;
    u64 cytlus_temp27;
    i32 cytlus_temp28;
    i32 cytlus_temp29;

    return cytlus_temp2 = (cytlus_temp26 = rd_first(), rd_make(cytlus_temp26, rd_second())), cytlus_temp25 = cytlus_index_i64((cytlus_temp3 = (cytlus_temp28 = rd_first(), rd_make(cytlus_temp28, rd_second())), cytlus_temp27 = cytlus_index_i64(rd_first(), 2u), cytlus_temp3.grid.cytlus_items[cytlus_temp27].cytlus_items[cytlus_index_i64(rd_second(), 2u)]), 2u), cytlus_temp2.grid.cytlus_items[cytlus_temp25].cytlus_items[cytlus_index_i64((cytlus_temp29 = rd_first(), rd_choose(cytlus_temp29, rd_second())), 2u)];
}

i32 rd_index_literal(void) {
    ReadBox cytlus_temp4;
    u64 cytlus_temp30;
    ReadCell cytlus_temp31;
    cytlus_array_i32_2 cytlus_temp32;

    return cytlus_temp4 = rd_make(0, 1), cytlus_temp30 = cytlus_index_i64((cytlus_temp31.values = (cytlus_temp32.cytlus_items[0] = rd_first(), cytlus_temp32.cytlus_items[1] = rd_second(), cytlus_temp32), cytlus_temp31.values.cytlus_items[cytlus_index_i64(rd_first(), 2u)]), 2u), cytlus_temp4.grid.cytlus_items[cytlus_temp30].cytlus_items[cytlus_index_i64(rd_second(), 2u)];
}

i32 rd_tail_nested(void) {
    ReadBox cytlus_temp5;
    u64 cytlus_temp33;
    u64 cytlus_temp34;
    i32 cytlus_temp35;

    const cytlus_array_i32_2x2 grid = { { { { 2, 3 } }, { { 4, 5 } } } };
    return cytlus_temp33 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp33].cytlus_items[cytlus_index_i64((cytlus_temp5 = (cytlus_temp35 = rd_first(), rd_make(cytlus_temp35, rd_second())), cytlus_temp34 = cytlus_index_i64(rd_first(), 2u), cytlus_temp5.grid.cytlus_items[cytlus_temp34].cytlus_items[cytlus_index_i64(rd_second(), 2u)]), 2u)];
}

i32 rd_ordered_member(void) {
    ReadBox cytlus_temp36;
    cytlus_array_i32_2 cytlus_temp37;

    return cytlus_temp36.scalar = rd_value(), cytlus_temp36.grid.cytlus_items[0] = (cytlus_temp37.cytlus_items[0] = rd_first(), cytlus_temp37.cytlus_items[1] = rd_second(), cytlus_temp37), cytlus_temp36.grid.cytlus_items[1].cytlus_items[0] = 2, cytlus_temp36.grid.cytlus_items[1].cytlus_items[1] = 3, cytlus_temp36.cells.cytlus_items[0] = (ReadCell){ .values = { { 2, 3 } } }, cytlus_temp36.cells.cytlus_items[1] = (ReadCell){ .values = { { 4, 5 } } }, cytlus_temp36.scalar;
}

bool rd_short_and(bool flag) {
    u64 cytlus_temp38;

    const cytlus_array_i32_2x2 grid = { { { { 0, 1 } }, { { 2, 3 } } } };
    return flag && (cytlus_temp38 = cytlus_index_i64(rd_boom(), 2u), grid.cytlus_items[cytlus_temp38].cytlus_items[cytlus_index_i64(rd_spin(), 2u)]) == 0;
}

bool rd_short_or(bool flag) {
    u64 cytlus_temp39;

    const cytlus_array_i32_2x2 grid = { { { { 0, 1 } }, { { 2, 3 } } } };
    return flag || (cytlus_temp39 = cytlus_index_i64(rd_boom(), 2u), grid.cytlus_items[cytlus_temp39].cytlus_items[cytlus_index_i64(rd_spin(), 2u)]) == 0;
}

cytlus_array_i32_2 rd_array_return(void) {
    ReadBox cytlus_temp6;
    i32 cytlus_temp40;

    return cytlus_temp6 = (cytlus_temp40 = rd_first(), rd_make(cytlus_temp40, rd_second())), cytlus_temp6.grid.cytlus_items[cytlus_index_i64(rd_first(), 2u)];
}

i32 rd_contexts(bool flag) {
    i32 cytlus_temp7;
    u64 cytlus_temp41;
    i32 cytlus_temp42;

    const cytlus_array_i32_2x2 grid = { { { { 2, 3 } }, { { 4, 5 } } } };
    const i32 value = (cytlus_temp41 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp41].cytlus_items[cytlus_index_i64(rd_second(), 2u)]);
    cytlus_temp41 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp41].cytlus_items[cytlus_index_i64(rd_second(), 2u)];
    if (flag && (cytlus_temp42 = (cytlus_temp41 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp41].cytlus_items[cytlus_index_i64(rd_second(), 2u)]), cytlus_temp42 == rd_value())) {
        return 9;
    }
    if (flag || (cytlus_temp42 = (cytlus_temp41 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp41].cytlus_items[cytlus_index_i64(rd_second(), 2u)]), cytlus_temp42 < rd_value())) {
        return cytlus_temp7 = value, cytlus_checked_add_i32(cytlus_temp7, (cytlus_temp41 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp41].cytlus_items[cytlus_index_i64(rd_second(), 2u)]));
    }
    return 10;
}

i32 rd_numeric(void) {
    i32 cytlus_temp8;
    i32 cytlus_temp9;
    u64 cytlus_temp43;
    u64 cytlus_temp44;

    const cytlus_array_i32_2x2 grid = { { { { 2, 3 } }, { { 4, 5 } } } };
    return cytlus_temp8 = (cytlus_temp9 = (cytlus_temp43 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp43].cytlus_items[cytlus_index_i64(rd_second(), 2u)]), cytlus_checked_shl_i32(cytlus_temp9, 1)), cytlus_bitwise_or_i32(cytlus_temp8, (cytlus_temp44 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp44].cytlus_items[cytlus_index_i64(rd_second(), 2u)]));
}

f64 rd_float(void) {
    f64 cytlus_temp10;
    u64 cytlus_temp45;
    u64 cytlus_temp46;

    const cytlus_array_f64_2x2 grid = { { { { 0x10000000000000p-51, 0x18000000000000p-51 } }, { { 0x10000000000000p-50, 0x14000000000000p-50 } } } };
    return cytlus_temp10 = (cytlus_temp45 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp45].cytlus_items[cytlus_index_i64(rd_second(), 2u)]), cytlus_float_div_f64(cytlus_temp10, (cytlus_temp46 = cytlus_index_i64(rd_second(), 2u), grid.cytlus_items[cytlus_temp46].cytlus_items[cytlus_index_i64(rd_first(), 2u)]));
}

i32 rd_assignment_index(void) {
    cytlus_array_i32_2 *cytlus_temp11;
    cytlus_array_i32_2 cytlus_temp12;
    u64 cytlus_temp47;

    const cytlus_array_i32_2x2 grid = { { { { 0, 1 } }, { { 1, 0 } } } };
    cytlus_array_i32_2x2 target = { { { { 2, 3 } }, { { 4, 5 } } } };
    cytlus_temp11 = &target.cytlus_items[cytlus_index_i64((cytlus_temp47 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp47].cytlus_items[cytlus_index_i64(rd_second(), 2u)]), 2u)], cytlus_temp12.cytlus_items[0] = 6, cytlus_temp12.cytlus_items[1] = 7, (*cytlus_temp11) = cytlus_temp12;
    return target.cytlus_items[1].cytlus_items[0];
}

i32 rd_scalar_assignment_index(void) {
    i32 *cytlus_temp48;
    u64 cytlus_temp49;

    const cytlus_array_i32_2x2 grid = { { { { 0, 1 } }, { { 1, 0 } } } };
    cytlus_array_i32_2 target = { { 2, 3 } };
    cytlus_temp48 = &target.cytlus_items[cytlus_index_i64((cytlus_temp49 = cytlus_index_i64(rd_first(), 2u), grid.cytlus_items[cytlus_temp49].cytlus_items[cytlus_index_i64(rd_second(), 2u)]), 2u)], (*cytlus_temp48) = 6;
    return target.cytlus_items[1];
}

i32 rd_boom(void) {
    i32 cytlus_temp13;

    const i32 maximum = 2147483647;
    return cytlus_temp13 = maximum, cytlus_checked_add_i32(cytlus_temp13, 1);
}

i32 rd_spin(void) {
    while (true) {
    }
    return 0;
}

i32 rd_trap(void) {
    u64 cytlus_temp50;

    const cytlus_array_i32_2x2 grid = { { { { 0, 1 } }, { { 2, 3 } } } };
    return cytlus_temp50 = cytlus_index_i64(rd_boom(), 2u), grid.cytlus_items[cytlus_temp50].cytlus_items[cytlus_index_i64(rd_spin(), 2u)];
}

i32 rd_call_trap(void) {
    ReadBox cytlus_temp14;
    u64 cytlus_temp51;

    return cytlus_temp14 = rd_make(0, 1), cytlus_temp51 = cytlus_index_i64(rd_boom(), 2u), cytlus_temp14.grid.cytlus_items[cytlus_temp51].cytlus_items[cytlus_index_i64(rd_spin(), 2u)];
}

i32 rd_spin_first(void) {
    u64 cytlus_temp52;

    const cytlus_array_i32_2x2 grid = { { { { 0, 1 } }, { { 2, 3 } } } };
    return cytlus_temp52 = cytlus_index_i64(rd_spin(), 2u), grid.cytlus_items[cytlus_temp52].cytlus_items[cytlus_index_i64(rd_boom(), 2u)];
}

static i32 cytlus_entry_body(void) {
    cytlus_array_i32_2 cytlus_temp15;

    if (rd_binding() != 3) {
        return 1;
    }
    if (rd_mixed() != 3) {
        return 2;
    }
    if (rd_call() != 3) {
        return 3;
    }
    if (rd_member() != 1) {
        return 4;
    }
    if (rd_literal() != 3) {
        return 5;
    }
    if (rd_literal_member() != 1) {
        return 6;
    }
    if (rd_nested() != 2) {
        return 7;
    }
    if (rd_index_literal() != 1) {
        return 8;
    }
    if ((cytlus_temp15 = rd_array_return(), cytlus_temp15.cytlus_items[1]) != 1) {
        return 9;
    }
    if (rd_contexts(false) != 6) {
        return 10;
    }
    if (rd_contexts(true) != 6) {
        return 11;
    }
    if (rd_numeric() != 7) {
        return 12;
    }
    if (rd_float() != 0x18000000000000p-53) {
        return 13;
    }
    if (rd_assignment_index() != 6) {
        return 14;
    }
    if (rd_scalar_assignment_index() != 6) {
        return 15;
    }
    if (rd_tail_nested() != 3) {
        return 16;
    }
    if (rd_ordered_member() != 7) {
        return 17;
    }
    if (rd_short_and(false)) {
        return 18;
    }
    if (!rd_short_or(true)) {
        return 19;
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
