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
typedef struct Ints {
    i8 a;
    i16 b;
    i32 c;
    i64 d;
} Ints;

typedef struct Flags {
    bool x;
    bool y;
    bool z;
} Flags;

typedef struct PadBoolI32 {
    bool f;
    i32 v;
} PadBoolI32;

typedef struct Inner {
    u8 a;
    i32 b;
} Inner;

typedef struct Outer {
    bool f;
    Inner inner;
    i64 tail;
} Outer;

// Function Prototypes
Ints rt_ints(Ints v);
Flags rt_flags(Flags v);
PadBoolI32 rt_pad(PadBoolI32 v);
Outer rt_outer(Outer v);
extern Ints c_bump_ints(Ints v);
extern Flags c_flip_flags(Flags v);
extern PadBoolI32 c_bump_pad(PadBoolI32 v);
extern Outer c_bump_outer(Outer v);

Ints rt_ints(Ints v) {
    return c_bump_ints(v);
}

Flags rt_flags(Flags v) {
    return c_flip_flags(v);
}

PadBoolI32 rt_pad(PadBoolI32 v) {
    return c_bump_pad(v);
}

Outer rt_outer(Outer v) {
    return c_bump_outer(v);
}
