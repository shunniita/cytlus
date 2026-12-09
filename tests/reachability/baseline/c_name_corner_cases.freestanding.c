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
typedef struct cytlus_Point {
    i32 x;
    i32 y;
} cytlus_Point;

typedef struct Status {
    i32 code;
} Status;

// Function Prototypes
i32 main(void);
i32 cytlus_area(void);
i32 ping(void);
Status make_status(i32 code);

i32 main(void) {
    i32 cytlus_temp0;
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    i32 cytlus_temp3;
    i32 cytlus_temp4;
    i32 cytlus_temp5;

    const i32 area = 2;
    const i32 Point = 3;
    const i32 cytlus_ping = 4;
    const i32 cytlus_Status = 5;
    const cytlus_Point p = (cytlus_Point){ .x = Point, .y = area };
    const Status s = make_status(cytlus_Status);
    return cytlus_temp0 = (cytlus_temp1 = (cytlus_temp2 = (cytlus_temp3 = (cytlus_temp4 = cytlus_area(), cytlus_checked_add_i32(cytlus_temp4, ping())), cytlus_checked_add_i32(cytlus_temp3, p.x)), cytlus_checked_add_i32(cytlus_temp2, p.y)), cytlus_checked_add_i32(cytlus_temp1, s.code)), cytlus_checked_sub_i32(cytlus_temp0, (cytlus_temp5 = cytlus_ping, cytlus_checked_sub_i32(cytlus_temp5, 1)));
}

i32 cytlus_area(void) {
    return 42;
}

i32 ping(void) {
    return 1;
}

Status make_status(i32 code) {
    return (Status){ .code = code };
}

