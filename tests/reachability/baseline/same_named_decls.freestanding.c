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
static inline i32 cytlus_checked_mul_i32(i32 lhs, i32 rhs) {
    if (lhs > 0) {
        if (rhs > 0) { if (lhs > INT32_MAX / rhs) { cytlus_trap(); } }
        else { if (rhs < INT32_MIN / lhs) { cytlus_trap(); } }
    } else {
        if (rhs > 0) { if (lhs < INT32_MIN / rhs) { cytlus_trap(); } }
        else { if (lhs != 0 && rhs < INT32_MAX / lhs) { cytlus_trap(); } }
    }
    return (i32)(lhs * rhs);
}

// Struct Definitions
typedef struct Item {
    i32 id;
    i32 value;
} Item;

typedef struct cytlus_Item {
    i32 id;
    i32 value;
} cytlus_Item;

// Function Prototypes
i32 main(void);
Item make_item(i32 id, i32 value);
i32 compute(Item item);
cytlus_Item cytlus_make_item(i32 id, i32 value);
i32 cytlus_compute(cytlus_Item item);

i32 main(void) {
    i32 cytlus_temp0;

    const Item item_a = make_item(5, 7);
    const cytlus_Item item_b = cytlus_make_item(4, 10);
    const i32 res_a = compute(item_a);
    const i32 res_b = cytlus_compute(item_b);
    return cytlus_temp0 = res_a, cytlus_checked_add_i32(cytlus_temp0, res_b);
}

Item make_item(i32 id, i32 value) {
    return (Item){ .id = id, .value = value };
}

i32 compute(Item item) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;

    return cytlus_temp1 = item.id, cytlus_checked_add_i32(cytlus_temp1, (cytlus_temp2 = item.value, cytlus_checked_mul_i32(cytlus_temp2, 2)));
}

cytlus_Item cytlus_make_item(i32 id, i32 value) {
    return (cytlus_Item){ .id = id, .value = value };
}

i32 cytlus_compute(cytlus_Item item) {
    i32 cytlus_temp3;
    i32 cytlus_temp4;

    return cytlus_temp3 = (cytlus_temp4 = item.id, cytlus_checked_mul_i32(cytlus_temp4, 3)), cytlus_checked_add_i32(cytlus_temp3, item.value);
}

