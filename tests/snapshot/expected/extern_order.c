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
static i32 normal_step(i32 expected);
static i32 normal_pack(i32 a, i32 b, i32 c);
static i32 cytlus_entry_body(void);
extern i32 c_step(i32 expected);
extern i32 c_pack(i32 a, i32 b, i32 c);
extern i32 c_count(void);

static i32 normal_step(i32 expected) {
    return c_step(expected);
}

static i32 normal_pack(i32 a, i32 b, i32 c) {
    return c_pack(a, b, c);
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;

    if ((cytlus_temp0 = c_step(1), cytlus_temp1 = normal_step(2), c_pack(cytlus_temp0, cytlus_temp1, c_step(3))) != 4) {
        return 1;
    }
    if (c_count() != 4) {
        return 2;
    }
    if ((cytlus_temp0 = normal_step(5), cytlus_temp1 = c_step(6), normal_pack(cytlus_temp0, cytlus_temp1, normal_step(7))) != 8) {
        return 3;
    }
    if (c_count() != 8) {
        return 4;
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
