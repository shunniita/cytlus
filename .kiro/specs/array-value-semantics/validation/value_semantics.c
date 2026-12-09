#include "probe_types.h"
#include <stdio.h>
#include <string.h>

/* Global counters, strings and output are test-oracle instrumentation.
   They are not proposed Cyan language features. */
static char trace[128];
static unsigned used;
static unsigned calls;

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "check failed at line %d: %s\n", __LINE__, #condition); \
        return 1; \
    } \
} while (0)

static void mark(char event)
{
    if (used + 1 < sizeof trace) {
        trace[used++] = event;
        trace[used] = '\0';
    }
}

static void reset(void)
{
    used = 0;
    calls = 0;
    trace[0] = '\0';
}

static Box make_box(i32 base)
{
    const Box result = {
        .grid = { { { { base, base + 1 } }, { { base + 2, base + 3 } } } },
        .leaves = { { { { { base + 4, base + 5 } } },
                       { { { base + 6, base + 7 } } } } },
        .index = 1
    };
    ++calls;
    mark('M');
    return result;
}

static Box pick_box(void)
{
    Box result = {0};
    ++calls;
    mark('P');
    result.index = 1;
    return result;
}

static i32 index_one(void)
{
    mark('I');
    return 1;
}

static i32 first_index(void)
{
    mark('F');
    return 0;
}

static i32 second_index(void)
{
    mark('G');
    return 1;
}

/* Each recursive invocation owns an automatic temporary of the same source
   occurrence. Recursion during index evaluation must preserve the outer one. */
static i32 recursive_index(i32 depth)
{
    Box temp;
    const cyan_array_i32_2 row =
        (temp = make_box(depth * 10),
         temp.grid.cyan_items[depth == 0 ? 0 : recursive_index(depth - 1)]);
    if (row.cyan_items[0] != depth * 10) {
        return 1;
    }
    return 0;
}

