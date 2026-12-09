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
void export_exit(void);
extern void c_exit_seven(void);
extern void c_after(void);

void export_exit(void) {
    c_exit_seven();
    c_after();
}
