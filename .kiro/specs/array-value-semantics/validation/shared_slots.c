#include "probe_types.h"
#include <stdio.h>

/* Handwritten candidate output for the shared temporary slots in design.md.
   The counters and printf are test-oracle instrumentation, not Cyan features. */
static unsigned calls;

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "check failed at line %d: %s\n", __LINE__, #condition); \
        return 1; \
    } \
} while (0)

typedef struct Pair { i32 x; i32 y; cyan_array_i32_2 values; } Pair;

static Pair make_pair(i32 base)
{
    calls++;
    return (Pair){ .x = base, .y = base + 1, .values = { { base + 2, base + 3 } } };
}

static i32 is_zero(i32 v) { calls += 100; return v == 0; }

/* `(slot0 = make_pair(n), slot0.x) + rec(n - 1)`: every activation owns its slot. */
static i32 rec(i32 n)
{
    Pair slot0;
    if (n == 0) {
        return 0;
    }
    return (slot0 = make_pair(n), slot0.x) + rec(n - 1);
}

int main(void)
{
    /* Slots of one function: at most two Pair values live in one full expression. */
    Pair slot0;
    Pair slot1;
    cyan_array_i32_2 lit0;
    cyan_array_i32_2 xs = { { 1, 2 } };
    cyan_array_i32_2x2 m = { { { { 1, 2 } }, { { 3, 4 } } } };
    i32 a;
    i32 b;
    i32 total;
    i32 i;

    /* Separate statements share slot0. */
    a = (slot0 = make_pair(10), slot0.x);
    b = (slot0 = make_pair(20), slot0.y);
    CHECK(a == 10 && b == 21);

    /* Two chains of the same type in one full expression use distinct slots. */
    total = (slot0 = make_pair(30), slot0.x) + (slot1 = make_pair(40), slot1.y);
    CHECK(total == 71);

    /* Nested: the argument's chain gets the second slot, the outer chain the first. */
    a = (slot0 = make_pair((slot1 = make_pair(5), slot1.y)), slot0.values.cyan_items[1]);
    CHECK(a == 9);

    /* Loop condition and body are separate full expressions sharing slot0. */
    calls = 0;
    total = 0;
    i = 0;
    while ((slot0 = make_pair(i), slot0.x) < 3) {
        total += (slot0 = make_pair(i * 10), slot0.values.cyan_items[0]);
        i++;
    }
    CHECK(total == 36 && calls == 7);

    /* Short circuit: the right chain is not evaluated. */
    calls = 0;
    a = (slot0 = make_pair(1), slot0.x) == 0 && is_zero((slot1 = make_pair(2), slot1.x));
    CHECK(a == 0 && calls == 1);

    /* Recursion keeps each activation's slot. */
    CHECK(rec(4) == 10);

    /* Array literal assignments share lit0 and read the target before writing it. */
    (lit0.cyan_items[0] = xs.cyan_items[1], lit0.cyan_items[1] = xs.cyan_items[0], xs = lit0);
    CHECK(xs.cyan_items[0] == 2 && xs.cyan_items[1] == 1);
    (lit0.cyan_items[0] = xs.cyan_items[0] + 10, lit0.cyan_items[1] = xs.cyan_items[1] + 10, xs = lit0);
    CHECK(xs.cyan_items[0] == 12 && xs.cyan_items[1] == 11);
    m.cyan_items[1] = (lit0.cyan_items[0] = m.cyan_items[1].cyan_items[1],
                       lit0.cyan_items[1] = m.cyan_items[1].cyan_items[0], lit0);
    CHECK(m.cyan_items[1].cyan_items[0] == 4 && m.cyan_items[1].cyan_items[1] == 3);

    puts("shared slots: ok");
    return 0;
}
