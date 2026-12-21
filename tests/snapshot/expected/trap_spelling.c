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

// String Support
typedef struct cytlus_str { const unsigned char *cytlus_bytes; i64 cytlus_len; } cytlus_str;

// Function Prototypes
static cytlus_str cytlus_cytlus_trap_handler(void);
static i32 cytlus_entry_body(void);

static cytlus_str cytlus_cytlus_trap_handler(void) {
    return (cytlus_str){ (const unsigned char *)"void cytlus_trap_handler(void);", 31 };
}

static i32 cytlus_entry_body(void) {
    const cytlus_str spelling = cytlus_cytlus_trap_handler();
    if (spelling.cytlus_len == 31) {
        return 42;
    }
    return 1;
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
