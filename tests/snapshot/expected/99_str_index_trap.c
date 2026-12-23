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

// String Support
typedef struct cytlus_str { const unsigned char *cytlus_bytes; i64 cytlus_len; } cytlus_str;
static int cytlus_str_sub(cytlus_str cytlus_str_value, i64 cytlus_str_left, i64 cytlus_str_right, cytlus_str *cytlus_str_index) {
    if (cytlus_str_left < 0 || cytlus_str_left > cytlus_str_right || cytlus_str_right > cytlus_str_value.cytlus_len) { return 1; }
    if ((cytlus_str_left < cytlus_str_value.cytlus_len && (cytlus_str_value.cytlus_bytes[cytlus_str_left] & 0xc0) == 0x80) ||
        (cytlus_str_right < cytlus_str_value.cytlus_len && (cytlus_str_value.cytlus_bytes[cytlus_str_right] & 0xc0) == 0x80)) { return 2; }
    cytlus_str_index->cytlus_bytes = cytlus_str_left == 0 ? cytlus_str_value.cytlus_bytes : cytlus_str_value.cytlus_bytes + cytlus_str_left;
    cytlus_str_index->cytlus_len = cytlus_str_right - cytlus_str_left;
    return 0;
}

// Struct Definitions
typedef struct cytlus_slice_0 {
    const cytlus_str *cytlus_data;
    int64_t cytlus_len_0;
} cytlus_slice_0;

typedef struct cytlus_array_str_1 {
    cytlus_str cytlus_items[1];
} cytlus_array_str_1;

// Function Prototypes
static i32 check(cytlus_slice_0 xs, i64 i);
static i32 cytlus_entry_body(void);

static i32 check(cytlus_slice_0 xs, i64 i) {
    {
        const cytlus_str cytlus_sub_input = xs.cytlus_data[cytlus_index_i64(i, xs.cytlus_len_0)];
        const i64 cytlus_sub_start = 0;
        const i64 cytlus_sub_end = 1;
        cytlus_str cytlus_sub_view;
        const int cytlus_sub_status = cytlus_str_sub(cytlus_sub_input, cytlus_sub_start, cytlus_sub_end, &cytlus_sub_view);
        if (cytlus_sub_status == 0) {
            const cytlus_str t = cytlus_sub_view; (void)t;
            return 0;
        } else {
            return 0;
        }
    }
}

static i32 cytlus_entry_body(void) {
    const cytlus_array_str_1 xs = { { (cytlus_str){ (const unsigned char *)"A", 1 } } };
    return check((cytlus_slice_0){ .cytlus_data = xs.cytlus_items, .cytlus_len_0 = 1 }, 1);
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
