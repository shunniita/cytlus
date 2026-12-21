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

// Conversion Helpers
static inline u32 cytlus_cast_u32_to_char(u32 cytlus_value) {
    if (cytlus_value > (u32)0x10FFFF || (cytlus_value >= (u32)0xD800 && cytlus_value <= (u32)0xDFFF)) { cytlus_trap(); }
    return (u32)cytlus_value;
}

// Struct Definitions
typedef struct {
    u64 cytlus_tag;
    union {
        unsigned char cytlus_empty;
        struct {
            u32 cytlus_field_0;
        } cytlus_variant_1;
    } cytlus_payload;
} cytlus_generic_enum_0;

// Function Prototypes
static i32 check(u32 v);
static i32 cytlus_entry_body(void);
static cytlus_generic_enum_0 char_from_u32(u32 value);

static i32 check(u32 v) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    cytlus_generic_enum_0 cytlus_temp2;
    u32 cytlus_temp3;

    cytlus_temp2 = char_from_u32(v);
    do {
        if (cytlus_temp2.cytlus_tag == UINT64_C(1)) {
            cytlus_temp3 = cytlus_temp2.cytlus_payload.cytlus_variant_1.cytlus_field_0;
            (void)cytlus_temp3;
            if (cytlus_temp3 == v) {
                cytlus_temp1 = 1;
            } else {
                cytlus_temp1 = 99;
            }
            cytlus_temp0 = cytlus_temp1;
            break;
        }
        {
            cytlus_temp0 = 0;
            break;
        }
    } while (0);
    return cytlus_temp0;
}

static i32 cytlus_entry_body(void) {
    cytlus_generic_enum_0 cytlus_temp4;
    u32 cytlus_temp5;

    if (check(0) != 1) {
        return 1;
    }
    if (check(65) != 1) {
        return 2;
    }
    if (check(55295) != 1) {
        return 3;
    }
    if (check(55296) != 0) {
        return 4;
    }
    if (check(56319) != 0) {
        return 5;
    }
    if (check(57343) != 0) {
        return 6;
    }
    if (check(57344) != 1) {
        return 7;
    }
    if (check(1114111) != 1) {
        return 8;
    }
    if (check(1114112) != 0) {
        return 9;
    }
    if (check(4294967295) != 0) {
        return 10;
    }
    const u32 ok = (cytlus_temp4 = char_from_u32(12354), cytlus_temp4.cytlus_tag == UINT64_C(1) ? (cytlus_temp5 = cytlus_temp4.cytlus_payload.cytlus_variant_1.cytlus_field_0, (void)cytlus_temp5, cytlus_temp5) : 63);
    if (ok != 12354) {
        return 11;
    }
    return 0;
}

static cytlus_generic_enum_0 char_from_u32(u32 value) {
    if (value <= 1114111 && (value < 55296 || value > 57343)) {
        return (cytlus_generic_enum_0){ .cytlus_tag = UINT64_C(1), .cytlus_payload = { .cytlus_variant_1 = { .cytlus_field_0 = cytlus_cast_u32_to_char(value) } } };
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
