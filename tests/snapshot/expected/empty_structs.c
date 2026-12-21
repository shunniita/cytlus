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
typedef struct Empty {
    unsigned char cytlus_empty_0;
} Empty;

typedef struct Another {
    unsigned char cytlus_empty_0;
} Another;

typedef struct cytlus_array_Empty_2 {
    Empty cytlus_items[2];
} cytlus_array_Empty_2;

typedef struct Packet {
    Empty empty;
    cytlus_array_Empty_2 items;
    i32 tag;
} Packet;

typedef struct Named {
    i32 cytlus_empty;
} Named;

typedef struct cytlus_array_Empty_2x2 {
    cytlus_array_Empty_2 cytlus_items[2];
} cytlus_array_Empty_2x2;

// Function Prototypes
static Empty make(void);
static Empty copy(Empty value);
static cytlus_array_Empty_2 row(Empty value);
static Empty select(bool flag, Empty value);
static i32 cytlus_entry_body(void);

static Empty make(void) {
    return (Empty){ 0 };
}

static Empty copy(Empty value) {
    return value;
}

static cytlus_array_Empty_2 row(Empty value) {
    cytlus_array_Empty_2 cytlus_temp0;

    return cytlus_temp0.cytlus_items[0] = value, cytlus_temp0.cytlus_items[1] = make(), cytlus_temp0;
}

static Empty select(bool flag, Empty value) {
    if (flag) {
        return value;
    } else {
        return make();
    }
}

static i32 cytlus_entry_body(void) {
    cytlus_array_Empty_2 cytlus_temp1;

    const Another cytlus_empty = (Another){ 0 };
    const Empty original = make();
    cytlus_array_Empty_2 items = { { original, copy(make()) } };
    items.cytlus_items[0] = select(true, original);
    items = row(items.cytlus_items[1]);
    cytlus_array_Empty_2x2 rows = { { items, row(make()) } };
    rows.cytlus_items[1] = rows.cytlus_items[0];
    Packet packet = (Packet){ .empty = make(), .items = rows.cytlus_items[1], .tag = 42 };
    const Packet saved = packet;
    packet.empty = copy(saved.empty);
    cytlus_temp1.cytlus_items[0] = make(), cytlus_temp1.cytlus_items[1] = original, packet.items = cytlus_temp1;
    packet.tag = 7;
    const Named named = (Named){ .cytlus_empty = saved.tag };
    if (named.cytlus_empty != 42) {
        return 1;
    }
    if (packet.tag != 7) {
        return 2;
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
