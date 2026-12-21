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

static uint64_t cytlus_index_i64(int64_t index, uint64_t length) {
    if (index < 0 || (uint64_t)index >= length) { cytlus_trap(); }
    return (uint64_t)index;
}

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Struct Definitions
typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

typedef struct cytlus_array_i32_2x2x2 {
    cytlus_array_i32_2x2 cytlus_items[2];
} cytlus_array_i32_2x2x2;

// Function Prototypes
static i32 boom(void);
static i32 spin(void);
static i32 cytlus_entry_body(void);

static i32 boom(void) {
    i32 cytlus_temp0;

    const i32 maximum = 2147483647;
    return cytlus_temp0 = maximum, cytlus_checked_add_i32(cytlus_temp0, 1);
}

static i32 spin(void) {
    while (true) {
    }
    return 0;
}

static i32 cytlus_entry_body(void) {
    cytlus_array_i32_2 *cytlus_temp1;
    cytlus_array_i32_2x2 *cytlus_temp2;

    cytlus_array_i32_2x2x2 cube = { { { { { { 1, 2 } }, { { 3, 4 } } } }, { { { { 5, 6 } }, { { 7, 8 } } } } } };
    const cytlus_array_i32_2 row = { { 9, 10 } };
    cytlus_temp2 = &cube.cytlus_items[cytlus_index_i64(boom(), 2u)], cytlus_temp1 = &(*cytlus_temp2).cytlus_items[cytlus_index_i64(spin(), 2u)], (*cytlus_temp1) = row;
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
