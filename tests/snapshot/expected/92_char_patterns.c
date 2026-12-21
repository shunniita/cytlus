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

// Struct Definitions
typedef struct Pair {
    u32 a;
    i32 b;
} Pair;

typedef struct {
    u64 cytlus_tag;
    union {
        unsigned char cytlus_empty;
        struct {
            u32 cytlus_field_0;
        } cytlus_variant_0;
    } cytlus_payload;
} cytlus_enum_Slot;

typedef struct {
    u64 cytlus_tag;
    union {
        unsigned char cytlus_empty;
        struct {
            u32 cytlus_field_0;
        } cytlus_variant_1;
    } cytlus_payload;
} cytlus_generic_enum_1;

typedef struct cytlus_tuple_0 {
    u32 cytlus_element_0;
    bool cytlus_element_1;
} cytlus_tuple_0;

typedef struct cytlus_tuple_1 {
    u32 cytlus_element_0;
    u32 cytlus_element_1;
} cytlus_tuple_1;

// Function Prototypes
static i32 literal(u32 c);
static i32 class(u32 c);
static i32 exhaustive(u32 c);
static i32 guarded(u32 c, bool on);
static i32 slot(cytlus_enum_Slot s);
static i32 pair(Pair p);
static i32 tuple(cytlus_tuple_0 t);
static i32 opt(cytlus_generic_enum_1 o);
static i32 first_lower(u32 c);
static i32 cytlus_entry_body(void);

static i32 literal(u32 c) {
    u32 cytlus_temp0;

    return cytlus_temp0 = c, cytlus_temp0 == 120 ? 1 : cytlus_temp0 == 12354 ? 2 : cytlus_temp0 == 128512 ? 3 : cytlus_temp0 == 0 ? 4 : 0;
}

static i32 class(u32 c) {
    u32 cytlus_temp1;

    return cytlus_temp1 = c, (cytlus_temp1 >= 48 && cytlus_temp1 < 58) ? 1 : (cytlus_temp1 >= 97 && cytlus_temp1 < 122) || (cytlus_temp1 >= 65 && cytlus_temp1 < 91) ? 2 : cytlus_temp1 == 122 ? 3 : (cytlus_temp1 >= 55295 && cytlus_temp1 < 57345) ? 4 : (cytlus_temp1 >= 65536 && cytlus_temp1 < 1114112) ? 5 : 6;
}

static i32 exhaustive(u32 c) {
    u32 cytlus_temp2;

    return cytlus_temp2 = c, cytlus_temp2 < 55296 ? 1 : 2;
}

static i32 guarded(u32 c, bool on) {
    u32 cytlus_temp3;

    return cytlus_temp3 = c, (cytlus_temp3 == 120) && (on) ? 1 : cytlus_temp3 == 120 ? 2 : ((cytlus_temp3 >= 97 && cytlus_temp3 < 103)) && (on) ? 3 : 4;
}

static i32 slot(cytlus_enum_Slot s) {
    cytlus_enum_Slot cytlus_temp4;

    return cytlus_temp4 = s, (cytlus_temp4.cytlus_tag == UINT64_C(0) && cytlus_temp4.cytlus_payload.cytlus_variant_0.cytlus_field_0 >= 97 && cytlus_temp4.cytlus_payload.cytlus_variant_0.cytlus_field_0 < 110) ? 1 : cytlus_temp4.cytlus_tag == UINT64_C(0) ? 2 : 3;
}

static i32 pair(Pair p) {
    Pair cytlus_temp5;

    return cytlus_temp5 = p, (cytlus_temp5.a == 113 && cytlus_temp5.b == 1) ? 1 : (cytlus_temp5.a >= 97 && cytlus_temp5.a < 113) ? 2 : 3;
}

static i32 tuple(cytlus_tuple_0 t) {
    cytlus_tuple_0 cytlus_temp6;

    return cytlus_temp6 = t, (((cytlus_temp6.cytlus_element_0 == 97) || (cytlus_temp6.cytlus_element_0 == 98)) && cytlus_temp6.cytlus_element_1) ? 1 : (cytlus_temp6.cytlus_element_0 >= 99 && cytlus_temp6.cytlus_element_0 < 102) ? 2 : !cytlus_temp6.cytlus_element_1 ? 3 : 4;
}

