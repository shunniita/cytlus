#include <stdint.h>

typedef struct Pair { int32_t x; int32_t y; } Pair;

int32_t order_run(void);
int32_t copy_independent(Pair v);
Pair copy_back(Pair v);

static int32_t log_value;

Pair c_mk(int32_t tag) {
    Pair p = { tag, tag * 10 };
    log_value = log_value * 10 + tag;
    return p;
}

/* Packs the three tags, so a swapped evaluation order changes the result. */
int32_t c_sum(Pair a, Pair b, Pair c) {
    if (a.y != a.x * 10 || b.y != b.x * 10 || c.y != c.x * 10) return -1;
    return a.x * 100 + b.x * 10 + c.x;
}

int32_t c_touch(Pair p) {
    p.x = -1;
    p.y = -2;
    return p.x;
}

int main(void) {
    int32_t rc = order_run();
    if (rc != 0) return 10 + rc;
    if (log_value != 123456) return 20;

    Pair orig = { 7, 8 };
    rc = copy_independent(orig);
    if (rc != 0) return 30 + rc;
    if (orig.x != 7 || orig.y != 8) return 40;
    Pair back = copy_back(orig);
    if (back.x != 7 || back.y != 55) return 41;
    if (orig.x != 7 || orig.y != 8) return 42;
    return 0;
}
