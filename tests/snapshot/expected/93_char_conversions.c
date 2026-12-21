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
static u32 code(u32 c);
static u32 widen(u8 b);
static u32 runtime(u32 v);
static i32 cytlus_entry_body(void);

static u32 code(u32 c) {
    return c;
}

static u32 widen(u8 b) {
    return (u32)b;
}

static u32 runtime(u32 v) {
    return cytlus_cast_u32_to_char(v);
}

static i32 cytlus_entry_body(void) {
    if (65 != 65) {
        return 1;
    }
    if (code(12354) != 12354) {
        return 2;
    }
    if (code(1114111) != 1114111) {
        return 3;
    }
    if (code(0) != 0) {
        return 4;
    }
    if (widen(65) != 65) {
        return 5;
    }
    if (widen(255) != 255) {
        return 6;
    }
    if (widen(0) != 0) {
        return 7;
    }
    if (cytlus_cast_u32_to_char(65) != 65) {
        return 8;
    }
    if (cytlus_cast_u32_to_char(12354) != 12354) {
        return 9;
    }
    if (cytlus_cast_u32_to_char(1114111) != 1114111) {
        return 10;
    }
    if (runtime(0) != 0) {
        return 11;
    }
    if (runtime(55295) != 55295) {
        return 12;
    }
    if (runtime(57344) != 57344) {
        return 13;
    }
    if (runtime(1114111) != 1114111) {
        return 14;
    }
    const u32 wide = 128512;
    if (cytlus_cast_u32_to_char(wide) != 128512) {
        return 15;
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
