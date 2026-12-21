#include <stdint.h>
#include <stdio.h>
#include <stdbool.h>
#include <stdlib.h>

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
typedef struct Pair {
    i32 x;
    i32 y;
} Pair;

// Function Prototypes
static Pair normal_mk(i32 tag);
i32 order_run(void);
i32 copy_independent(Pair v);
Pair copy_back(Pair v);
extern Pair c_mk(i32 tag);
extern i32 c_sum(Pair a, Pair b, Pair c);
extern i32 c_touch(Pair p);

static Pair normal_mk(i32 tag) {
    return c_mk(tag);
}

i32 order_run(void) {
    Pair cytlus_temp0;
    Pair cytlus_temp1;

    if ((cytlus_temp0 = c_mk(1), cytlus_temp1 = normal_mk(2), c_sum(cytlus_temp0, cytlus_temp1, c_mk(3))) != 123) {
        return 1;
    }
    if ((cytlus_temp0 = normal_mk(4), cytlus_temp1 = c_mk(5), c_sum(cytlus_temp0, cytlus_temp1, normal_mk(6))) != 456) {
        return 2;
    }
    return 0;
}

i32 copy_independent(Pair v) {
    Pair w = v;
    w.x = 99;
    if (v.x == 99) {
        return 1;
    }
    if (c_touch(w) != -1) {
        return 2;
    }
    if (w.x != 99 || w.y != v.y) {
        return 3;
    }
    Pair a = c_mk(4);
    const Pair b = a;
    a.x = 9;
    if (b.x != 4 || b.y != 40) {
        return 4;
    }
    return 0;
}

Pair copy_back(Pair v) {
    Pair w = v;
    w.y = 55;
    return w;
}
