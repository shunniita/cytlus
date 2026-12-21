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

// Arithmetic Helpers
static inline i32 cytlus_checked_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cytlus_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cytlus_trap(); }
    return (i32)(lhs + rhs);
}

// Wrapping Helpers
static inline u8 cytlus_wrapping_add_u8(u8 cytlus_wrapping_value, u8 cytlus_wrapping_rhs) {
    return (u8)(0u + (u64)cytlus_wrapping_value + (u64)cytlus_wrapping_rhs);
}

// Struct Definitions
typedef struct Counter {
    i32 value;
} Counter;

typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

// Function Prototypes
static cytlus_array_i32_2 pair(void);
static cytlus_array_i32_2 next(cytlus_array_i32_2 xs);
static u8 first(void);
static u8 second(void);
static i32 cytlus_entry_body(void);

static cytlus_array_i32_2 pair(void) {
    cytlus_array_i32_2 cytlus_temp0_0;

    return cytlus_temp0_0.cytlus_items[0] = 1, cytlus_temp0_0.cytlus_items[1] = 2, cytlus_temp0_0;
}

static cytlus_array_i32_2 next(cytlus_array_i32_2 xs) {
    i32 cytlus_temp1;
    i32 cytlus_temp2;
    cytlus_array_i32_2 cytlus_temp3;

    return cytlus_temp3.cytlus_items[0] = (cytlus_temp1 = xs.cytlus_items[0], cytlus_checked_add_i32(cytlus_temp1, 1)), cytlus_temp3.cytlus_items[1] = (cytlus_temp2 = xs.cytlus_items[1], cytlus_checked_add_i32(cytlus_temp2, 1)), cytlus_temp3;
}

static u8 first(void) {
    return 255;
}

static u8 second(void) {
    return 1;
}

static i32 cytlus_entry_body(void) {
    i32 cytlus_temp4;
    i32 cytlus_temp5;
    i32 cytlus_temp6;
    i32 cytlus_temp7;
    i32 cytlus_temp8;
    i32 cytlus_temp9;
    i32 cytlus_temp10;
    u8 cytlus_temp11;

    i32 count = 0;
    i32 last = 0;
    const i32 cytlus___counter = 10;
    i32 cytlus_temp0 = 0;
    {
        cytlus_array_i32_2 cytlus___counter_0 = pair();
        while (1) {
            if (!(count < 3)) {
                break;
            }
            {
                last = cytlus___counter_0.cytlus_items[0];
                const i32 cytlus___counter_0 = cytlus___counter;
                cytlus_temp0 = (cytlus_temp4 = cytlus_temp0, cytlus_checked_add_i32(cytlus_temp4, cytlus___counter_0));
                count = (cytlus_temp5 = count, cytlus_checked_add_i32(cytlus_temp5, 1));
            }
            cytlus___counter_0 = next(cytlus___counter_0);
        }
    }
    if (last != 3 || cytlus_temp0 != 30) {
        return 1;
    }
    i32 sum = 0;
    {
        Counter c = (Counter){ .value = 0 };
        while (1) {
            if (!(c.value < 2)) {
                break;
            }
            {
                {
                    i32 j = 0;
                    while (1) {
                        if (!(j < 2)) {
                            break;
                        }
                        {
                            i32 k = 0;
                            while (1) {
                                if (!(k < 2)) {
                                    break;
                                }
                                sum = (cytlus_temp8 = sum, cytlus_checked_add_i32(cytlus_temp8, 1));
                                k = (cytlus_temp9 = k, cytlus_checked_add_i32(cytlus_temp9, 1));
                            }
                        }
                        j = (cytlus_temp7 = j, cytlus_checked_add_i32(cytlus_temp7, 1));
                    }
                }
            }
            c.value = (cytlus_temp6 = c.value, cytlus_checked_add_i32(cytlus_temp6, 1));
        }
    }
    if (sum != 8) {
        return 2;
    }
    {
        u8 byte = (cytlus_temp11 = first(), cytlus_wrapping_add_u8(cytlus_temp11, second()));
        while (1) {
            if (!(byte < 2)) {
                break;
            }
            {
                sum = (cytlus_temp10 = sum, cytlus_checked_add_i32(cytlus_temp10, 1));
            }
            byte = cytlus_wrapping_add_u8(byte, second());
        }
    }
    if (sum != 10) {
        return 3;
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
