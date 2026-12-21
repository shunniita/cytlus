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

// Function Prototypes
static bool lt(u32 a, u32 b);
static i32 cytlus_entry_body(void);

static bool lt(u32 a, u32 b) {
    return a < b;
}

static i32 cytlus_entry_body(void) {
    const u32 a = 97;
    const u32 b = 98;
    if (!(a < b)) {
        return 1;
    }
    if (!(a <= a)) {
        return 2;
    }
    if (!(b > a)) {
        return 3;
    }
    if (!(b >= b)) {
        return 4;
    }
    if (a == b) {
        return 5;
    }
    if (!(a != b)) {
        return 6;
    }
    if (!lt(55295, 57344)) {
        return 7;
    }
    if (!lt(65535, 65536)) {
        return 8;
    }
    if (!(lt(1114111, 1114111) == false)) {
        return 9;
    }
    if (!(1114111 > 12354)) {
        return 10;
    }
    if (!(12354 > 122)) {
        return 11;
    }
    if (0 != 0) {
        return 12;
    }
    if (!(0 < 32)) {
        return 13;
    }
    if (10 != 10) {
        return 14;
    }
    if (39 != 39) {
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
