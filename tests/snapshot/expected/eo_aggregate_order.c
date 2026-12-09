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
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Struct Definitions
typedef struct AggregatePair {
    i32 a;
    i32 b;
} AggregatePair;

typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

typedef struct AggregateBox {
    AggregatePair pair;
    cytlus_array_i32_2x2 rows;
    cytlus_array_i32_2 values;
} AggregateBox;

// Function Prototypes
i32 ag_first(void);
i32 ag_second(void);
i32 ag_index(void);
i32 ag_choose(i32 a, i32 b);
i32 ag_identity(i32 value);
cytlus_array_i32_2 ag_array(void);
i32 ag_take(AggregatePair pair, cytlus_array_i32_2 values);
AggregatePair ag_return(void);
i32 ag_reverse(void);
i32 ag_nested(void);
i32 ag_arguments(void);
i32 ag_copy(void);
i32 ag_scalar_projection(void);
i32 ag_array_projection(void);
i32 ag_nested_index(void);
i32 ag_boom(void);
i32 ag_spin(void);
i32 ag_trap_struct(void);
i32 ag_trap_array(void);
static i32 cytlus_entry_body(void);

i32 ag_first(void) {
    return 2;
}

i32 ag_second(void) {
    return 3;
}

i32 ag_index(void) {
    return 0;
}

i32 ag_choose(i32 a, i32 b) {
    return a;
}

i32 ag_identity(i32 value) {
    return value;
}

cytlus_array_i32_2 ag_array(void) {
    cytlus_array_i32_2 cytlus_temp0;

    return cytlus_temp0.cytlus_items[0] = 5, cytlus_temp0.cytlus_items[1] = 7, cytlus_temp0;
}

i32 ag_take(AggregatePair pair, cytlus_array_i32_2 values) {
    i32 cytlus_temp1;

    return cytlus_temp1 = pair.b, cytlus_checked_add_i32(cytlus_temp1, values.cytlus_items[1]);
}

AggregatePair ag_return(void) {
    AggregatePair cytlus_temp11;

    return cytlus_temp11.b = ag_first(), cytlus_temp11.a = ag_second(), cytlus_temp11;
}

i32 ag_reverse(void) {
    AggregatePair cytlus_temp12;

    const AggregatePair pair = (cytlus_temp12.b = ag_first(), cytlus_temp12.a = ag_second(), cytlus_temp12);
    if (pair.b != 2) {
        return 1;
    }
    if (pair.a != 3) {
        return 2;
    }
    return 0;
}

i32 ag_nested(void) {
    AggregateBox cytlus_temp13;
    cytlus_array_i32_2x2 cytlus_temp14;
    cytlus_array_i32_2 cytlus_temp15;
    cytlus_array_i32_2 cytlus_temp16;
    AggregatePair cytlus_temp17;

    const AggregateBox box = (cytlus_temp13.values = ag_array(), cytlus_temp13.rows = (cytlus_temp14.cytlus_items[0] = (cytlus_temp15.cytlus_items[0] = ag_first(), cytlus_temp15.cytlus_items[1] = ag_second(), cytlus_temp15), cytlus_temp14.cytlus_items[1] = (cytlus_temp16.cytlus_items[0] = ag_second(), cytlus_temp16.cytlus_items[1] = ag_first(), cytlus_temp16), cytlus_temp14), cytlus_temp13.pair = (cytlus_temp17.b = ag_first(), cytlus_temp17.a = ag_second(), cytlus_temp17), cytlus_temp13);
    if (box.values.cytlus_items[1] != 7) {
        return 1;
    }
    if (box.rows.cytlus_items[0].cytlus_items[1] != 3) {
        return 2;
    }
    if (box.rows.cytlus_items[1].cytlus_items[1] != 2) {
        return 3;
    }
    if (box.pair.a != 3) {
        return 4;
    }
    return 0;
}

i32 ag_arguments(void) {
    cytlus_array_i32_2 cytlus_temp2;
    AggregatePair cytlus_temp18;
    AggregatePair cytlus_temp19;

    return cytlus_temp18 = (cytlus_temp19.b = ag_first(), cytlus_temp19.a = ag_second(), cytlus_temp19), ag_take(cytlus_temp18, (cytlus_temp2.cytlus_items[0] = ag_second(), cytlus_temp2.cytlus_items[1] = ag_first(), cytlus_temp2));
}

