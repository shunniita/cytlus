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
    cytlus_array_i32_3 source = { { 10, 20, 30 } };
    cytlus_array_i32_3 inferred = source;
    source.cytlus_items[0] = 11;
    if (inferred.cytlus_items[0] != 10) {
        return 1;
    }
    inferred.cytlus_items[1] = 21;
    if (source.cytlus_items[1] != 20) {
        return 2;
    }
    cytlus_array_i32_3 typed = inferred;
    inferred.cytlus_items[2] = 31;
    typed.cytlus_items[0] = 12;
    if (typed.cytlus_items[0] != 12 || typed.cytlus_items[1] != 21 || typed.cytlus_items[2] != 30) {
        return 3;
    }
    if (inferred.cytlus_items[0] != 10 || inferred.cytlus_items[1] != 21 || inferred.cytlus_items[2] != 31) {
        return 4;
    }
    return 78;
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
