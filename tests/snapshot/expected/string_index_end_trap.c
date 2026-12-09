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
static inline i32 cytlus_cast_u8_to_i32(u8 cytlus_value) {
    return (i32)cytlus_value;
}

// String Support
typedef struct cytlus_str { const unsigned char *cytlus_bytes; i64 cytlus_len; } cytlus_str;
static u8 cytlus_str_at_i64(cytlus_str cytlus_str_value, i64 cytlus_str_index) {
    if (cytlus_str_index < 0 || cytlus_str_index >= cytlus_str_value.cytlus_len) { cytlus_trap(); }
    return cytlus_str_value.cytlus_bytes[cytlus_str_index];
}

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    const cytlus_str text = (cytlus_str){ (const unsigned char *)"ab", 2 };
    const i64 at = text.cytlus_len;
    return cytlus_cast_u8_to_i32(cytlus_str_at_i64(text, at));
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
