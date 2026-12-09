#include "probe_types.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* exit and trace output are C-only oracles, not Cyan runtime operations.
   They avoid operating-system crash dialogs while discriminating order. */
static i32 first_stop(void)
{
    puts("outer");
    exit(71);
    return 0;
}

static i32 second_stop(void)
{
    puts("inner");
    exit(72);
    return 0;
}

static i32 index_ok(void)
{
    puts("index");
    return 0;
}

static cyan_array_i32_2 rhs_stop(void)
{
    const cyan_array_i32_2 result = { { 0, 0 } };
    puts("rhs");
    exit(73);
    return result;
}

int main(int argc, char **argv)
{
    cyan_array_i32_2x2x2 cube = {0};
    cyan_array_i32_2x2 *outer;
    cyan_array_i32_2 *inner;
    const cyan_array_i32_2 row = { { 1, 2 } };
    if (argc != 2) {
        return 2;
    }
    if (strcmp(argv[1], "outer") == 0) {
        outer = &cube.cyan_items[first_stop()],
        inner = &(*outer).cyan_items[second_stop()],
        *inner = row;
    } else if (strcmp(argv[1], "rhs") == 0) {
        outer = &cube.cyan_items[index_ok()],
        inner = &(*outer).cyan_items[index_ok()],
        *inner = rhs_stop();
    } else if (strcmp(argv[1], "reversed-control") == 0) {
        /* Deliberately wrong order: establishes the oracle distinguishes it. */
        (void)second_stop();
        (void)first_stop();
    } else {
        return 3;
    }
    return 4;
}
