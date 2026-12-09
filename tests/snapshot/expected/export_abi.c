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

// Function Prototypes
i8 export_i8(i8 value);
i16 export_i16(i16 value);
i32 export_i32(i32 value);
i64 export_i64(i64 value);
u8 export_u8(u8 value);
u16 export_u16(u16 value);
u32 export_u32(u32 value);
u64 export_u64(u64 value);
bool export_bool(bool value);
void export_explicit_unit(void);
void export_omitted_unit(void);
i32 export_zero(void);
extern void c_unit_mark(i32 value);

i8 export_i8(i8 value) {
    return value;
}

i16 export_i16(i16 value) {
    return value;
}

i32 export_i32(i32 value) {
    return value;
}

i64 export_i64(i64 value) {
    return value;
}

u8 export_u8(u8 value) {
    return value;
}

u16 export_u16(u16 value) {
    return value;
}

u32 export_u32(u32 value) {
    return value;
}

u64 export_u64(u64 value) {
    return value;
}

bool export_bool(bool value) {
    return !value;
}

void export_explicit_unit(void) {
    c_unit_mark(1);
}

void export_omitted_unit(void) {
    c_unit_mark(2);
}

i32 export_zero(void) {
    return 42;
}
