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

static uint64_t cytlus_index_u64(uint64_t index, uint64_t length) {
    if (index >= length) { cytlus_trap(); }
    return index;
}

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// String Support
typedef struct cytlus_str { const unsigned char *cytlus_bytes; i64 cytlus_len; } cytlus_str;
static bool cytlus_str_eq(cytlus_str cytlus_str_left, cytlus_str cytlus_str_right) {
    if (cytlus_str_left.cytlus_len != cytlus_str_right.cytlus_len) { return false; }
    for (i64 cytlus_str_index = 0; cytlus_str_index < cytlus_str_left.cytlus_len; cytlus_str_index = cytlus_str_index + 1) {
        if (cytlus_str_left.cytlus_bytes[cytlus_str_index] != cytlus_str_right.cytlus_bytes[cytlus_str_index]) { return false; }
    }
    return true;
}
static u8 cytlus_str_at_u64(cytlus_str cytlus_str_value, u64 cytlus_str_index) {
    if (cytlus_str_index >= (u64)cytlus_str_value.cytlus_len) { cytlus_trap(); }
    return cytlus_str_value.cytlus_bytes[cytlus_str_index];
}

// Struct Definitions
typedef struct Label {
    cytlus_str text;
    i64 size;
} Label;

typedef struct cytlus_array_str_3 {
    cytlus_str cytlus_items[3];
} cytlus_array_str_3;

// Function Prototypes
static Label label(cytlus_str text);
static cytlus_str pick(cytlus_array_str_3 items, u8 at);
static i32 cytlus_entry_body(void);

static Label label(cytlus_str text) {
    return (Label){ .text = text, .size = text.cytlus_len };
}

static cytlus_str pick(cytlus_array_str_3 items, u8 at) {
    return items.cytlus_items[cytlus_index_u64(at, 3u)];
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    Label cytlus_temp6;

    const cytlus_array_str_3 items = { { (cytlus_str){ (const unsigned char *)"zero", 4 }, (cytlus_str){ (const unsigned char *)"one", 3 }, (cytlus_str){ (const unsigned char *)"two", 3 } } };
    cytlus_str current = pick(items, 1);
    const cytlus_str saved = current;
    current = (cytlus_str){ (const unsigned char *)"changed", 7 };
    const Label l = label(saved);
    const u64 last = 2;
    i32 score = 0;
    if (cytlus_str_eq(saved, (cytlus_str){ (const unsigned char *)"one", 3 })) {
        score = (cytlus_temp0 = score, cytlus_checked_add_i32(cytlus_temp0, 1));
    }
    if (!cytlus_str_eq(current, saved) && cytlus_str_eq(current, (cytlus_str){ (const unsigned char *)"changed", 7 })) {
        score = (cytlus_temp1 = score, cytlus_checked_add_i32(cytlus_temp1, 2));
    }
    if (l.size == 3 && cytlus_str_eq(l.text, items.cytlus_items[1])) {
        score = (cytlus_temp2 = score, cytlus_checked_add_i32(cytlus_temp2, 4));
    }
    if (!cytlus_str_eq((cytlus_str){ (const unsigned char *)"abc", 3 }, (cytlus_str){ (const unsigned char *)"abd", 3 }) && !cytlus_str_eq((cytlus_str){ (const unsigned char *)"abc", 3 }, (cytlus_str){ (const unsigned char *)"ab", 2 }) && !cytlus_str_eq((cytlus_str){ (const unsigned char *)"ab", 2 }, (cytlus_str){ (const unsigned char *)"abc", 3 })) {
        score = (cytlus_temp3 = score, cytlus_checked_add_i32(cytlus_temp3, 8));
    }
    if (cytlus_str_eq((cytlus_str){ (const unsigned char *)"", 0 }, (cytlus_str){ (const unsigned char *)"", 0 }) && !cytlus_str_eq((cytlus_str){ (const unsigned char *)"\000", 1 }, (cytlus_str){ (const unsigned char *)"", 0 })) {
        score = (cytlus_temp4 = score, cytlus_checked_add_i32(cytlus_temp4, 16));
    }
    if (cytlus_str_at_u64(items.cytlus_items[2], last) == 111 && (cytlus_temp6 = label((cytlus_str){ (const unsigned char *)"four", 4 }), cytlus_temp6.text.cytlus_len) == 4) {
        score = (cytlus_temp5 = score, cytlus_checked_add_i32(cytlus_temp5, 32));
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
