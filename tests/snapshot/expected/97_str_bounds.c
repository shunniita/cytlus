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
static int cytlus_str_sub(cytlus_str cytlus_str_value, i64 cytlus_str_left, i64 cytlus_str_right, cytlus_str *cytlus_str_index) {
    if (cytlus_str_left < 0 || cytlus_str_left > cytlus_str_right || cytlus_str_right > cytlus_str_value.cytlus_len) { return 1; }
    if ((cytlus_str_left < cytlus_str_value.cytlus_len && (cytlus_str_value.cytlus_bytes[cytlus_str_left] & 0xc0) == 0x80) ||
        (cytlus_str_right < cytlus_str_value.cytlus_len && (cytlus_str_value.cytlus_bytes[cytlus_str_right] & 0xc0) == 0x80)) { return 2; }
    cytlus_str_index->cytlus_bytes = cytlus_str_left == 0 ? cytlus_str_value.cytlus_bytes : cytlus_str_value.cytlus_bytes + cytlus_str_left;
    cytlus_str_index->cytlus_len = cytlus_str_right - cytlus_str_left;
    return 0;
}
static u32 cytlus_str_next_char(cytlus_str cytlus_str_value, i64 *cytlus_str_index) {
    u32 cytlus_str_scalar = cytlus_str_value.cytlus_bytes[*cytlus_str_index];
    *cytlus_str_index = *cytlus_str_index + 1;
    if (cytlus_str_scalar < 0x80u) { return cytlus_str_scalar; }
    unsigned int cytlus_str_remaining;
    if (cytlus_str_scalar < 0xE0u) { cytlus_str_scalar = cytlus_str_scalar & 0x1Fu; cytlus_str_remaining = 1; }
    else if (cytlus_str_scalar < 0xF0u) { cytlus_str_scalar = cytlus_str_scalar & 0x0Fu; cytlus_str_remaining = 2; }
    else { cytlus_str_scalar = cytlus_str_scalar & 0x07u; cytlus_str_remaining = 3; }
    while (cytlus_str_remaining != 0) {
        cytlus_str_scalar = (cytlus_str_scalar << 6) | (cytlus_str_value.cytlus_bytes[*cytlus_str_index] & 0x3Fu);
        *cytlus_str_index = *cytlus_str_index + 1;
        cytlus_str_remaining = cytlus_str_remaining - 1;
    }
    return cytlus_str_scalar;
}
static bool cytlus_str_eq(cytlus_str cytlus_str_left, cytlus_str cytlus_str_right) {
    if (cytlus_str_left.cytlus_len != cytlus_str_right.cytlus_len) { return false; }
    for (i64 cytlus_str_index = 0; cytlus_str_index < cytlus_str_left.cytlus_len; cytlus_str_index = cytlus_str_index + 1) {
        if (cytlus_str_left.cytlus_bytes[cytlus_str_index] != cytlus_str_right.cytlus_bytes[cytlus_str_index]) { return false; }
    }
    return true;
}
static u8 cytlus_str_at_i64(cytlus_str cytlus_str_value, i64 cytlus_str_index) {
    if (cytlus_str_index < 0 || cytlus_str_index >= cytlus_str_value.cytlus_len) { cytlus_trap(); }
    return cytlus_str_value.cytlus_bytes[cytlus_str_index];
}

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
typedef struct {
    u64 cytlus_tag;
} cytlus_enum_SubstrError;

typedef struct cytlus_slice_0 {
    const u8 *cytlus_data;
    int64_t cytlus_len_0;
} cytlus_slice_0;

typedef struct cytlus_array_u8_5 {
    u8 cytlus_items[5];
} cytlus_array_u8_5;

typedef struct cytlus_array_u8_7 {
    u8 cytlus_items[7];
} cytlus_array_u8_7;

typedef struct cytlus_array_u8_2 {
    u8 cytlus_items[2];
} cytlus_array_u8_2;

// Function Prototypes
static i32 check(cytlus_slice_0 buf);
static i32 cytlus_entry_body(void);

static i32 check(cytlus_slice_0 buf) {
    i32 cytlus_temp0;
    cytlus_str cytlus_temp1;
    i64 cytlus_temp2;
    u32 cytlus_temp3;

    {
        const cytlus_slice_0 cytlus_str_value = buf;
        if (cytlus_io_validate_utf8(cytlus_str_value.cytlus_data, cytlus_str_value.cytlus_len_0) == 0) {
            const cytlus_str t = { cytlus_str_value.cytlus_data, (i64)cytlus_str_value.cytlus_len_0 }; (void)t;
            if (!cytlus_str_eq(t, (cytlus_str){ (const unsigned char *)"A\000\343\201\202", 5 }) || t.cytlus_len != 5 || cytlus_str_at_i64(t, 4) != 130) {
                return 1;
            }
            i32 count = 0;
            {
                cytlus_temp1 = t;
                cytlus_temp2 = 0;
                while (cytlus_temp2 < cytlus_temp1.cytlus_len) {
                    cytlus_temp3 = cytlus_str_next_char(cytlus_temp1, &cytlus_temp2);
                    (void)cytlus_temp3;
                        count = (cytlus_temp0 = count, cytlus_checked_add_i32(cytlus_temp0, 1));
                }
            }
            if (count != 3) {
                return 2;
            }
            {
                const cytlus_str cytlus_sub_input = t;
                const i64 cytlus_sub_start = 5;
                const i64 cytlus_sub_end = 5;
                cytlus_str cytlus_sub_view;
                const int cytlus_sub_status = cytlus_str_sub(cytlus_sub_input, cytlus_sub_start, cytlus_sub_end, &cytlus_sub_view);
                if (cytlus_sub_status == 0) {
                    const cytlus_str end = cytlus_sub_view; (void)end;
                    if (!cytlus_str_eq(end, (cytlus_str){ (const unsigned char *)"", 0 })) {
                        return 3;
                    }
                } else {
                    return 4;
                }
            }
        } else {
            return 5;
        }
    }
    return 0;
}

