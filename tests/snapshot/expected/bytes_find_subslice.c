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

typedef struct cytlus_array_u8_5 {
    u8 cytlus_items[5];
} cytlus_array_u8_5;

typedef struct cytlus_slice_0 {
    const u8 *cytlus_data;
    int64_t cytlus_len;
} cytlus_slice_0;

// Function Prototypes
static i32 cytlus_entry_body(void);
static cytlus_generic_enum_0 find(cytlus_slice_0 data, u8 needle);

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    const cytlus_array_u8_5 *cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    u64 cytlus_temp4;
    u64 cytlus_temp5;
    u64 cytlus_temp6;
    i32 cytlus_temp7;
    cytlus_generic_enum_0 cytlus_temp8;
    i64 cytlus_temp9;

    const cytlus_array_u8_5 buffer = { { 10, 65, 10, 66, 10 } };
    cytlus_temp8 = find((cytlus_temp1 = &buffer, cytlus_temp6 = 5u, cytlus_temp2 = 1, cytlus_temp3 = 4, (cytlus_temp2 < 0 || cytlus_temp3 < 0) ? cytlus_trap() : (void)0, cytlus_temp4 = cytlus_temp2, cytlus_temp5 = cytlus_temp3, (cytlus_temp4 > cytlus_temp5 || cytlus_temp5 > cytlus_temp6) ? cytlus_trap() : (void)0, (cytlus_slice_0){ .cytlus_data = cytlus_temp1->cytlus_items + cytlus_temp4, .cytlus_len = cytlus_temp5 - cytlus_temp4 }), 10);
    do {
        if (cytlus_temp8.cytlus_tag == UINT64_C(1)) {
            cytlus_temp9 = cytlus_temp8.cytlus_payload.cytlus_variant_1.cytlus_field_0;
            (void)cytlus_temp9;
            if (cytlus_temp9 == 1) {
                cytlus_temp7 = 0;
            } else {
                cytlus_temp7 = 1;
            }
            cytlus_temp0 = cytlus_temp7;
            break;
        }
        {
            cytlus_temp0 = 2;
            break;
        }
    } while (0);
    return cytlus_temp0;
}

static cytlus_generic_enum_0 find(cytlus_slice_0 data, u8 needle) {
    i64 cytlus_temp10;
    i64 cytlus_temp11;
    i64 cytlus_temp12;
    i64 cytlus_temp13;

    {
        cytlus_temp10 = 0;
        cytlus_temp11 = data.cytlus_len;
        cytlus_temp12 = (i64)1;
        while (cytlus_temp12 > 0 ? cytlus_temp10 < cytlus_temp11 : cytlus_temp10 > cytlus_temp11) {
            cytlus_temp13 = cytlus_temp10;
            (void)cytlus_temp13;
            {
                if (data.cytlus_data[cytlus_index_i64(cytlus_temp13, data.cytlus_len)] == needle) {
                    return (cytlus_generic_enum_0){ .cytlus_tag = UINT64_C(1), .cytlus_payload = { .cytlus_variant_1 = { .cytlus_field_0 = cytlus_temp13 } } };
                }
            }
            if (cytlus_temp12 > 0) {
                if (cytlus_temp10 > INT64_MAX - cytlus_temp12) { break; }
            } else {
                if (cytlus_temp10 < INT64_MIN - cytlus_temp12) { break; }
            }
            cytlus_temp10 = (i64)(cytlus_temp10 + cytlus_temp12);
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
