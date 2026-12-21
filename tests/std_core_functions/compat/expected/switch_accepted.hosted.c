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
static inline i32 cytlus_cast_i16_to_i32(i16 cytlus_value) {
    return (i32)cytlus_value;
}

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Struct Definitions
typedef struct cytlus_generic_struct_0 {
    i32 value;
} cytlus_generic_struct_0;

typedef struct cytlus_generic_struct_1 {
    i16 value;
} cytlus_generic_struct_1;

typedef struct cytlus_array_bool_2 {
    bool cytlus_items[2];
} cytlus_array_bool_2;

typedef struct cytlus_generic_struct_2 {
    cytlus_array_bool_2 value;
} cytlus_generic_struct_2;

// Function Prototypes
static i32 read(cytlus_generic_struct_0 slot);
static i32 cytlus_entry_body(void);

static i32 read(cytlus_generic_struct_0 slot) {
    return slot.value;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp0;

    const cytlus_generic_struct_1 narrow = (cytlus_generic_struct_1){ .value = 21 };
    const cytlus_array_bool_2 flags = { { true, false } };
    const cytlus_generic_struct_2 local = (cytlus_generic_struct_2){ .value = flags };
    if (local.value.cytlus_items[0]) {
        return cytlus_temp0 = read((cytlus_generic_struct_0){ .value = 21 }), cytlus_checked_add_i32(cytlus_temp0, cytlus_cast_i16_to_i32(narrow.value));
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