i32 ag_copy(void) {
    cytlus_array_i32_2 cytlus_temp3;
    AggregatePair cytlus_temp20;

    AggregatePair pair = (AggregatePair){ .a = 2, .b = 3 };
    pair = (cytlus_temp20.b = ag_identity(pair.a), cytlus_temp20.a = ag_identity(pair.b), cytlus_temp20);
    if (pair.a != 3) {
        return 1;
    }
    if (pair.b != 2) {
        return 2;
    }
    cytlus_array_i32_2 array = { { 2, 3 } };
    cytlus_temp3.cytlus_items[0] = ag_identity(array.cytlus_items[1]), cytlus_temp3.cytlus_items[1] = ag_identity(array.cytlus_items[0]), array = cytlus_temp3;
    if (array.cytlus_items[0] != 3) {
        return 3;
    }
    if (array.cytlus_items[1] != 2) {
        return 4;
    }
    return 0;
}

i32 ag_scalar_projection(void) {
    AggregatePair cytlus_temp21;

    return cytlus_temp21.b = ag_first(), cytlus_temp21.a = ag_second(), cytlus_temp21.b;
}

i32 ag_array_projection(void) {
    AggregateBox cytlus_temp22;
    cytlus_array_i32_2 cytlus_temp23;
    AggregatePair cytlus_temp24;

    return cytlus_temp22.values = (cytlus_temp23.cytlus_items[0] = ag_first(), cytlus_temp23.cytlus_items[1] = ag_second(), cytlus_temp23), cytlus_temp22.pair = (cytlus_temp24.b = ag_second(), cytlus_temp24.a = ag_first(), cytlus_temp24), cytlus_temp22.rows.cytlus_items[0].cytlus_items[0] = 1, cytlus_temp22.rows.cytlus_items[0].cytlus_items[1] = 2, cytlus_temp22.rows.cytlus_items[1].cytlus_items[0] = 3, cytlus_temp22.rows.cytlus_items[1].cytlus_items[1] = 4, cytlus_temp22.values.cytlus_items[cytlus_index_i64(ag_index(), 2u)];
}

i32 ag_nested_index(void) {
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp6;
    i32 cytlus_temp7;
    cytlus_array_i32_2 cytlus_temp8;
    AggregateBox cytlus_temp25;
    AggregatePair cytlus_temp26;
    AggregatePair cytlus_temp27;
    i32 cytlus_temp28;

    return cytlus_temp25.values = ag_array(), cytlus_temp25.pair = (cytlus_temp26.b = ag_first(), cytlus_temp26.a = ag_second(), cytlus_temp26), cytlus_temp25.rows.cytlus_items[0].cytlus_items[0] = 2, cytlus_temp25.rows.cytlus_items[0].cytlus_items[1] = 3, cytlus_temp25.rows.cytlus_items[1].cytlus_items[0] = 4, cytlus_temp25.rows.cytlus_items[1].cytlus_items[1] = 5, cytlus_temp25.rows.cytlus_items[0].cytlus_items[cytlus_index_i64((cytlus_temp4 = (cytlus_temp5 = (cytlus_temp6 = (cytlus_temp27.b = ag_index(), cytlus_temp27.a = ag_first(), cytlus_temp27.b), cytlus_checked_add_i32(cytlus_temp6, (cytlus_temp28 = ag_index(), ag_choose(cytlus_temp28, ag_index())))), cytlus_checked_add_i32(cytlus_temp5, (cytlus_temp8 = ag_array(), cytlus_temp8.cytlus_items[cytlus_index_i64(ag_index(), 2u)]))), cytlus_checked_sub_i32(cytlus_temp4, (cytlus_temp7 = ag_first(), cytlus_checked_add_i32(cytlus_temp7, ag_second())))), 2u)];
}

i32 ag_boom(void) {
    i32 cytlus_temp9;

    const i32 maximum = 2147483647;
    return cytlus_temp9 = maximum, cytlus_checked_add_i32(cytlus_temp9, 1);
}

i32 ag_spin(void) {
    while (true) {
    }
    return 0;
}

i32 ag_trap_struct(void) {
    AggregatePair cytlus_temp29;

    return cytlus_temp29.b = ag_boom(), cytlus_temp29.a = ag_spin(), cytlus_temp29.b;
}

i32 ag_trap_array(void) {
    cytlus_array_i32_2 cytlus_temp30;

    const cytlus_array_i32_2 array = (cytlus_temp30.cytlus_items[0] = ag_boom(), cytlus_temp30.cytlus_items[1] = ag_spin(), cytlus_temp30);
    return array.cytlus_items[0];
}

static i32 cytlus_entry_body(void) {
    AggregatePair cytlus_temp10;

    if (ag_reverse() != 0) {
        return 1;
    }
    if (ag_nested() != 0) {
        return 2;
    }
    if (ag_arguments() != 4) {
        return 3;
    }
    if (ag_copy() != 0) {
        return 4;
    }
    if ((cytlus_temp10 = ag_return(), cytlus_temp10.a) != 3) {
        return 5;
    }
    if (ag_scalar_projection() != 2) {
        return 6;
    }
    if (ag_array_projection() != 2) {
        return 7;
    }
    if (ag_nested_index() != 2) {
        return 8;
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
