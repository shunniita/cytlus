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
typedef struct cytlus_array_i32_3 {
    i32 cytlus_items[3];
} cytlus_array_i32_3;

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    cytlus_array_i32_3 arr = { { 1, 2, 3 } };
    arr.cytlus_items[0] = 100;
    return arr.cytlus_items[0];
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
