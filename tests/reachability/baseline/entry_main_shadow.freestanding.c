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

// Struct Definitions
typedef struct Item {
    i32 main;
} Item;

// Function Prototypes
i32 main(void);
i32 echo(i32 main);
i32 local(void);

i32 main(void) {
    i32 cytlus_temp0;

    const Item item = (Item){ .main = 20 };
    return cytlus_temp0 = echo(item.main), cytlus_checked_add_i32(cytlus_temp0, local());
}

i32 echo(i32 main) {
    return main;
}

i32 local(void) {
    const i32 main = 22;
    return main;
}

