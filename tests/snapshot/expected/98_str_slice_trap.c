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

// IO Runtime
static inline int cytlus_io_validate_utf8(const unsigned char *cytlus_io_ptr, size_t cytlus_io_len) {
    while (cytlus_io_len != 0) {
        unsigned char cytlus_io_lead = *cytlus_io_ptr++;
        --cytlus_io_len;
        if (cytlus_io_lead <= 0x7f) {
            continue;
        }
        if (cytlus_io_lead < 0xc2 || cytlus_io_lead > 0xf4) {
            return 1;
        }
        size_t cytlus_io_tail = 1u + (cytlus_io_lead >= 0xe0) + (cytlus_io_lead >= 0xf0);
        if (cytlus_io_len < cytlus_io_tail) {
            return 1;
        }
        /* Exclude overlong encodings, surrogates and values above U+10FFFF. */
        unsigned char cytlus_io_second = *cytlus_io_ptr;
        if ((cytlus_io_lead == 0xe0 && cytlus_io_second < 0xa0) ||
            (cytlus_io_lead == 0xed && cytlus_io_second > 0x9f) ||
            (cytlus_io_lead == 0xf0 && cytlus_io_second < 0x90) ||
            (cytlus_io_lead == 0xf4 && cytlus_io_second > 0x8f)) {
            return 1;
        }
        for (size_t cytlus_io_i = 0; cytlus_io_i < cytlus_io_tail; ++cytlus_io_i) {
            if ((cytlus_io_ptr[cytlus_io_i] & 0xc0) != 0x80) {
                return 1;
            }
        }
        cytlus_io_ptr += cytlus_io_tail;
        cytlus_io_len -= cytlus_io_tail;
    }
    return 0;
}

// Struct Definitions
typedef struct cytlus_slice_0 {
    const u8 *cytlus_data;
    int64_t cytlus_len_0;
} cytlus_slice_0;

typedef struct cytlus_array_u8_5 {
    u8 cytlus_items[5];
} cytlus_array_u8_5;

// Function Prototypes
static i32 check(cytlus_slice_0 buf);
static i32 cytlus_entry_body(void);

static i32 check(cytlus_slice_0 buf) {
    cytlus_slice_0 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    u64 cytlus_temp3;
    u64 cytlus_temp4;
    u64 cytlus_temp5;

    {
        const cytlus_slice_0 cytlus_str_value = (cytlus_temp0 = buf, cytlus_temp5 = cytlus_temp0.cytlus_len_0, cytlus_temp1 = 0, cytlus_temp2 = 9, (cytlus_temp1 < 0 || cytlus_temp2 < 0) ? cytlus_trap() : (void)0, cytlus_temp3 = cytlus_temp1, cytlus_temp4 = cytlus_temp2, (cytlus_temp3 > cytlus_temp4 || cytlus_temp4 > cytlus_temp5) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp0.cytlus_data + cytlus_temp3, .cytlus_len_0 = cytlus_temp4 - cytlus_temp3 });
        if (cytlus_io_validate_utf8(cytlus_str_value.cytlus_data, cytlus_str_value.cytlus_len_0) == 0) {
            const cytlus_str t = { cytlus_str_value.cytlus_data, (i64)cytlus_str_value.cytlus_len_0 }; (void)t;
            return 0;
        } else {
            return 0;
        }
    }
}

static i32 cytlus_entry_body(void) {
    const cytlus_array_u8_5 buf = { { 65, 66, 67, 68, 69 } };
    return check((cytlus_slice_0){ .cytlus_data = buf.cytlus_items, .cytlus_len_0 = 5 });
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
