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
typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct Box {
    cytlus_array_i32_2 values;
} Box;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    cytlus_array_i32_2 cytlus_temp0;

    cytlus_array_i32_2 xs = { { 1, 2 } };
    cytlus_array_i32_2 ys = { { 3, 4 } };
    xs = ys;
    ys.cytlus_items[0] = 7;
    xs.cytlus_items[1] = 8;
    if (xs.cytlus_items[0] != 3 || xs.cytlus_items[1] != 8 || ys.cytlus_items[0] != 7 || ys.cytlus_items[1] != 4) {
        return 21;
    }
    cytlus_temp0.cytlus_items[0] = xs.cytlus_items[1], cytlus_temp0.cytlus_items[1] = xs.cytlus_items[0], xs = cytlus_temp0;
    if (xs.cytlus_items[0] != 8 || xs.cytlus_items[1] != 3) {
        return 22;
    }
    cytlus_array_i32_2x2 matrix = { { { { 1, 2 } }, { { 3, 4 } } } };
    matrix.cytlus_items[0] = matrix.cytlus_items[0];
    cytlus_temp0.cytlus_items[0] = 5, cytlus_temp0.cytlus_items[1] = 6, matrix.cytlus_items[1] = cytlus_temp0;
    if (matrix.cytlus_items[0].cytlus_items[0] != 1 || matrix.cytlus_items[0].cytlus_items[1] != 2 || matrix.cytlus_items[1].cytlus_items[0] != 5 || matrix.cytlus_items[1].cytlus_items[1] != 6) {
        return 23;
    }
    Box boxed = (Box){ .values = { { 9, 10 } } };
    boxed.values = ys;
    ys.cytlus_items[1] = 11;
    if (boxed.values.cytlus_items[0] != 7 || boxed.values.cytlus_items[1] != 4 || ys.cytlus_items[1] != 11) {
        return 24;
    }
    return 80;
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
