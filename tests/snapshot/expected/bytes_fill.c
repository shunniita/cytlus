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

// Conversion Helpers
static inline u8 cytlus_cast_i32_to_u8(i32 cytlus_value) {
    if (cytlus_value < (i32)0) { cytlus_trap(); }
    if (cytlus_value > (i32)255) { cytlus_trap(); }
    return (u8)cytlus_value;
}

// Struct Definitions
typedef struct cytlus_slice_0 {
    u8 *cytlus_data;
    int64_t cytlus_len;
} cytlus_slice_0;

typedef struct cytlus_array_u8_4 {
    u8 cytlus_items[4];
} cytlus_array_u8_4;

// Function Prototypes
static void fill_via_slice(cytlus_slice_0 slice, u8 inner, u8 outer);
static void fill_whole_slice(cytlus_slice_0 slice, u8 value);
static i32 cytlus_entry_body(void);
static void fill(cytlus_slice_0 data, u8 value);

static void fill_via_slice(cytlus_slice_0 slice, u8 inner, u8 outer) {
    cytlus_slice_0 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    u64 cytlus_temp3;
    u64 cytlus_temp4;
    u64 cytlus_temp5;
    i64 cytlus_temp6;
    i64 cytlus_temp7;
    u8 *cytlus_temp8;

    fill((cytlus_temp0 = slice, cytlus_temp5 = cytlus_temp0.cytlus_len, cytlus_temp1 = 1, cytlus_temp2 = 3, (cytlus_temp1 < 0 || cytlus_temp2 < 0) ? cytlus_trap() : (void)0, cytlus_temp3 = cytlus_temp1, cytlus_temp4 = cytlus_temp2, (cytlus_temp3 > cytlus_temp4 || cytlus_temp4 > cytlus_temp5) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp0.cytlus_data + cytlus_temp3, .cytlus_len = cytlus_temp4 - cytlus_temp3 }), inner);
    fill((cytlus_temp0 = slice, cytlus_temp5 = cytlus_temp0.cytlus_len, cytlus_temp6 = slice.cytlus_len, cytlus_temp7 = slice.cytlus_len, (cytlus_temp6 < 0 || cytlus_temp7 < 0) ? cytlus_trap() : (void)0, cytlus_temp3 = cytlus_temp6, cytlus_temp4 = cytlus_temp7, (cytlus_temp3 > cytlus_temp4 || cytlus_temp4 > cytlus_temp5) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp0.cytlus_data + cytlus_temp3, .cytlus_len = cytlus_temp4 - cytlus_temp3 }), outer);
    cytlus_temp8 = &slice.cytlus_data[cytlus_index_i64(0, slice.cytlus_len)], (*cytlus_temp8) = outer;
}

static void fill_whole_slice(cytlus_slice_0 slice, u8 value) {
    fill(slice, value);
}

