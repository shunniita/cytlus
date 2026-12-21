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

// Function Prototypes
static u32 pick(u32 v);
static i32 cytlus_entry_body(void);

static u32 pick(u32 v) {
    return v;
}

static i32 cytlus_entry_body(void) {
    const u32 c = cytlus_cast_u32_to_char(pick(1114112));
    if (c == 97) {
        return 1;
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