int main(void)
{
    cyan_array_i32_2 source = { { 1, 2 } };
    const cyan_array_i32_2 immutable = source;
    cyan_array_i32_2 copy = source;
    cyan_array_i32_2x2 repeated = { { source, source } };
    cyan_array_i32_2x2 grid = { { { { 1, 2 } }, { { 3, 4 } } } };
    cyan_array_i32_2x2x2 cube = { { grid, grid } };
    cyan_array_i32_2x2x2 cube_copy = cube;
    Leaf leaf = { .values = source };
    cyan_array_Leaf_2 leaves = { { leaf, leaf } };
    const Leaf immutable_leaf = { .values = source };
    cyan_array_i32_2 build;
    Box temp0;
    Box temp1;
    Box temp2;
    cyan_array_i32_2x2 *place0;
    cyan_array_i32_2 *place1;
    Leaf *place2;
    i32 iteration;

    copy.cyan_items[0] = 90;
    CHECK(copy.cyan_items[0] == 90);
    CHECK(source.cyan_items[0] == 1);
    source.cyan_items[1] = 80;
    CHECK(copy.cyan_items[1] == 2);
    CHECK(immutable.cyan_items[0] == 1 && immutable.cyan_items[1] == 2);
    repeated.cyan_items[0].cyan_items[0] = 70;
    CHECK(repeated.cyan_items[1].cyan_items[0] == 1);
    CHECK(source.cyan_items[0] == 1);
    build.cyan_items[0] = source.cyan_items[1], build.cyan_items[1] = source.cyan_items[0],
        source = build;
    CHECK(source.cyan_items[0] == 80 && source.cyan_items[1] == 1);
    grid.cyan_items[0] = grid.cyan_items[0];
    CHECK(grid.cyan_items[0].cyan_items[0] == 1);
    grid.cyan_items[0] = grid.cyan_items[1];
    grid.cyan_items[1].cyan_items[0] = 60;
    CHECK(grid.cyan_items[0].cyan_items[0] == 3);
    cube_copy.cyan_items[1].cyan_items[0].cyan_items[0] = 50;
    CHECK(cube_copy.cyan_items[1].cyan_items[0].cyan_items[0] == 50);
    CHECK(cube_copy.cyan_items[1].cyan_items[1].cyan_items[0] == 3);
    CHECK(cube.cyan_items[1].cyan_items[0].cyan_items[0] == 1);
    leaves.cyan_items[0].values.cyan_items[0] = 40;
    CHECK(leaves.cyan_items[1].values.cyan_items[0] == 1);
    CHECK(leaf.values.cyan_items[0] == 1);
    CHECK(immutable_leaf.values.cyan_items[1] == 2);
    {
        Box box = make_box(100);
        Box other = box;
        cyan_array_Box_2_1 boxes = { { box, box } };
        const cyan_array_Box_2 user_named = { .cyan_items = 7 };
        other.leaves.cyan_items[0].values.cyan_items[0] = 9;
        box.grid.cyan_items[0].cyan_items[0] = 8;
        CHECK(other.grid.cyan_items[0].cyan_items[0] == 100);
        CHECK(box.leaves.cyan_items[0].values.cyan_items[0] == 104);
        boxes.cyan_items[0].grid.cyan_items[0].cyan_items[0] = 6;
        CHECK(boxes.cyan_items[1].grid.cyan_items[0].cyan_items[0] == 100);
        CHECK(user_named.cyan_items == 7);
    }

    reset();
    {
        const cyan_array_i32_2 row =
            (temp0 = make_box(10), temp0.grid.cyan_items[index_one()]);
        CHECK(row.cyan_items[0] == 12 && row.cyan_items[1] == 13);
        CHECK(calls == 1 && strcmp(trace, "MI") == 0);
    }
    reset();
    {
        const cyan_array_i32_2 row =
            (temp0 = make_box(20),
             temp0.grid.cyan_items[(temp1 = pick_box(), temp1.index)]);
        CHECK(row.cyan_items[0] == 22 && row.cyan_items[1] == 23);
        CHECK(calls == 2 && strcmp(trace, "MP") == 0);
    }
    reset();
    {
        /* Initializer commas must not consume either comma expression.
           Separate occurrences use separate temporaries; sibling order is
           deliberately not asserted. */
        cyan_array_i32_2x2 two = { {
            (temp0 = make_box(30), temp0.grid.cyan_items[0]),
            (temp1 = make_box(40), temp1.grid.cyan_items[0])
        } };
        const Leaf from_call = {
            .values = (temp2 = make_box(50), temp2.grid.cyan_items[1])
        };
        CHECK(calls == 3);
        CHECK(two.cyan_items[0].cyan_items[0] == 30);
        CHECK(two.cyan_items[1].cyan_items[0] == 40);
        two.cyan_items[0].cyan_items[0] = 99;
        CHECK(two.cyan_items[1].cyan_items[0] == 40);
        CHECK(from_call.values.cyan_items[0] == 52);
    }

    reset();
    place0 = &cube.cyan_items[first_index()],
    place1 = &(*place0).cyan_items[second_index()],
    *place1 = (temp0 = make_box(60), temp0.grid.cyan_items[index_one()]);
    CHECK(strcmp(trace, "FGMI") == 0 && calls == 1);
    CHECK(cube.cyan_items[0].cyan_items[1].cyan_items[0] == 62);
    reset();
    place2 = &leaves.cyan_items[first_index()],
    (*place2).values = (temp0 = make_box(70), temp0.grid.cyan_items[index_one()]);
    CHECK(strcmp(trace, "FMI") == 0 && calls == 1);
    CHECK(leaves.cyan_items[0].values.cyan_items[0] == 72);
    reset();
    place1 = &grid.cyan_items[(temp1 = pick_box(), temp1.index)],
    *place1 = (temp0 = make_box(80), temp0.grid.cyan_items[0]);
    CHECK(strcmp(trace, "PM") == 0 && calls == 2);
    CHECK(grid.cyan_items[1].cyan_items[0] == 80);
    reset();
    {
        const cyan_array_i32_2 row =
            (temp0 = make_box((temp1 = make_box(7), temp1.index)),
             temp0.grid.cyan_items[0]);
        CHECK(row.cyan_items[0] == 1 && calls == 2);
    }

    reset();
    if (0 && (temp0 = make_box(90), temp0.index)) {
        return 5;
    }
    CHECK(calls == 0);
    iteration = 0;
    while ((temp0 = make_box(iteration),
            temp0.grid.cyan_items[0].cyan_items[0] < 3)) {
        ++iteration;
    }
    CHECK(iteration == 3 && calls == 4);

    reset();
    for (iteration = 0; iteration < 4; ++iteration) {
        const cyan_array_i32_2 row =
            (temp0 = make_box(iteration * 10), temp0.grid.cyan_items[index_one()]);
        CHECK(row.cyan_items[0] == iteration * 10 + 2);
    }
    CHECK(calls == 4 && strcmp(trace, "MIMIMIMI") == 0);
    reset();
    CHECK(recursive_index(3) == 0 && calls == 4);
    puts("value semantics: ok");
    return 0;
}