static i32 opt(cytlus_generic_enum_1 o) {
    cytlus_generic_enum_1 cytlus_temp7;

    return cytlus_temp7 = o, (cytlus_temp7.cytlus_tag == UINT64_C(1) && cytlus_temp7.cytlus_payload.cytlus_variant_1.cytlus_field_0 >= 128 && cytlus_temp7.cytlus_payload.cytlus_variant_1.cytlus_field_0 < 1114112) ? 1 : cytlus_temp7.cytlus_tag == UINT64_C(1) ? 2 : 3;
}

static i32 first_lower(u32 c) {
    u32 cytlus_temp8;

    cytlus_temp8 = c;
    if (!((cytlus_temp8 >= 97 && cytlus_temp8 < 123) || (cytlus_temp8 >= 65 && cytlus_temp8 < 91))) {
        return 7;
    }
    (void)cytlus_temp8;
    return 0;
}

static i32 cytlus_entry_body(void) {
    cytlus_tuple_0 cytlus_temp9;
    cytlus_tuple_0 cytlus_temp10;
    cytlus_tuple_0 cytlus_temp11;
    cytlus_tuple_0 cytlus_temp12;
    cytlus_tuple_1 cytlus_temp13;
    cytlus_tuple_1 cytlus_temp14;

    if (literal(120) != 1 || literal(12354) != 2 || literal(128512) != 3 || literal(0) != 4 || literal(121) != 0) {
        return 1;
    }
    if (class(53) != 1 || class(98) != 2 || class(81) != 2 || class(122) != 3) {
        return 2;
    }
    if (class(55295) != 4 || class(57344) != 4 || class(57345) != 6) {
        return 3;
    }
    if (class(65536) != 5 || class(1114111) != 5 || class(33) != 6) {
        return 4;
    }
    if (exhaustive(55295) != 1 || exhaustive(57344) != 2 || exhaustive(0) != 1) {
        return 5;
    }
    if (guarded(120, true) != 1 || guarded(120, false) != 2 || guarded(99, true) != 3 || guarded(99, false) != 4) {
        return 6;
    }
    if (slot((cytlus_enum_Slot){ .cytlus_tag = UINT64_C(0), .cytlus_payload = { .cytlus_variant_0 = { .cytlus_field_0 = 109 } } }) != 1 || slot((cytlus_enum_Slot){ .cytlus_tag = UINT64_C(0), .cytlus_payload = { .cytlus_variant_0 = { .cytlus_field_0 = 110 } } }) != 2 || slot((cytlus_enum_Slot){ .cytlus_tag = UINT64_C(1), .cytlus_payload = { .cytlus_empty = 0 } }) != 3) {
        return 7;
    }
    if (pair((Pair){ .a = 113, .b = 1 }) != 1 || pair((Pair){ .a = 112, .b = 9 }) != 2 || pair((Pair){ .a = 113, .b = 2 }) != 3) {
        return 8;
    }
    if (tuple((cytlus_temp9.cytlus_element_0 = 98, cytlus_temp9.cytlus_element_1 = true, cytlus_temp9)) != 1 || tuple((cytlus_temp10.cytlus_element_0 = 100, cytlus_temp10.cytlus_element_1 = false, cytlus_temp10)) != 2 || tuple((cytlus_temp11.cytlus_element_0 = 120, cytlus_temp11.cytlus_element_1 = false, cytlus_temp11)) != 3 || tuple((cytlus_temp12.cytlus_element_0 = 120, cytlus_temp12.cytlus_element_1 = true, cytlus_temp12)) != 4) {
        return 9;
    }
    if (opt((cytlus_generic_enum_1){ .cytlus_tag = UINT64_C(1), .cytlus_payload = { .cytlus_variant_1 = { .cytlus_field_0 = 128 } } }) != 1 || opt((cytlus_generic_enum_1){ .cytlus_tag = UINT64_C(1), .cytlus_payload = { .cytlus_variant_1 = { .cytlus_field_0 = 97 } } }) != 2 || opt((cytlus_generic_enum_1){ .cytlus_tag = UINT64_C(0), .cytlus_payload = { .cytlus_empty = 0 } }) != 3) {
        return 10;
    }
    if (first_lower(107) != 0 || first_lower(75) != 0 || first_lower(53) != 7 || first_lower(12354) != 7) {
        return 11;
    }
    cytlus_temp14 = (cytlus_temp13.cytlus_element_0 = 121, cytlus_temp13.cytlus_element_1 = 120, cytlus_temp13);
    if (!((cytlus_temp14.cytlus_element_0 == 121 && cytlus_temp14.cytlus_element_1 == 120))) {
        return 12;
    }
    (void)cytlus_temp14;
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
