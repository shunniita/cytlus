#include <stdint.h>
#include <stdbool.h>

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
void cytlus_trap_handler(void);
static void cytlus_trap(void) { cytlus_trap_handler(); for (;;) {} }

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}
static inline i32 cytlus_checked_sub_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs < INT32_MIN + rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs > INT32_MAX + rhs) { cytlus_trap(); }
    return (i32)(lhs - rhs);
}

// Struct Definitions
typedef struct cytlus_ClashData {
    i32 tag;
} cytlus_ClashData;

typedef struct ClashData {
    i32 tag;
} ClashData;

// Function Prototypes
i32 cytlus_clash_func(void);
i32 main(void);
i32 clash_func(void);
ClashData make_clash(i32 t);

i32 cytlus_clash_func(void) {
    return 10;
}

i32 main(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;

    const cytlus_ClashData local_data = (cytlus_ClashData){ .tag = 7 };
    const ClashData mod_data = make_clash(20);
    const i32 val = (cytlus_temp0 = (cytlus_temp1 = (cytlus_temp2 = cytlus_clash_func(), cytlus_checked_add_i32(cytlus_temp2, clash_func())), cytlus_checked_add_i32(cytlus_temp1, local_data.tag)), cytlus_checked_add_i32(cytlus_temp0, mod_data.tag));
    return cytlus_temp3 = val, cytlus_checked_sub_i32(cytlus_temp3, 100);
}

i32 clash_func(void) {
    return 100;
}

ClashData make_clash(i32 t) {
    return (ClashData){ .tag = t };
}

