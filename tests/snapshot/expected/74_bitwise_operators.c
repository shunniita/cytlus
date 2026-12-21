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
static inline i32 cytlus_checked_shl_i32(i32 lhs, i32 rhs) {
    if (rhs < 0 || rhs >= 32) { cytlus_trap(); }
    u32 bits = (u32)((u64)lhs << rhs);
    if (bits <= (u32)INT32_MAX) { return (i32)bits; }
    return (i32)(bits - (u32)INT32_MAX - 1) + INT32_MIN;
}

// Bitwise Helpers
static inline i8 cytlus_bitwise_and_i8(i8 cytlus_bitwise_value, i8 cytlus_bitwise_rhs) {
    u8 cytlus_bitwise_bits = (u8)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u8)INT8_MAX) { return (i8)cytlus_bitwise_bits; }
    return (i8)(cytlus_bitwise_bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline i16 cytlus_bitwise_and_i16(i16 cytlus_bitwise_value, i16 cytlus_bitwise_rhs) {
    u16 cytlus_bitwise_bits = (u16)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u16)INT16_MAX) { return (i16)cytlus_bitwise_bits; }
    return (i16)(cytlus_bitwise_bits - (u16)INT16_MAX - 1) + INT16_MIN;
}
static inline i32 cytlus_bitwise_and_i32(i32 cytlus_bitwise_value, i32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u32)INT32_MAX) { return (i32)cytlus_bitwise_bits; }
    return (i32)(cytlus_bitwise_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i64 cytlus_bitwise_and_i64(i64 cytlus_bitwise_value, i64 cytlus_bitwise_rhs) {
    u64 cytlus_bitwise_bits = (u64)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u64)INT64_MAX) { return (i64)cytlus_bitwise_bits; }
    return (i64)(cytlus_bitwise_bits - (u64)INT64_MAX - 1) + INT64_MIN;
}
static inline u8 cytlus_bitwise_and_u8(u8 cytlus_bitwise_value, u8 cytlus_bitwise_rhs) {
    u8 cytlus_bitwise_bits = (u8)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u16 cytlus_bitwise_and_u16(u16 cytlus_bitwise_value, u16 cytlus_bitwise_rhs) {
    u16 cytlus_bitwise_bits = (u16)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u32 cytlus_bitwise_and_u32(u32 cytlus_bitwise_value, u32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u64 cytlus_bitwise_and_u64(u64 cytlus_bitwise_value, u64 cytlus_bitwise_rhs) {
    u64 cytlus_bitwise_bits = (u64)((u64)cytlus_bitwise_value & (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline i8 cytlus_bitwise_or_i8(i8 cytlus_bitwise_value, i8 cytlus_bitwise_rhs) {
    u8 cytlus_bitwise_bits = (u8)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u8)INT8_MAX) { return (i8)cytlus_bitwise_bits; }
    return (i8)(cytlus_bitwise_bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline i16 cytlus_bitwise_or_i16(i16 cytlus_bitwise_value, i16 cytlus_bitwise_rhs) {
    u16 cytlus_bitwise_bits = (u16)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u16)INT16_MAX) { return (i16)cytlus_bitwise_bits; }
    return (i16)(cytlus_bitwise_bits - (u16)INT16_MAX - 1) + INT16_MIN;
}
static inline i32 cytlus_bitwise_or_i32(i32 cytlus_bitwise_value, i32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u32)INT32_MAX) { return (i32)cytlus_bitwise_bits; }
    return (i32)(cytlus_bitwise_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i64 cytlus_bitwise_or_i64(i64 cytlus_bitwise_value, i64 cytlus_bitwise_rhs) {
    u64 cytlus_bitwise_bits = (u64)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u64)INT64_MAX) { return (i64)cytlus_bitwise_bits; }
    return (i64)(cytlus_bitwise_bits - (u64)INT64_MAX - 1) + INT64_MIN;
}
static inline u8 cytlus_bitwise_or_u8(u8 cytlus_bitwise_value, u8 cytlus_bitwise_rhs) {
    u8 cytlus_bitwise_bits = (u8)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u16 cytlus_bitwise_or_u16(u16 cytlus_bitwise_value, u16 cytlus_bitwise_rhs) {
    u16 cytlus_bitwise_bits = (u16)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u32 cytlus_bitwise_or_u32(u32 cytlus_bitwise_value, u32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u64 cytlus_bitwise_or_u64(u64 cytlus_bitwise_value, u64 cytlus_bitwise_rhs) {
    u64 cytlus_bitwise_bits = (u64)((u64)cytlus_bitwise_value | (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline i8 cytlus_bitwise_xor_i8(i8 cytlus_bitwise_value, i8 cytlus_bitwise_rhs) {
    u8 cytlus_bitwise_bits = (u8)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u8)INT8_MAX) { return (i8)cytlus_bitwise_bits; }
    return (i8)(cytlus_bitwise_bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline i16 cytlus_bitwise_xor_i16(i16 cytlus_bitwise_value, i16 cytlus_bitwise_rhs) {
    u16 cytlus_bitwise_bits = (u16)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u16)INT16_MAX) { return (i16)cytlus_bitwise_bits; }
    return (i16)(cytlus_bitwise_bits - (u16)INT16_MAX - 1) + INT16_MIN;
}
static inline i32 cytlus_bitwise_xor_i32(i32 cytlus_bitwise_value, i32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u32)INT32_MAX) { return (i32)cytlus_bitwise_bits; }
    return (i32)(cytlus_bitwise_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i64 cytlus_bitwise_xor_i64(i64 cytlus_bitwise_value, i64 cytlus_bitwise_rhs) {
    u64 cytlus_bitwise_bits = (u64)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    if (cytlus_bitwise_bits <= (u64)INT64_MAX) { return (i64)cytlus_bitwise_bits; }
    return (i64)(cytlus_bitwise_bits - (u64)INT64_MAX - 1) + INT64_MIN;
}
static inline u8 cytlus_bitwise_xor_u8(u8 cytlus_bitwise_value, u8 cytlus_bitwise_rhs) {
    u8 cytlus_bitwise_bits = (u8)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u16 cytlus_bitwise_xor_u16(u16 cytlus_bitwise_value, u16 cytlus_bitwise_rhs) {
    u16 cytlus_bitwise_bits = (u16)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u32 cytlus_bitwise_xor_u32(u32 cytlus_bitwise_value, u32 cytlus_bitwise_rhs) {
    u32 cytlus_bitwise_bits = (u32)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline u64 cytlus_bitwise_xor_u64(u64 cytlus_bitwise_value, u64 cytlus_bitwise_rhs) {
    u64 cytlus_bitwise_bits = (u64)((u64)cytlus_bitwise_value ^ (u64)cytlus_bitwise_rhs);
    return cytlus_bitwise_bits;
}
static inline i8 cytlus_bitwise_not_i8(i8 cytlus_bitwise_value) {
    u8 cytlus_bitwise_bits = (u8)(UINT64_MAX ^ (u64)cytlus_bitwise_value);
    if (cytlus_bitwise_bits <= (u8)INT8_MAX) { return (i8)cytlus_bitwise_bits; }
    return (i8)(cytlus_bitwise_bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline i16 cytlus_bitwise_not_i16(i16 cytlus_bitwise_value) {
    u16 cytlus_bitwise_bits = (u16)(UINT64_MAX ^ (u64)cytlus_bitwise_value);
    if (cytlus_bitwise_bits <= (u16)INT16_MAX) { return (i16)cytlus_bitwise_bits; }
    return (i16)(cytlus_bitwise_bits - (u16)INT16_MAX - 1) + INT16_MIN;
}
static inline i32 cytlus_bitwise_not_i32(i32 cytlus_bitwise_value) {
    u32 cytlus_bitwise_bits = (u32)(UINT64_MAX ^ (u64)cytlus_bitwise_value);
    if (cytlus_bitwise_bits <= (u32)INT32_MAX) { return (i32)cytlus_bitwise_bits; }
    return (i32)(cytlus_bitwise_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i64 cytlus_bitwise_not_i64(i64 cytlus_bitwise_value) {
    u64 cytlus_bitwise_bits = (u64)(UINT64_MAX ^ (u64)cytlus_bitwise_value);
    if (cytlus_bitwise_bits <= (u64)INT64_MAX) { return (i64)cytlus_bitwise_bits; }
    return (i64)(cytlus_bitwise_bits - (u64)INT64_MAX - 1) + INT64_MIN;
}
static inline u8 cytlus_bitwise_not_u8(u8 cytlus_bitwise_value) {
    u8 cytlus_bitwise_bits = (u8)(UINT64_MAX ^ (u64)cytlus_bitwise_value);
    return cytlus_bitwise_bits;
}
static inline u16 cytlus_bitwise_not_u16(u16 cytlus_bitwise_value) {
    u16 cytlus_bitwise_bits = (u16)(UINT64_MAX ^ (u64)cytlus_bitwise_value);
    return cytlus_bitwise_bits;
}
static inline u32 cytlus_bitwise_not_u32(u32 cytlus_bitwise_value) {
    u32 cytlus_bitwise_bits = (u32)(UINT64_MAX ^ (u64)cytlus_bitwise_value);
    return cytlus_bitwise_bits;
}
static inline u64 cytlus_bitwise_not_u64(u64 cytlus_bitwise_value) {
    u64 cytlus_bitwise_bits = (u64)(UINT64_MAX ^ (u64)cytlus_bitwise_value);
    return cytlus_bitwise_bits;
}

// Struct Definitions
typedef struct cytlus_array_i32_4 {
    i32 cytlus_items[4];
} cytlus_array_i32_4;

// Function Prototypes
static i32 id(i32 value);
static i32 mask(i32 a, i32 b);
static bool boom(void);
static i32 cytlus_entry_body(void);

static i32 id(i32 value) {
    return value;
}

static i32 mask(i32 a, i32 b) {
    i32 cytlus_temp0;

    return cytlus_temp0 = a, cytlus_bitwise_and_i32(cytlus_temp0, b);
}

static bool boom(void) {
    i32 cytlus_temp1;

    const i32 max = 2147483647;
    const i32 overflowed = (cytlus_temp1 = max, cytlus_checked_add_i32(cytlus_temp1, 1));
    return overflowed > 0;
}

static i32 cytlus_entry_body(void) {
    i8 cytlus_temp2;
    i8 cytlus_temp3;
    i8 cytlus_temp4;
    i8 cytlus_temp5;
    u8 cytlus_temp6;
    u8 cytlus_temp7;
    u8 cytlus_temp8;
    u8 cytlus_temp9;
    u8 cytlus_temp10;
    i16 cytlus_temp11;
    i16 cytlus_temp12;
    i16 cytlus_temp13;
    i16 cytlus_temp14;
    u16 cytlus_temp15;
    u16 cytlus_temp16;
    u16 cytlus_temp17;
    u16 cytlus_temp18;
    u16 cytlus_temp19;
    i32 cytlus_temp20;
    i32 cytlus_temp21;
    i32 cytlus_temp22;
    i32 cytlus_temp23;
    u32 cytlus_temp24;
    u32 cytlus_temp25;
    u32 cytlus_temp26;
    u32 cytlus_temp27;
    u32 cytlus_temp28;
    i64 cytlus_temp29;
    i64 cytlus_temp30;
    i64 cytlus_temp31;
    i64 cytlus_temp32;
    u64 cytlus_temp33;
    u64 cytlus_temp34;
    u64 cytlus_temp35;
    u64 cytlus_temp36;
    u64 cytlus_temp37;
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
    i8 cytlus_temp54;
    i8 cytlus_temp55;
    u64 cytlus_temp56;
    i32 cytlus_temp57;
    i32 cytlus_temp58;
    i32 cytlus_temp59;
    i32 cytlus_temp60;
    i32 cytlus_temp61;
    i32 cytlus_temp62;
    i32 cytlus_temp63;
    i32 cytlus_temp64;
    i32 cytlus_temp65;
    i32 cytlus_temp66;
    i32 cytlus_temp67;
    i32 cytlus_temp68;
    i32 cytlus_temp69;
    i32 cytlus_temp70;

    if ((cytlus_temp2 = 90, cytlus_bitwise_and_i8(cytlus_temp2, 15)) != 10) {
        return 1;
    }
    if ((cytlus_temp3 = 90, cytlus_bitwise_or_i8(cytlus_temp3, 15)) != 95) {
        return 2;
    }
    if ((cytlus_temp4 = 90, cytlus_bitwise_xor_i8(cytlus_temp4, 15)) != 85) {
        return 3;
    }
    if (cytlus_bitwise_not_i8(90) != -91) {
        return 4;
    }
    if ((cytlus_temp5 = 6, cytlus_bitwise_and_i8(cytlus_temp5, 4)) == 0) {
        return 5;
    }
    const u8 u8x = 90;
    const u8 u8y = 15;
    if ((cytlus_temp6 = u8x, cytlus_bitwise_and_u8(cytlus_temp6, u8y)) != 10) {
        return 6;
    }
    if ((cytlus_temp7 = u8x, cytlus_bitwise_or_u8(cytlus_temp7, u8y)) != 95) {
        return 7;
    }
    if ((cytlus_temp8 = u8x, cytlus_bitwise_xor_u8(cytlus_temp8, u8y)) != 85) {
        return 8;
    }
    if (cytlus_bitwise_not_u8(u8x) != 165) {
        return 9;
    }
    if ((cytlus_temp9 = 6, cytlus_bitwise_and_u8(cytlus_temp9, 4)) == 0) {
        return 10;
    }
    if ((cytlus_temp10 = u8x, cytlus_bitwise_and_u8(cytlus_temp10, 3)) != 2) {
        return 11;
    }
    if ((cytlus_temp11 = 23130, cytlus_bitwise_and_i16(cytlus_temp11, 3855)) != 2570) {
        return 12;
    }
    if ((cytlus_temp12 = 23130, cytlus_bitwise_or_i16(cytlus_temp12, 3855)) != 24415) {
        return 13;
    }
    if ((cytlus_temp13 = 23130, cytlus_bitwise_xor_i16(cytlus_temp13, 3855)) != 21845) {
        return 14;
    }
    if (cytlus_bitwise_not_i16(23130) != -23131) {
        return 15;
    }
    if ((cytlus_temp14 = 6, cytlus_bitwise_and_i16(cytlus_temp14, 4)) == 0) {
        return 16;
    }
    const u16 u16x = 23130;
    const u16 u16y = 3855;
    if ((cytlus_temp15 = u16x, cytlus_bitwise_and_u16(cytlus_temp15, u16y)) != 2570) {
        return 17;
    }
    if ((cytlus_temp16 = u16x, cytlus_bitwise_or_u16(cytlus_temp16, u16y)) != 24415) {
        return 18;
    }
    if ((cytlus_temp17 = u16x, cytlus_bitwise_xor_u16(cytlus_temp17, u16y)) != 21845) {
        return 19;
    }
    if (cytlus_bitwise_not_u16(u16x) != 42405) {
        return 20;
    }
    if ((cytlus_temp18 = 6, cytlus_bitwise_and_u16(cytlus_temp18, 4)) == 0) {
        return 21;
    }
    if ((cytlus_temp19 = u16x, cytlus_bitwise_and_u16(cytlus_temp19, 3)) != 2) {
        return 22;
    }
    if ((cytlus_temp20 = 1515870810, cytlus_bitwise_and_i32(cytlus_temp20, 252645135)) != 168430090) {
        return 23;
    }
    if ((cytlus_temp21 = 1515870810, cytlus_bitwise_or_i32(cytlus_temp21, 252645135)) != 1600085855) {
        return 24;
    }
    if ((cytlus_temp22 = 1515870810, cytlus_bitwise_xor_i32(cytlus_temp22, 252645135)) != 1431655765) {
        return 25;
    }
    if (cytlus_bitwise_not_i32(1515870810) != -1515870811) {
        return 26;
    }
    if ((cytlus_temp23 = 6, cytlus_bitwise_and_i32(cytlus_temp23, 4)) == 0) {
        return 27;
    }
    const u32 u32x = 1515870810;
    const u32 u32y = 252645135;
    if ((cytlus_temp24 = u32x, cytlus_bitwise_and_u32(cytlus_temp24, u32y)) != 168430090) {
        return 28;
    }
    if ((cytlus_temp25 = u32x, cytlus_bitwise_or_u32(cytlus_temp25, u32y)) != 1600085855) {
        return 29;
    }
    if ((cytlus_temp26 = u32x, cytlus_bitwise_xor_u32(cytlus_temp26, u32y)) != 1431655765) {
        return 30;
    }
    if (cytlus_bitwise_not_u32(u32x) != 2779096485) {
        return 31;
    }
    if ((cytlus_temp27 = 6, cytlus_bitwise_and_u32(cytlus_temp27, 4)) == 0) {
        return 32;
    }
    if ((cytlus_temp28 = u32x, cytlus_bitwise_and_u32(cytlus_temp28, 3)) != 2) {
        return 33;
    }
    if ((cytlus_temp29 = 6510615555426900570, cytlus_bitwise_and_i64(cytlus_temp29, 1085102592571150095)) != 723401728380766730) {
        return 34;
    }
    if ((cytlus_temp30 = 6510615555426900570, cytlus_bitwise_or_i64(cytlus_temp30, 1085102592571150095)) != 6872316419617283935) {
        return 35;
    }
    if ((cytlus_temp31 = 6510615555426900570, cytlus_bitwise_xor_i64(cytlus_temp31, 1085102592571150095)) != 6148914691236517205) {
        return 36;
    }
    if (cytlus_bitwise_not_i64(6510615555426900570) != -6510615555426900571) {
        return 37;
    }
    if ((cytlus_temp32 = 6, cytlus_bitwise_and_i64(cytlus_temp32, 4)) == 0) {
        return 38;
    }
    const u64 u64x = 6510615555426900570;
    const u64 u64y = 1085102592571150095;
    if ((cytlus_temp33 = u64x, cytlus_bitwise_and_u64(cytlus_temp33, u64y)) != 723401728380766730) {
        return 39;
    }
    if ((cytlus_temp34 = u64x, cytlus_bitwise_or_u64(cytlus_temp34, u64y)) != 6872316419617283935) {
        return 40;
    }
    if ((cytlus_temp35 = u64x, cytlus_bitwise_xor_u64(cytlus_temp35, u64y)) != 6148914691236517205) {
        return 41;
    }
    if (cytlus_bitwise_not_u64(u64x) != UINT64_C(11936128518282651045)) {
        return 42;
    }
    if ((cytlus_temp36 = 6, cytlus_bitwise_and_u64(cytlus_temp36, 4)) == 0) {
        return 43;
    }
    if ((cytlus_temp37 = u64x, cytlus_bitwise_and_u64(cytlus_temp37, 3)) != 2) {
        return 44;
    }
    if (!((cytlus_temp38 = 2, cytlus_bitwise_and_i32(cytlus_temp38, 3)) == 2)) {
        return 45;
    }
    if (!((cytlus_temp39 = 6, cytlus_bitwise_xor_i32(cytlus_temp39, 3)) == 5)) {
        return 46;
    }
    if (!((cytlus_temp40 = 4, cytlus_bitwise_or_i32(cytlus_temp40, 2)) == 6)) {
        return 47;
    }
    if (!((cytlus_temp41 = 1, cytlus_bitwise_and_i32(cytlus_temp41, 3)) < 2)) {
        return 48;
    }
    if ((cytlus_temp42 = (cytlus_temp43 = 6, cytlus_bitwise_and_i32(cytlus_temp43, 3)), cytlus_bitwise_or_i32(cytlus_temp42, 8)) != 10) {
        return 49;
    }
    if ((cytlus_temp44 = (cytlus_temp45 = 6, cytlus_bitwise_and_i32(cytlus_temp45, 3)), cytlus_bitwise_xor_i32(cytlus_temp44, 1)) != 3) {
        return 50;
    }
    if ((cytlus_temp46 = (cytlus_temp47 = 1, cytlus_bitwise_xor_i32(cytlus_temp47, 1)), cytlus_bitwise_or_i32(cytlus_temp46, 1)) != 1) {
        return 51;
    }
    if ((cytlus_temp48 = (cytlus_temp49 = 1, cytlus_checked_add_i32(cytlus_temp49, 1)), cytlus_bitwise_and_i32(cytlus_temp48, 1)) != 0) {
        return 52;
    }
    if ((cytlus_temp50 = (cytlus_temp51 = 1, cytlus_checked_shl_i32(cytlus_temp51, 2)), cytlus_bitwise_and_i32(cytlus_temp50, 3)) != 0) {
        return 53;
    }
    if ((cytlus_temp52 = cytlus_bitwise_not_i32(0), cytlus_bitwise_and_i32(cytlus_temp52, 255)) != 255) {
        return 54;
    }
    if (cytlus_bitwise_not_u8(3) != 252) {
        return 55;
    }
    if (cytlus_bitwise_not_u8(0) != 255) {
        return 56;
    }
    if (cytlus_bitwise_not_i32(0) != -1) {
        return 57;
    }
    if (cytlus_bitwise_not_i8(-128) != 127) {
        return 58;
    }
    if (cytlus_bitwise_not_i8(-1) != 0) {
        return 59;
    }
    if ((cytlus_temp53 = -1, cytlus_bitwise_and_i32(cytlus_temp53, 255)) != 255) {
        return 60;
    }
    if ((cytlus_temp54 = -1, cytlus_bitwise_and_i8(cytlus_temp54, -2)) != -2) {
        return 61;
    }
    if ((cytlus_temp55 = -128, cytlus_bitwise_xor_i8(cytlus_temp55, 127)) != -1) {
        return 62;
    }
    if (cytlus_bitwise_not_i64(9223372036854775807) != INT64_MIN) {
        return 63;
    }
    if (cytlus_bitwise_not_i64(INT64_MIN) != 9223372036854775807) {
        return 64;
    }
    if ((cytlus_temp56 = UINT64_C(18446744073709551615), cytlus_bitwise_xor_u64(cytlus_temp56, UINT64_C(18446744073709551615))) != 0) {
        return 65;
    }
    if (cytlus_bitwise_not_u64(0) != UINT64_C(18446744073709551615)) {
        return 66;
    }
    const i32 nx = 255;
    const i32 ny = 15;
    const i32 nz = 3;
    if ((cytlus_temp57 = nx, cytlus_bitwise_and_i32(cytlus_temp57, (cytlus_temp58 = ny, cytlus_bitwise_and_i32(cytlus_temp58, nz)))) != 3) {
        return 67;
    }
    if ((cytlus_temp59 = (cytlus_temp60 = nx, cytlus_bitwise_and_i32(cytlus_temp60, ny)), cytlus_bitwise_and_i32(cytlus_temp59, nz)) != 3) {
        return 68;
    }
    if (id((cytlus_temp61 = nx, cytlus_bitwise_and_i32(cytlus_temp61, ny))) != 15) {
        return 69;
    }
    if (cytlus_bitwise_not_i32(nx) != -256) {
        return 70;
    }
    const i32 p = 12;
    const i32 q = 10;
    i32 av = 0;
    av = (cytlus_temp62 = p, cytlus_bitwise_or_i32(cytlus_temp62, q));
    if (av != 14) {
        return 71;
    }
    if (!(true && (cytlus_temp63 = p, cytlus_bitwise_and_i32(cytlus_temp63, q)) == 8)) {
        return 72;
    }
    if (!(false || (cytlus_temp64 = p, cytlus_bitwise_or_i32(cytlus_temp64, q)) == 14)) {
        return 73;
    }
    const cytlus_array_i32_4 arr = { { 100, 200, 300, 400 } };
    const i32 idxv = 5;
    if (arr.cytlus_items[cytlus_index_i64((cytlus_temp65 = idxv, cytlus_bitwise_and_i32(cytlus_temp65, 3)), 4u)] != 200) {
        return 74;
    }
    if ((cytlus_temp66 = (cytlus_temp67 = (cytlus_temp68 = 2, cytlus_checked_add_i32(cytlus_temp68, 3)), cytlus_checked_shl_i32(cytlus_temp67, 1)), cytlus_bitwise_and_i32(cytlus_temp66, 15)) != 10) {
        return 75;
    }
    if ((cytlus_temp69 = nx, cytlus_bitwise_and_i32(cytlus_temp69, cytlus_bitwise_not_i32(ny))) != 240) {
        return 76;
    }
    if (cytlus_bitwise_not_i32((cytlus_temp70 = nx, cytlus_bitwise_and_i32(cytlus_temp70, ny))) != -16) {
        return 77;
    }
    if (mask(12, 10) != 8) {
        return 78;
    }
    if (false && boom()) {
        return 79;
    }
    if (!(true || boom())) {
        return 80;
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
