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
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// String Support
typedef struct cytlus_str { const unsigned char *cytlus_bytes; i64 cytlus_len; } cytlus_str;
static u8 cytlus_str_at_i64(cytlus_str cytlus_str_value, i64 cytlus_str_index) {
    if (cytlus_str_index < 0 || cytlus_str_index >= cytlus_str_value.cytlus_len) { cytlus_trap(); }
    return cytlus_str_value.cytlus_bytes[cytlus_str_index];
}

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp6;

    const cytlus_str empty = (cytlus_str){ (const unsigned char *)"", 0 };
    const cytlus_str text = (cytlus_str){ (const unsigned char *)"a\?\n\"\\", 5 };
    const cytlus_str utf8 = (cytlus_str){ (const unsigned char *)"\303\251", 2 };
    const cytlus_str nul = (cytlus_str){ (const unsigned char *)"x\000y", 3 };
    const cytlus_str tri = (cytlus_str){ (const unsigned char *)"\?\?=", 3 };
    i32 score = 0;
    if (empty.cytlus_len == 0) {
        score = (cytlus_temp0 = score, cytlus_checked_add_i32(cytlus_temp0, 1));
    }
    if (text.cytlus_len == 5) {
        score = (cytlus_temp1 = score, cytlus_checked_add_i32(cytlus_temp1, 2));
    }
    if (cytlus_str_at_i64(text, 1) == 63 && cytlus_str_at_i64(text, 3) == 34 && cytlus_str_at_i64(text, 4) == 92) {
        score = (cytlus_temp2 = score, cytlus_checked_add_i32(cytlus_temp2, 4));
    }
    if (cytlus_str_at_i64(text, 2) == 10) {
        score = (cytlus_temp3 = score, cytlus_checked_add_i32(cytlus_temp3, 8));
    }
    if (utf8.cytlus_len == 2 && cytlus_str_at_i64(utf8, 0) == 195 && cytlus_str_at_i64(utf8, 1) == 169) {
        score = (cytlus_temp4 = score, cytlus_checked_add_i32(cytlus_temp4, 16));
    }
    if (nul.cytlus_len == 3 && cytlus_str_at_i64(nul, 1) == 0 && cytlus_str_at_i64(nul, 2) == 121) {
        score = (cytlus_temp5 = score, cytlus_checked_add_i32(cytlus_temp5, 32));
    }
    if (tri.cytlus_len == 3 && cytlus_str_at_i64(tri, 0) == 63 && cytlus_str_at_i64(tri, 2) == 61) {
        score = (cytlus_temp6 = score, cytlus_checked_add_i32(cytlus_temp6, 64));
    }
    return score;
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
