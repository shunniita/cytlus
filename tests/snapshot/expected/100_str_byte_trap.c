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
static u8 cytlus_str_at_i64(cytlus_str cytlus_str_value, i64 cytlus_str_index) {
    if (cytlus_str_index < 0 || cytlus_str_index >= cytlus_str_value.cytlus_len) { cytlus_trap(); }
    return cytlus_str_value.cytlus_bytes[cytlus_str_index];
}

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    const cytlus_str s = (cytlus_str){ (const unsigned char *)"A\343\201\202B", 5 };
    {
        const cytlus_str cytlus_sub_input = s;
        const i64 cytlus_sub_start = 1;
        const i64 cytlus_sub_end = 4;
        cytlus_str cytlus_sub_view;
        const int cytlus_sub_status = cytlus_str_sub(cytlus_sub_input, cytlus_sub_start, cytlus_sub_end, &cytlus_sub_view);
        if (cytlus_sub_status == 0) {
            const cytlus_str t = cytlus_sub_view; (void)t;
            const u8 b = cytlus_str_at_i64(t, 3);
        } else {
        }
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
