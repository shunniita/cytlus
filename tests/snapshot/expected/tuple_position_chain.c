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
typedef struct cytlus_tuple_0 {
    i32 cytlus_element_0;
    bool cytlus_element_1;
} cytlus_tuple_0;

typedef struct cytlus_tuple_1 {
    cytlus_tuple_0 cytlus_element_0;
    cytlus_tuple_0 cytlus_element_1;
} cytlus_tuple_1;

// Function Prototypes
static i32 cytlus_entry_body(void);

static i32 cytlus_entry_body(void) {
    cytlus_tuple_1 cytlus_temp0;
    cytlus_tuple_0 cytlus_temp1;
    cytlus_tuple_0 cytlus_temp2;

    const cytlus_tuple_1 p = (cytlus_temp0.cytlus_element_0 = (cytlus_temp1.cytlus_element_0 = 17, cytlus_temp1.cytlus_element_1 = false, cytlus_temp1), cytlus_temp0.cytlus_element_1 = (cytlus_temp2.cytlus_element_0 = 42, cytlus_temp2.cytlus_element_1 = true, cytlus_temp2), cytlus_temp0);
    if (p.cytlus_element_0.cytlus_element_1 || !p.cytlus_element_1.cytlus_element_1 || p.cytlus_element_0.cytlus_element_0 != 17) {
        return 1;
    }
    return p.cytlus_element_1.cytlus_element_0;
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