static i32 cytlus_entry_body(void) {
    cytlus_array_u8_4 *cytlus_temp9;
    i32 cytlus_temp10;
    i32 cytlus_temp11;
    u64 cytlus_temp12;
    u64 cytlus_temp13;
    u64 cytlus_temp14;
    i32 cytlus_temp15;
    i32 cytlus_temp16;
    i32 cytlus_temp17;
    i32 cytlus_temp18;

    cytlus_array_u8_4 full = { { 1, 2, 3, 4 } };
    fill((cytlus_slice_0){ .cytlus_data = full.cytlus_items, .cytlus_len = 4 }, 170);
    if (full.cytlus_items[0] != 170 || full.cytlus_items[1] != 170 || full.cytlus_items[2] != 170 || full.cytlus_items[3] != 170) {
        return 1;
    }
    fill((cytlus_slice_0){ .cytlus_data = full.cytlus_items, .cytlus_len = 4 }, 0);
    if (full.cytlus_items[0] != 0 || full.cytlus_items[1] != 0 || full.cytlus_items[2] != 0 || full.cytlus_items[3] != 0) {
        return 2;
    }
    fill((cytlus_slice_0){ .cytlus_data = full.cytlus_items, .cytlus_len = 4 }, 255);
    if (full.cytlus_items[0] != 255 || full.cytlus_items[1] != 255 || full.cytlus_items[2] != 255 || full.cytlus_items[3] != 255) {
        return 3;
    }
    cytlus_array_u8_4 frame = { { 90, 12, 34, 99 } };
    fill((cytlus_temp9 = &frame, cytlus_temp14 = 4u, cytlus_temp10 = 1, cytlus_temp11 = 3, (cytlus_temp10 < 0 || cytlus_temp11 < 0) ? cytlus_trap() : (void)0, cytlus_temp12 = cytlus_temp10, cytlus_temp13 = cytlus_temp11, (cytlus_temp12 > cytlus_temp13 || cytlus_temp13 > cytlus_temp14) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp9->cytlus_items + cytlus_temp12, .cytlus_len = cytlus_temp13 - cytlus_temp12 }), 255);
    if (frame.cytlus_items[0] != 90 || frame.cytlus_items[1] != 255 || frame.cytlus_items[2] != 255 || frame.cytlus_items[3] != 99) {
        return 4;
    }
    fill_via_slice((cytlus_slice_0){ .cytlus_data = frame.cytlus_items, .cytlus_len = 4 }, 77, 11);
    if (frame.cytlus_items[0] != 11 || frame.cytlus_items[1] != 77 || frame.cytlus_items[2] != 77 || frame.cytlus_items[3] != 99) {
        return 5;
    }
    fill_whole_slice((cytlus_slice_0){ .cytlus_data = frame.cytlus_items, .cytlus_len = 4 }, 55);
    if (frame.cytlus_items[0] != 55 || frame.cytlus_items[1] != 55 || frame.cytlus_items[2] != 55 || frame.cytlus_items[3] != 55) {
        return 6;
    }
    cytlus_array_u8_4 fixed = { { 10, 20, 30, 40 } };
    fill((cytlus_temp9 = &fixed, cytlus_temp14 = 4u, cytlus_temp10 = 0, cytlus_temp11 = 0, (cytlus_temp10 < 0 || cytlus_temp11 < 0) ? cytlus_trap() : (void)0, cytlus_temp12 = cytlus_temp10, cytlus_temp13 = cytlus_temp11, (cytlus_temp12 > cytlus_temp13 || cytlus_temp13 > cytlus_temp14) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp9->cytlus_items + cytlus_temp12, .cytlus_len = cytlus_temp13 - cytlus_temp12 }), 255);
    fill((cytlus_temp9 = &fixed, cytlus_temp14 = 4u, cytlus_temp10 = 2, cytlus_temp11 = 2, (cytlus_temp10 < 0 || cytlus_temp11 < 0) ? cytlus_trap() : (void)0, cytlus_temp12 = cytlus_temp10, cytlus_temp13 = cytlus_temp11, (cytlus_temp12 > cytlus_temp13 || cytlus_temp13 > cytlus_temp14) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp9->cytlus_items + cytlus_temp12, .cytlus_len = cytlus_temp13 - cytlus_temp12 }), 255);
    fill((cytlus_temp9 = &fixed, cytlus_temp14 = 4u, cytlus_temp10 = 4, cytlus_temp11 = 4, (cytlus_temp10 < 0 || cytlus_temp11 < 0) ? cytlus_trap() : (void)0, cytlus_temp12 = cytlus_temp10, cytlus_temp13 = cytlus_temp11, (cytlus_temp12 > cytlus_temp13 || cytlus_temp13 > cytlus_temp14) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp9->cytlus_items + cytlus_temp12, .cytlus_len = cytlus_temp13 - cytlus_temp12 }), 255);
    if (fixed.cytlus_items[0] != 10 || fixed.cytlus_items[1] != 20 || fixed.cytlus_items[2] != 30 || fixed.cytlus_items[3] != 40) {
        return 7;
    }
    cytlus_array_u8_4 window = { { 90, 0, 0, 99 } };
    {
        cytlus_temp15 = 0;
        cytlus_temp16 = 256;
        cytlus_temp17 = (i32)1;
        while (cytlus_temp17 > 0 ? cytlus_temp15 < cytlus_temp16 : cytlus_temp15 > cytlus_temp16) {
            cytlus_temp18 = cytlus_temp15;
            (void)cytlus_temp18;
            {
                const u8 b = cytlus_cast_i32_to_u8(cytlus_temp18);
                fill((cytlus_temp9 = &window, cytlus_temp14 = 4u, cytlus_temp10 = 1, cytlus_temp11 = 3, (cytlus_temp10 < 0 || cytlus_temp11 < 0) ? cytlus_trap() : (void)0, cytlus_temp12 = cytlus_temp10, cytlus_temp13 = cytlus_temp11, (cytlus_temp12 > cytlus_temp13 || cytlus_temp13 > cytlus_temp14) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp9->cytlus_items + cytlus_temp12, .cytlus_len = cytlus_temp13 - cytlus_temp12 }), b);
                if (window.cytlus_items[0] != 90 || window.cytlus_items[1] != b || window.cytlus_items[2] != b || window.cytlus_items[3] != 99) {
                    return 8;
                }
            }
            if (cytlus_temp17 > 0) {
                if (cytlus_temp15 > INT32_MAX - cytlus_temp17) { break; }
            } else {
                if (cytlus_temp15 < INT32_MIN - cytlus_temp17) { break; }
            }
            cytlus_temp15 = (i32)(cytlus_temp15 + cytlus_temp17);
        }
    }
    return 0;
}

static void fill(cytlus_slice_0 data, u8 value) {
    u8 *cytlus_temp23;
    i64 cytlus_temp24;
    i64 cytlus_temp25;
    i64 cytlus_temp26;
    i64 cytlus_temp27;

    {
        cytlus_temp24 = 0;
        cytlus_temp25 = data.cytlus_len;
        cytlus_temp26 = (i64)1;
        while (cytlus_temp26 > 0 ? cytlus_temp24 < cytlus_temp25 : cytlus_temp24 > cytlus_temp25) {
            cytlus_temp27 = cytlus_temp24;
            (void)cytlus_temp27;
            {
                cytlus_temp23 = &data.cytlus_data[cytlus_index_i64(cytlus_temp27, data.cytlus_len)], (*cytlus_temp23) = value;
            }
            if (cytlus_temp26 > 0) {
                if (cytlus_temp24 > INT64_MAX - cytlus_temp26) { break; }
            } else {
                if (cytlus_temp24 < INT64_MIN - cytlus_temp26) { break; }
            }
            cytlus_temp24 = (i64)(cytlus_temp24 + cytlus_temp26);
        }
    }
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
