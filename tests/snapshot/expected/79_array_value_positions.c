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

static uint64_t cytlus_index_i64(int64_t index, uint64_t length) {
    if (index < 0 || (uint64_t)index >= length) { cytlus_trap(); }
    return (uint64_t)index;
}

// Struct Definitions
typedef struct cytlus_array_i32_2 {
    i32 cytlus_items[2];
} cytlus_array_i32_2;

typedef struct cytlus_array_i32_2x2 {
    cytlus_array_i32_2 cytlus_items[2];
} cytlus_array_i32_2x2;

typedef struct Box {
    cytlus_array_i32_2 values;
    cytlus_array_i32_2x2 grid;
} Box;

typedef struct Cell {
    cytlus_array_i32_2 payload;
    i32 marker;
} Cell;

typedef struct cytlus_array_Cell_2 {
    Cell cytlus_items[2];
} cytlus_array_Cell_2;

// Function Prototypes
static Box make(void);
static i32 index(void);
static i32 cytlus_entry_body(void);

static Box make(void) {
    return (Box){ .values = { { 7, 8 } }, .grid = { { { { 1, 2 } }, { { 3, 4 } } } } };
}

static i32 index(void) {
    return 1;
}

static i32 cytlus_entry_body(void) {
    Box cytlus_temp0;

    cytlus_array_i32_2 ys = { { 10, 20 } };
    cytlus_array_i32_2x2 repeated = { { ys, ys } };
    repeated.cytlus_items[0].cytlus_items[0] = 11;
    ys.cytlus_items[1] = 21;
    repeated.cytlus_items[1].cytlus_items[1] = 22;
    if (repeated.cytlus_items[0].cytlus_items[0] != 11 || repeated.cytlus_items[0].cytlus_items[1] != 20 || repeated.cytlus_items[1].cytlus_items[0] != 10 || repeated.cytlus_items[1].cytlus_items[1] != 22) {
        return 11;
    }
    if (ys.cytlus_items[0] != 10 || ys.cytlus_items[1] != 21) {
        return 12;
    }
    Box boxed = (Box){ .values = ys, .grid = { { { { 1, 2 } }, { { 3, 4 } } } } };
    boxed.values.cytlus_items[0] = 12;
    ys.cytlus_items[0] = 13;
    if (boxed.values.cytlus_items[0] != 12 || boxed.values.cytlus_items[1] != 21 || ys.cytlus_items[0] != 13) {
        return 13;
    }
    cytlus_array_i32_2 from_call = (cytlus_temp0 = make(), cytlus_temp0.values);
    cytlus_array_i32_2 from_grid_call = (cytlus_temp0 = make(), cytlus_temp0.grid.cytlus_items[cytlus_index_i64(index(), 2u)]);
    from_call.cytlus_items[0] = 31;
    from_grid_call.cytlus_items[1] = 41;
    if (from_call.cytlus_items[0] != 31 || from_call.cytlus_items[1] != 8 || from_grid_call.cytlus_items[0] != 3 || from_grid_call.cytlus_items[1] != 41) {
        return 14;
    }
    cytlus_array_i32_2x2 matrix = { { { { 50, 60 } }, { { 70, 80 } } } };
    cytlus_array_i32_2 row = matrix.cytlus_items[0];
    row.cytlus_items[0] = 51;
    matrix.cytlus_items[0].cytlus_items[1] = 61;
    if (row.cytlus_items[0] != 51 || row.cytlus_items[1] != 60 || matrix.cytlus_items[0].cytlus_items[0] != 50 || matrix.cytlus_items[0].cytlus_items[1] != 61) {
        return 15;
    }
    Box whole_source = (Box){ .values = { { 90, 91 } }, .grid = { { { { 1, 2 } }, { { 3, 4 } } } } };
    Box whole_copy = whole_source;
    whole_source.values.cytlus_items[0] = 92;
    whole_copy.grid.cytlus_items[1].cytlus_items[0] = 33;
    if (whole_copy.values.cytlus_items[0] != 90 || whole_copy.values.cytlus_items[1] != 91 || whole_source.values.cytlus_items[0] != 92) {
        return 18;
    }
    if (whole_source.grid.cytlus_items[1].cytlus_items[0] != 3 || whole_source.grid.cytlus_items[1].cytlus_items[1] != 4 || whole_copy.grid.cytlus_items[1].cytlus_items[0] != 33) {
        return 19;
    }
    cytlus_array_Cell_2 cells = { { (Cell){ .payload = { { 1, 2 } }, .marker = 3 }, (Cell){ .payload = { { 4, 5 } }, .marker = 6 } } };
    cytlus_array_Cell_2 copied_cells = cells;
    copied_cells.cytlus_items[0].payload.cytlus_items[0] = 9;
    copied_cells.cytlus_items[0].marker = 11;
    cells.cytlus_items[1].payload.cytlus_items[1] = 10;
    if (cells.cytlus_items[0].payload.cytlus_items[0] != 1 || cells.cytlus_items[0].marker != 3 || copied_cells.cytlus_items[1].payload.cytlus_items[1] != 5) {
        return 16;
    }
    if (copied_cells.cytlus_items[0].payload.cytlus_items[0] != 9 || copied_cells.cytlus_items[0].marker != 11 || cells.cytlus_items[1].payload.cytlus_items[1] != 10) {
        return 17;
    }
    return 79;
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
