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

// Struct Definitions
typedef struct {
    u64 cytlus_tag;
    union {
        unsigned char cytlus_empty;
        struct {
            i64 cytlus_field_0;
        } cytlus_variant_1;
    } cytlus_payload;
} cytlus_generic_enum_0;

typedef struct cytlus_slice_0 {
    const u8 *cytlus_data;
    int64_t cytlus_len;
} cytlus_slice_0;

typedef struct cytlus_array_u8_5 {
    u8 cytlus_items[5];
} cytlus_array_u8_5;

typedef struct cytlus_array_u8_1 {
    u8 cytlus_items[1];
} cytlus_array_u8_1;

// Function Prototypes
static i64 first(cytlus_slice_0 data, u8 needle);
static i32 cytlus_entry_body(void);
static cytlus_generic_enum_0 find(cytlus_slice_0 data, u8 needle);

static i64 first(cytlus_slice_0 data, u8 needle) {
    cytlus_generic_enum_0 cytlus_temp0;
    i64 cytlus_temp1;

    return cytlus_temp0 = find(data, needle), cytlus_temp0.cytlus_tag == UINT64_C(1) ? (cytlus_temp1 = cytlus_temp0.cytlus_payload.cytlus_variant_1.cytlus_field_0, (void)cytlus_temp1, cytlus_temp1) : -1;
}

static i32 cytlus_entry_body(void) {
    const cytlus_array_u8_5 data = { { 0, 255, 7, 255, 128 } };
    if (first((cytlus_slice_0){ .cytlus_data = data.cytlus_items, .cytlus_len = 5 }, 0) != 0) {
        return 1;
    }
    if (first((cytlus_slice_0){ .cytlus_data = data.cytlus_items, .cytlus_len = 5 }, 255) != 1) {
        return 2;
    }
    if (first((cytlus_slice_0){ .cytlus_data = data.cytlus_items, .cytlus_len = 5 }, 128) != 4) {
        return 3;
    }
    if (first((cytlus_slice_0){ .cytlus_data = data.cytlus_items, .cytlus_len = 5 }, 42) != -1) {
        return 4;
    }
    const cytlus_array_u8_1 single = { { 42 } };
    if (first((cytlus_slice_0){ .cytlus_data = single.cytlus_items, .cytlus_len = 1 }, 42) != 0) {
        return 5;
    }
    return 0;
}

static cytlus_generic_enum_0 find(cytlus_slice_0 data, u8 needle) {
    i64 cytlus_temp2;
    i64 cytlus_temp3;
    i64 cytlus_temp4;
    i64 cytlus_temp5;

    {
        cytlus_temp2 = 0;
        cytlus_temp3 = data.cytlus_len;
        cytlus_temp4 = (i64)1;
        while (cytlus_temp4 > 0 ? cytlus_temp2 < cytlus_temp3 : cytlus_temp2 > cytlus_temp3) {
            cytlus_temp5 = cytlus_temp2;
            (void)cytlus_temp5;
            {
                if (data.cytlus_data[cytlus_index_i64(cytlus_temp5, data.cytlus_len)] == needle) {
                    return (cytlus_generic_enum_0){ .cytlus_tag = UINT64_C(1), .cytlus_payload = { .cytlus_variant_1 = { .cytlus_field_0 = cytlus_temp5 } } };
                }
            }
            if (cytlus_temp4 > 0) {
                if (cytlus_temp2 > INT64_MAX - cytlus_temp4) { break; }
            } else {
                if (cytlus_temp2 < INT64_MIN - cytlus_temp4) { break; }
            }
            cytlus_temp2 = (i64)(cytlus_temp2 + cytlus_temp4);
        }
    }
    return (cytlus_generic_enum_0){ .cytlus_tag = UINT64_C(0), .cytlus_payload = { .cytlus_empty = 0 } };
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
