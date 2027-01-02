#include <string.h>

void note(int64_t value);
void seen(const Flagged *items, uint32_t n);
void set_tag(Nested *item);
void copy_tag(Nested *items, size_t n);
int run_case(const char *name);

static const Flagged *lent;

/* 長さ1以上なら元の配列そのもの、長さ0なら NULL でないことだけを求める。 */
void seen(const Flagged *items, uint32_t n) {
    note(n);
    note(n > 0 ? items == lent : items != 0);
}

void set_tag(Nested *item) { item->tag = 31; }
void copy_tag(Nested *items, size_t n) { items[n - 1].tag = (int16_t)(items[0].tag + 1); }

static void values(void) {
    Nested a[3] = {{{1, 10}, 100}, {{2, 20}, 200}, {{3, 30}, 300}};
    Real r[2] = {{0.5f, 1}, {1.5f, 2}};
    note(scan(a, 3));
    note(scan(a, 1));
    note(scan(a, 0));
    note(scan(a + 3, 0));
    note(scan(0, 0));
    edit(a, 3);
    note(a[0].inner.a);
    note(a[0].inner.b);
    note(a[0].tag);
    note(a[1].tag);
    note(a[2].inner.b);
    note(a[2].tag);
    scale(r, 2);
    note((int64_t)(r[1].value * 10));
    note(r[1].count);
    note((int64_t)(r[0].value * 10));
}

static void kept(void) {
    static Flagged f[2];
    note(count_up(f, 2));
    note(count_up(f, 2));
    f[1].big = -100;
    f[0].ok = 0;
    note(count_up(f, 2));
    note(f[0].big);
    note(f[0].ok);
    lent = f;
    relay(f, 2);
    relay(f, 0);
    relay(0, 0);
}

/* どの配列も初期化せずに渡す。 */
static void uninitialized(void) {
    Nested filled[2], partly[2], untouched[2], again[2];
    fill_only(filled, 2);
    note(filled[1].inner.a);
    note(filled[1].inner.b);
    note(filled[1].tag);
    note(one_field(partly, 2));
    note(unread(untouched, 2));
    note(lend_again(again, 2));
}

int run_case(const char *name) {
    Flagged f[2] = {{1, 2, 3}, {0, 4, 5}};
    Real r[2] = {{0.5f, 1}, {1.5f, 2}};
    if (strcmp(name, "normal") == 0) {
        values();
        kept();
        note(pair(2, f, r, 2));
        note(from_cytlus(2));
        return 0;
    }
    if (strcmp(name, "uninitialized") == 0) { uninitialized(); return 0; }
    note(9);
    if (strcmp(name, "bounds") == 0) { note(scan(0, 1)); return 93; }
    if (strcmp(name, "negative") == 0) { note(pair(2, f, r, -1)); return 93; }
    if (strcmp(name, "second-null") == 0) { note(pair(2, f, 0, 2)); return 93; }
    if (strcmp(name, "too-long") == 0) { note(pair(9223372036854775808u, f, r, 2)); return 93; }
    if (strcmp(name, "narrow") == 0) { note(from_cytlus(256)); return 93; }
    return 97;
}
