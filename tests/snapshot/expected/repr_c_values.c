#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>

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
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}
static inline i64 cytlus_checked_sub_i64(i64 lhs, i64 rhs) {
    if (rhs > 0 && lhs < INT64_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT64_MAX + rhs) { cytlus_trap(); }
    return (i64)(lhs - rhs);
}

// Struct Definitions
typedef struct Ints {
    i8 a;
    i16 b;
    i32 c;
    i64 d;
} Ints;

typedef struct Uints {
    u8 a;
    u16 b;
    u32 c;
    u64 d;
} Uints;

typedef struct Flags {
    bool x;
    bool y;
    bool z;
} Flags;

typedef struct PadU8U64 {
    u8 a;
    u64 b;
} PadU8U64;

typedef struct PadBoolI32 {
    bool f;
    i32 v;
} PadBoolI32;

typedef struct Inner {
    u8 a;
    i32 b;
} Inner;

typedef struct Outer {
    bool f;
    Inner inner;
    i64 tail;
} Outer;

typedef struct Wide {
    i64 a;
    i64 b;
    i64 c;
} Wide;

// Function Prototypes
Ints make_ints(bool max);
bool check_ints(Ints v, bool max);
Uints make_uints(bool max);
bool check_uints(Uints v, bool max);
Flags make_flags(void);
bool check_flags(Flags v);
PadU8U64 make_pad_u8_u64(void);
bool check_pad_u8_u64(PadU8U64 v);
PadBoolI32 make_pad_bool_i32(void);
bool check_pad_bool_i32(PadBoolI32 v);
Outer make_outer(void);
bool check_outer(Outer v);
Wide make_wide(void);
bool check_wide(Wide v);

Ints make_ints(bool max) {
    i32 cytlus_temp0;
    i64 cytlus_temp1;
    Ints cytlus_temp6;

    if (max) {
        return (Ints){ .a = 127, .b = 32767, .c = 2147483647, .d = 9223372036854775807 };
    }
    return cytlus_temp6.a = -128, cytlus_temp6.b = -32768, cytlus_temp6.c = (cytlus_temp0 = -2147483647, cytlus_checked_sub_i32(cytlus_temp0, 1)), cytlus_temp6.d = (cytlus_temp1 = -9223372036854775807, cytlus_checked_sub_i64(cytlus_temp1, 1)), cytlus_temp6;
}

bool check_ints(Ints v, bool max) {
    i32 cytlus_temp2;
    i64 cytlus_temp3;

    if (max) {
        return v.a == 127 && v.b == 32767 && v.c == 2147483647 && v.d == 9223372036854775807;
    }
    return v.a == -128 && v.b == -32768 && v.c == (cytlus_temp2 = -2147483647, cytlus_checked_sub_i32(cytlus_temp2, 1)) && v.d == (cytlus_temp3 = -9223372036854775807, cytlus_checked_sub_i64(cytlus_temp3, 1));
}

Uints make_uints(bool max) {
    if (max) {
        return (Uints){ .a = 255, .b = 65535, .c = 4294967295, .d = UINT64_C(18446744073709551615) };
    }
    return (Uints){ .a = 0, .b = 0, .c = 0, .d = 0 };
}

bool check_uints(Uints v, bool max) {
    if (max) {
        return v.a == 255 && v.b == 65535 && v.c == 4294967295 && v.d == UINT64_C(18446744073709551615);
    }
    return v.a == 0 && v.b == 0 && v.c == 0 && v.d == 0;
}

Flags make_flags(void) {
    return (Flags){ .x = true, .y = false, .z = true };
}

bool check_flags(Flags v) {
    return v.x && !v.y && v.z;
}

PadU8U64 make_pad_u8_u64(void) {
    return (PadU8U64){ .a = 255, .b = UINT64_C(18446744073709551615) };
}

bool check_pad_u8_u64(PadU8U64 v) {
    return v.a == 255 && v.b == UINT64_C(18446744073709551615);
}

PadBoolI32 make_pad_bool_i32(void) {
    return (PadBoolI32){ .f = true, .v = -1234567 };
}

bool check_pad_bool_i32(PadBoolI32 v) {
    return v.f && v.v == -1234567;
}

Outer make_outer(void) {
    return (Outer){ .f = true, .inner = (Inner){ .a = 200, .b = -5 }, .tail = -9000000000 };
}

bool check_outer(Outer v) {
    return v.f && v.inner.a == 200 && v.inner.b == -5 && v.tail == -9000000000;
}

Wide make_wide(void) {
    i64 cytlus_temp4;

    return (Wide){ .a = (cytlus_temp4 = -9223372036854775807, cytlus_checked_sub_i64(cytlus_temp4, 1)), .b = 1, .c = 9223372036854775807 };
}

bool check_wide(Wide v) {
    i64 cytlus_temp5;

    return v.a == (cytlus_temp5 = -9223372036854775807, cytlus_checked_sub_i64(cytlus_temp5, 1)) && v.b == 1 && v.c == 9223372036854775807;
}
