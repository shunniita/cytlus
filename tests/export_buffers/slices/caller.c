#include <string.h>

void note(int64_t value);
int64_t mark(int64_t value);
void seen(const int32_t *data, size_t n);
int run_case(const char *name);

static const int32_t *expected;

/* 渡した領域がそのまま届いたか、長さ0では NULL でないかを記録する。 */
void seen(const int32_t *data, size_t n) {
    note(n == 0 ? data != 0 : data == expected);
}

static void normal(void) {
    int32_t xs[4] = {7, -2, 9, 4}, to[3];
    uint8_t bytes[3];
    int i;

    expected = xs;
    note(sum(xs, 4));
    note(sum(xs, 1));
    note(sum(xs, 0));
    note(sum(xs + 4, 0));
    note(sum(0, 0));

    /* bytes と to は初期化せずに渡す。 */
    fill(3, bytes, 250);
    for (i = 0; i < 3; i++) { note(bytes[i]); }
    fill(0, 0, 1);
    swap_ends(xs, 4);
    for (i = 0; i < 4; i++) { note(xs[i]); }

    note(copied(3, to, 2, 3, xs));
    note(to[0]);
    note(to[1]);
    note(copied(3, to, 4, 3, xs));
    note(range(xs, 4).low);
    note(range(xs, 4).high);
    note(depth(xs, 4));
    note(narrow(4, xs, 100));
    note(called_from_cytlus());
    note(names(xs, 1, xs, 2, xs, 3, 1000));
}

int run_case(const char *name) {
    int32_t xs[2] = {1, 2}, to[2] = {0, 0};
    if (strcmp(name, "normal") == 0) { normal(); return 0; }
    note(7);
    if (strcmp(name, "bounds") == 0) { note(sum(0, 1)); return 93; }
    if (strcmp(name, "second-slice") == 0) { note(copied(1, to, 1, 2, 0)); return 93; }
    if (strcmp(name, "second-length") == 0) { note(copied(1, to, 2, -1, xs)); return 93; }
    if (strcmp(name, "narrow") == 0) { overflow_from_cytlus(); return 93; }
    return 97;
}
