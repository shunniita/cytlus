#include <stdint.h>
#include <stdbool.h>
#include <float.h>
#if FLT_RADIX != 2 || DBL_MANT_DIG != 53 || DBL_MIN_EXP != -1021 || DBL_MAX_EXP != 1024
#error "Cytlus f64 requires C double to be IEEE 754 binary64; see docs/LANGUAGE_SPEC.md#c-float-format"
#endif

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
void cytlus_trap_handler(void);
static void cytlus_trap(void) { cytlus_trap_handler(); for (;;) {} }

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Float Helpers
static inline double cytlus_float_div_f64(double lhs, double rhs) {
    if (rhs == 0.0) { cytlus_trap(); }
    volatile double result = lhs / rhs;
    return result;
}

// String Support
typedef struct cytlus_str { const unsigned char *cytlus_bytes; i64 cytlus_len; } cytlus_str;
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

// Struct Definitions
typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct Unused {
    cytlus_array_i32_2 values;
    cytlus_str label;
} Unused;

// Function Prototypes
i32 main(void);
i32 cytlus_value(void);
i32 identity(i32 value);
i32 external(void);
i32 checked(i32 value);
bool compare(cytlus_str left, cytlus_str right);
u8 index(cytlus_str text, i64 at);
f64 divide(f64 left, f64 right);
extern void record(i32 value);
extern i32 unavailable(i32 value);

i32 main(void) {
    const i32 value = cytlus_value();
    record(value);
    return value;
}

i32 cytlus_value(void) {
    return identity(23);
}

i32 identity(i32 value) {
    return value;
}

i32 external(void) {
    return unavailable(1);
}

i32 checked(i32 value) {
    i32 cytlus_temp0;

    return cytlus_temp0 = value, cytlus_checked_add_i32(cytlus_temp0, 1);
}

bool compare(cytlus_str left, cytlus_str right) {
    return cytlus_str_eq(left, right);
}

u8 index(cytlus_str text, i64 at) {
    return cytlus_str_at_i64(text, at);
}

f64 divide(f64 left, f64 right) {
    f64 cytlus_temp1;

    return cytlus_temp1 = left, cytlus_float_div_f64(cytlus_temp1, right);
}

