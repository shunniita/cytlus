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

// Wrapping Helpers
static inline i8 cytlus_wrapping_add_i8(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {
    u8 cytlus_wrapping_bits = (u8)(0u + (u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);
    if (cytlus_wrapping_bits <= (u8)INT8_MAX) { return (i8)cytlus_wrapping_bits; }
    return (i8)(cytlus_wrapping_bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline i32 cytlus_wrapping_add_i32(i32 cytlus_wrapping_value, i32 cytlus_wrapping_rhs) {
    u32 cytlus_wrapping_bits = (u32)(0u + (u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);
    if (cytlus_wrapping_bits <= (u32)INT32_MAX) { return (i32)cytlus_wrapping_bits; }
    return (i32)(cytlus_wrapping_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline u8 cytlus_wrapping_add_u8(u8 cytlus_wrapping_value, u8 cytlus_wrapping_rhs) {
    return (u8)(0u + (u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);
}
static inline u32 cytlus_wrapping_add_u32(u32 cytlus_wrapping_value, u32 cytlus_wrapping_rhs) {
    return (u32)(0u + (u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);
}
static inline u64 cytlus_wrapping_add_u64(u64 cytlus_wrapping_value, u64 cytlus_wrapping_rhs) {
    return (u64)(0u + (u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);
}
static inline i8 cytlus_wrapping_sub_i8(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {
    u8 cytlus_wrapping_bits = (u8)(0u + (u64)cytlus_wrapping_value - (u64)cytlus_wrapping_rhs);
    if (cytlus_wrapping_bits <= (u8)INT8_MAX) { return (i8)cytlus_wrapping_bits; }
    return (i8)(cytlus_wrapping_bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline u8 cytlus_wrapping_sub_u8(u8 cytlus_wrapping_value, u8 cytlus_wrapping_rhs) {
    return (u8)(0u + (u64)cytlus_wrapping_value - (u64)cytlus_wrapping_rhs);
}
static inline u16 cytlus_wrapping_sub_u16(u16 cytlus_wrapping_value, u16 cytlus_wrapping_rhs) {
    return (u16)(0u + (u64)cytlus_wrapping_value - (u64)cytlus_wrapping_rhs);
}
static inline i8 cytlus_wrapping_mul_i8(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {
    u8 cytlus_wrapping_bits = (u8)(1u * (u64)cytlus_wrapping_value * (u64)cytlus_wrapping_rhs);
    if (cytlus_wrapping_bits <= (u8)INT8_MAX) { return (i8)cytlus_wrapping_bits; }
    return (i8)(cytlus_wrapping_bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline i64 cytlus_wrapping_mul_i64(i64 cytlus_wrapping_value, i64 cytlus_wrapping_rhs) {
    u64 cytlus_wrapping_bits = (u64)(1u * (u64)cytlus_wrapping_value * (u64)cytlus_wrapping_rhs);
    if (cytlus_wrapping_bits <= (u64)INT64_MAX) { return (i64)cytlus_wrapping_bits; }
    return (i64)(cytlus_wrapping_bits - (u64)INT64_MAX - 1) + INT64_MIN;
}
static inline u8 cytlus_wrapping_mul_u8(u8 cytlus_wrapping_value, u8 cytlus_wrapping_rhs) {
    return (u8)(1u * (u64)cytlus_wrapping_value * (u64)cytlus_wrapping_rhs);
}
static inline i8 cytlus_wrapping_neg_i8(i8 cytlus_wrapping_value) {
    u8 cytlus_wrapping_bits = (u8)(0u - (u64)cytlus_wrapping_value);
    if (cytlus_wrapping_bits <= (u8)INT8_MAX) { return (i8)cytlus_wrapping_bits; }
    return (i8)(cytlus_wrapping_bits - (u8)INT8_MAX - 1) + INT8_MIN;
}
static inline i16 cytlus_wrapping_neg_i16(i16 cytlus_wrapping_value) {
    u16 cytlus_wrapping_bits = (u16)(0u - (u64)cytlus_wrapping_value);
    if (cytlus_wrapping_bits <= (u16)INT16_MAX) { return (i16)cytlus_wrapping_bits; }
    return (i16)(cytlus_wrapping_bits - (u16)INT16_MAX - 1) + INT16_MIN;
}
static inline i32 cytlus_wrapping_neg_i32(i32 cytlus_wrapping_value) {
    u32 cytlus_wrapping_bits = (u32)(0u - (u64)cytlus_wrapping_value);
    if (cytlus_wrapping_bits <= (u32)INT32_MAX) { return (i32)cytlus_wrapping_bits; }
    return (i32)(cytlus_wrapping_bits - (u32)INT32_MAX - 1) + INT32_MIN;
}
static inline i64 cytlus_wrapping_neg_i64(i64 cytlus_wrapping_value) {
    u64 cytlus_wrapping_bits = (u64)(0u - (u64)cytlus_wrapping_value);
    if (cytlus_wrapping_bits <= (u64)INT64_MAX) { return (i64)cytlus_wrapping_bits; }
    return (i64)(cytlus_wrapping_bits - (u64)INT64_MAX - 1) + INT64_MIN;
}
static inline i8 cytlus_wrapping_div_i8(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT8_MIN && cytlus_wrapping_rhs == -1) { return cytlus_wrapping_value; }
    return (i8)(cytlus_wrapping_value / cytlus_wrapping_rhs);
}
static inline i16 cytlus_wrapping_div_i16(i16 cytlus_wrapping_value, i16 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT16_MIN && cytlus_wrapping_rhs == -1) { return cytlus_wrapping_value; }
    return (i16)(cytlus_wrapping_value / cytlus_wrapping_rhs);
}
static inline i32 cytlus_wrapping_div_i32(i32 cytlus_wrapping_value, i32 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT32_MIN && cytlus_wrapping_rhs == -1) { return cytlus_wrapping_value; }
    return (i32)(cytlus_wrapping_value / cytlus_wrapping_rhs);
}
static inline i64 cytlus_wrapping_div_i64(i64 cytlus_wrapping_value, i64 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT64_MIN && cytlus_wrapping_rhs == -1) { return cytlus_wrapping_value; }
    return (i64)(cytlus_wrapping_value / cytlus_wrapping_rhs);
}
static inline i8 cytlus_wrapping_rem_i8(i8 cytlus_wrapping_value, i8 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT8_MIN && cytlus_wrapping_rhs == -1) { return 0; }
    return (i8)(cytlus_wrapping_value % cytlus_wrapping_rhs);
}
static inline i16 cytlus_wrapping_rem_i16(i16 cytlus_wrapping_value, i16 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT16_MIN && cytlus_wrapping_rhs == -1) { return 0; }
    return (i16)(cytlus_wrapping_value % cytlus_wrapping_rhs);
}
static inline i32 cytlus_wrapping_rem_i32(i32 cytlus_wrapping_value, i32 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT32_MIN && cytlus_wrapping_rhs == -1) { return 0; }
    return (i32)(cytlus_wrapping_value % cytlus_wrapping_rhs);
}
static inline i64 cytlus_wrapping_rem_i64(i64 cytlus_wrapping_value, i64 cytlus_wrapping_rhs) {
    if (cytlus_wrapping_rhs == 0) { cytlus_trap(); }
    if (cytlus_wrapping_value == INT64_MIN && cytlus_wrapping_rhs == -1) { return 0; }
    return (i64)(cytlus_wrapping_value % cytlus_wrapping_rhs);
}

// Struct Definitions
typedef struct cytlus_array_u8_2 {
    u8 cytlus_items[2];
} cytlus_array_u8_2;

// Function Prototypes
static u8 returned(void);
static u8 identity(u8 x);
static i32 cytlus_entry_body(void);

static u8 returned(void) {
    return cytlus_wrapping_add_u8(200, 100);
}

static u8 identity(u8 x) {
    return x;
}

static i32 cytlus_entry_body(void) {
    cytlus_array_u8_2 cytlus_temp0;
    i32 cytlus_temp1;

    if (cytlus_wrapping_add_i8(127, 1) != -128) {
        return 1;
    }
    if (cytlus_wrapping_sub_i8(-128, 1) != 127) {
        return 2;
    }
    if (cytlus_wrapping_mul_i8(100, 2) != -56) {
        return 3;
    }
    if (cytlus_wrapping_neg_i8(-128) != -128) {
        return 4;
    }
    if (cytlus_wrapping_neg_i16(-32768) != -32768) {
        return 5;
    }
    if (cytlus_wrapping_neg_i32((INT32_MIN)) != (INT32_MIN)) {
        return 6;
    }
    if (cytlus_wrapping_neg_i64(INT64_MIN) != INT64_MIN) {
        return 7;
    }
    if (cytlus_wrapping_add_u8(255, 1) != 0) {
        return 8;
    }
    if (cytlus_wrapping_mul_u8(200, 2) != 144) {
        return 9;
    }
    if (cytlus_wrapping_sub_u16(0, 1) != 65535) {
        return 10;
    }
    if (cytlus_wrapping_add_u32(4294967295, 1) != 0) {
        return 11;
    }
    if (cytlus_wrapping_add_u64(UINT64_C(18446744073709551615), 1) != 0) {
        return 12;
    }
    if (cytlus_wrapping_div_i8(-128, -1) != -128) {
        return 13;
    }
    if (cytlus_wrapping_rem_i8(-128, -1) != 0) {
        return 14;
    }
    if (cytlus_wrapping_div_i16(-32768, -1) != -32768) {
        return 15;
    }
    if (cytlus_wrapping_rem_i16(-32768, -1) != 0) {
        return 16;
    }
    if (cytlus_wrapping_div_i32((INT32_MIN), -1) != (INT32_MIN)) {
        return 17;
    }
    if (cytlus_wrapping_rem_i32((INT32_MIN), -1) != 0) {
        return 18;
    }
    if (cytlus_wrapping_div_i64(INT64_MIN, -1) != INT64_MIN) {
        return 19;
    }
    if (cytlus_wrapping_rem_i64(INT64_MIN, -1) != 0) {
        return 20;
    }
    if (cytlus_wrapping_div_i32(-7, 2) != -3) {
        return 21;
    }
    if (cytlus_wrapping_rem_i32(-7, 2) != -1) {
        return 22;
    }
    if (cytlus_wrapping_div_i32(7, -2) != -3) {
        return 23;
    }
    if (cytlus_wrapping_rem_i32(7, -2) != 1) {
        return 24;
    }
    const u8 x = 144;
    if (cytlus_wrapping_mul_u8(200, 2) != x) {
        return 25;
    }
    if (cytlus_wrapping_add_u64(UINT64_C(18446744073709551615), 2) != 1) {
        return 26;
    }
    if (returned() != 44) {
        return 27;
    }
    if (identity(cytlus_wrapping_sub_u8(0, 1)) != 255) {
        return 28;
    }
    const cytlus_array_u8_2 values = (cytlus_temp0.cytlus_items[0] = cytlus_wrapping_add_u8(255, 1), cytlus_temp0.cytlus_items[1] = cytlus_wrapping_mul_u8(200, 2), cytlus_temp0);
    if (values.cytlus_items[0] != 0 || values.cytlus_items[1] != 144) {
        return 29;
    }
    if ((cytlus_temp1 = cytlus_wrapping_neg_i32(1), cytlus_wrapping_add_i32(cytlus_temp1, cytlus_wrapping_neg_i32(2))) != -3) {
        return 30;
    }
    if (cytlus_wrapping_mul_i64(9223372036854775807, 2) != -2) {
        return 31;
    }
    if (cytlus_wrapping_add_i32(2147483647, 1) != (INT32_MIN)) {
        return 32;
    }
    if (cytlus_wrapping_sub_u8(0, 1) != 255) {
        return 33;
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
