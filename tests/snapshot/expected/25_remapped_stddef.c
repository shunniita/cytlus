#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>
#include <stddef.h>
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
typedef char cytlus_size_fits_uintmax[(SIZE_MAX <= UINTMAX_MAX) ? 1 : -1];

// Runtime
static void cytlus_trap(void) { abort(); }

// Conversion Helpers
static inline int cytlus_cast_i32_to_c_int(i32 cytlus_value) {
    if ((intmax_t)cytlus_value < (intmax_t){ INT_MIN } || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t){ INT_MAX })) { cytlus_trap(); }
    return (int)cytlus_value;
}
static inline size_t cytlus_cast_i32_to_size_t(i32 cytlus_value) {
    if ((intmax_t)cytlus_value < (intmax_t){ 0 } || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t){ SIZE_MAX })) { cytlus_trap(); }
    return (size_t)cytlus_value;
}
static inline i32 cytlus_cast_c_int_to_i32(int cytlus_value) {
    if ((intmax_t)cytlus_value < (intmax_t){ INT32_MIN } || (cytlus_value > 0 && (uintmax_t)cytlus_value > (uintmax_t){ INT32_MAX })) { cytlus_trap(); }
    return (i32)cytlus_value;
}
static inline i32 cytlus_cast_size_t_to_i32(size_t cytlus_value) {
    if ((uintmax_t)cytlus_value > (uintmax_t){ INT32_MAX }) { cytlus_trap(); }
    return (i32)cytlus_value;
}

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Struct Definitions
typedef struct cytlus_max_align_t {
    i32 v;
} cytlus_max_align_t;

typedef struct cytlus_nullptr_t {
    i32 v;
} cytlus_nullptr_t;

// Function Prototypes
static i32 cytlus_offsetof(i32 cytlus_ptrdiff_t, i32 cytlus_wchar_t);
static i32 cytlus_unreachable(i32 n);
int take_stddef_param(i32 cytlus_size_t, size_t n);
static i32 cytlus_entry_body(void);

static i32 cytlus_offsetof(i32 cytlus_ptrdiff_t, i32 cytlus_wchar_t) {
    i32 cytlus_temp0;

    const i32 cytlus_size_t = (cytlus_temp0 = cytlus_ptrdiff_t, cytlus_checked_add_i32(cytlus_temp0, cytlus_wchar_t));
    return cytlus_size_t;
}

static i32 cytlus_unreachable(i32 n) {
    const size_t raw = cytlus_cast_i32_to_size_t(n);
    return cytlus_cast_size_t_to_i32(raw);
}

int take_stddef_param(i32 cytlus_size_t, size_t n) {
    i32 cytlus_temp1;

    const i32 cytlus_ptrdiff_t = cytlus_cast_size_t_to_i32(n);
    return cytlus_cast_i32_to_c_int((cytlus_temp1 = cytlus_size_t, cytlus_checked_add_i32(cytlus_temp1, cytlus_ptrdiff_t)));
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;
    i32 cytlus_temp5;

    const cytlus_max_align_t a = (cytlus_max_align_t){ .v = 10 };
    const cytlus_nullptr_t b = (cytlus_nullptr_t){ .v = 5 };
    const size_t c = cytlus_cast_i32_to_size_t(6);
    const int d = take_stddef_param(4, c);
    return cytlus_temp2 = (cytlus_temp3 = (cytlus_temp4 = (cytlus_temp5 = a.v, cytlus_checked_add_i32(cytlus_temp5, b.v)), cytlus_checked_add_i32(cytlus_temp4, cytlus_offsetof(4, 5))), cytlus_checked_add_i32(cytlus_temp3, cytlus_unreachable(8))), cytlus_checked_add_i32(cytlus_temp2, cytlus_cast_c_int_to_i32(d));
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
