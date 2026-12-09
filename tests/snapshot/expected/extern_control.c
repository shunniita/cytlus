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
static i32 cytlus_entry_body(void);
extern bool c_touch(bool value);
extern bool c_next(void);
extern void c_body(void);
extern i32 c_count(void);
extern i32 c_bodies(void);
extern void c_reset(void);

static i32 cytlus_entry_body(void) {
    if (c_touch(false) && c_touch(true)) {
        return 1;
    }
    if (!(c_touch(true) || c_touch(false))) {
        return 2;
    }
    if (true && c_touch(false)) {
        return 3;
    }
    if (!(false || c_touch(true))) {
        return 4;
    }
    if (c_count() != 4) {
        return 5;
    }
    c_reset();
    if (c_touch(false)) {
        c_touch(true);
    } else {
        c_touch(false);
    }
    if (c_count() != 2) {
        return 6;
    }
    c_reset();
    while (1) {
        if (!(c_next())) {
            break;
        }
        c_body();
    }
    if (c_count() != 4 || c_bodies() != 3) {
        return 7;
    }
    c_reset();
    {
        while (1) {
            if (!(c_next())) {
                break;
            }
            {
            }
            c_body();
        }
    }
    if (c_count() != 4 || c_bodies() != 3) {
        return 8;
    }
    c_reset();
    while (1) {
        if (!(false && c_touch(true))) {
            break;
        }
        return 9;
    }
    if (c_count() != 0) {
        return 10;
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
