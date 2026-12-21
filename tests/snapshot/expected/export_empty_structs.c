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
typedef struct Empty {
    unsigned char cytlus_empty;
} Empty;

typedef struct cytlus_array_Empty_2 {
    Empty cytlus_items[2];
} cytlus_array_Empty_2;

typedef struct Packet {
    Empty empty;
    i32 tag;
    cytlus_array_Empty_2 items;
} Packet;

// Function Prototypes
static Empty mark(i32 value);
static Empty copy(Empty value);
i32 empty_struct_roundtrip(void);
extern i32 c_empty_step(i32 value);

static Empty mark(i32 value) {
    c_empty_step(value);
    return (Empty){ 0 };
}

static Empty copy(Empty value) {
    return value;
}

i32 empty_struct_roundtrip(void) {
    Packet cytlus_temp0;
    cytlus_array_Empty_2 cytlus_temp1;

    const Empty original = mark(1);
    cytlus_array_Empty_2 items = { { original, mark(2) } };
    items.cytlus_items[0] = copy(mark(3));
    const Packet packet = (cytlus_temp0.empty = mark(4), cytlus_temp0.tag = c_empty_step(5), cytlus_temp0.items = (cytlus_temp1.cytlus_items[0] = mark(6), cytlus_temp1.cytlus_items[1] = mark(7), cytlus_temp1), cytlus_temp0);
    copy(packet.empty);
    return packet.tag;
}