static i32 cytlus_entry_body(void) {
    const cytlus_array_u8_7 *cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp6;
    u64 cytlus_temp7;
    u64 cytlus_temp8;
    u64 cytlus_temp9;
    const cytlus_array_u8_5 *cytlus_temp10;
    cytlus_enum_SubstrError cytlus_temp11;

    const cytlus_str s = (cytlus_str){ (const unsigned char *)"A\343\201\202B", 5 };
    {
        const cytlus_str cytlus_sub_input = s;
        const i64 cytlus_sub_start = 0;
        const i64 cytlus_sub_end = 9;
        cytlus_str cytlus_sub_view;
        const int cytlus_sub_status = cytlus_str_sub(cytlus_sub_input, cytlus_sub_start, cytlus_sub_end, &cytlus_sub_view);
        if (cytlus_sub_status == 0) {
            const cytlus_str t = cytlus_sub_view; (void)t;
            return 6;
        } else {
            const cytlus_enum_SubstrError reason = cytlus_sub_status == 1 ? (cytlus_enum_SubstrError){ .cytlus_tag = UINT64_C(0) } : (cytlus_enum_SubstrError){ .cytlus_tag = UINT64_C(1) }; (void)reason;
            if (cytlus_temp11 = reason, cytlus_temp11.cytlus_tag == UINT64_C(0) ? false : true) {
                return 7;
            }
        }
    }
    const cytlus_array_u8_5 tail = { { 65, 0, 227, 129, 130 } };
    const cytlus_array_u8_7 middle = { { 255, 65, 0, 227, 129, 130, 255 } };
    if (check((cytlus_slice_0){ .cytlus_data = tail.cytlus_items, .cytlus_len_0 = 5 }) != 0) {
        return 8;
    }
    if (check((cytlus_temp4 = &middle, cytlus_temp9 = 7u, cytlus_temp5 = 1, cytlus_temp6 = 6, (cytlus_temp5 < 0 || cytlus_temp6 < 0) ? cytlus_trap() : (void)0, cytlus_temp7 = cytlus_temp5, cytlus_temp8 = cytlus_temp6, (cytlus_temp7 > cytlus_temp8 || cytlus_temp8 > cytlus_temp9) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp4->cytlus_items + cytlus_temp7, .cytlus_len_0 = cytlus_temp8 - cytlus_temp7 })) != 0) {
        return 9;
    }
    {
        const cytlus_slice_0 cytlus_str_value = (cytlus_temp4 = &middle, cytlus_temp9 = 7u, cytlus_temp5 = 1, cytlus_temp6 = 7, (cytlus_temp5 < 0 || cytlus_temp6 < 0) ? cytlus_trap() : (void)0, cytlus_temp7 = cytlus_temp5, cytlus_temp8 = cytlus_temp6, (cytlus_temp7 > cytlus_temp8 || cytlus_temp8 > cytlus_temp9) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp4->cytlus_items + cytlus_temp7, .cytlus_len_0 = cytlus_temp8 - cytlus_temp7 });
        if (cytlus_io_validate_utf8(cytlus_str_value.cytlus_data, cytlus_str_value.cytlus_len_0) == 0) {
            const cytlus_str bad = { cytlus_str_value.cytlus_data, (i64)cytlus_str_value.cytlus_len_0 }; (void)bad;
            return 10;
        } else {
        }
    }
    const cytlus_array_u8_2 cut = { { 227, 129 } };
    {
        const cytlus_slice_0 cytlus_str_value = (cytlus_slice_0){ .cytlus_data = cut.cytlus_items, .cytlus_len_0 = 2 };
        if (cytlus_io_validate_utf8(cytlus_str_value.cytlus_data, cytlus_str_value.cytlus_len_0) == 0) {
            const cytlus_str bad = { cytlus_str_value.cytlus_data, (i64)cytlus_str_value.cytlus_len_0 }; (void)bad;
            return 11;
        } else {
        }
    }
    {
        const cytlus_slice_0 cytlus_str_value = (cytlus_temp10 = &tail, cytlus_temp9 = 5u, cytlus_temp5 = 5, cytlus_temp6 = 5, (cytlus_temp5 < 0 || cytlus_temp6 < 0) ? cytlus_trap() : (void)0, cytlus_temp7 = cytlus_temp5, cytlus_temp8 = cytlus_temp6, (cytlus_temp7 > cytlus_temp8 || cytlus_temp8 > cytlus_temp9) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp10->cytlus_items + cytlus_temp7, .cytlus_len_0 = cytlus_temp8 - cytlus_temp7 });
        if (cytlus_io_validate_utf8(cytlus_str_value.cytlus_data, cytlus_str_value.cytlus_len_0) == 0) {
            const cytlus_str empty = { cytlus_str_value.cytlus_data, (i64)cytlus_str_value.cytlus_len_0 }; (void)empty;
            if (empty.cytlus_len != 0) {
                return 12;
            }
        } else {
            return 13;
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
