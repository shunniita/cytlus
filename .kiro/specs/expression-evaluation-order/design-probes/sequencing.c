/* Handwritten design probe, not cyanc output or an implementation test. */
#include <stdio.h>
#include <string.h>

typedef struct { int items[2]; } Row;
typedef struct { int a; int b; Row row; } Box;
static char trace[128];
static unsigned used;
static int mark(char c, int value) { trace[used++] = c; trace[used] = '\0'; return value; }
static int check(const char *expected) {
    int ok = strcmp(trace, expected) == 0;
    if (!ok) { fprintf(stderr, "expected %s got %s\n", expected, trace); }
    used = 0; trace[0] = '\0'; return ok;
}
static int consume(int a, int b) { return mark('C', a + b); }
static Row row_value(char c) { Row r = {{3, 4}}; mark(c, 0); return r; }
static int consume_rows(Row a, Row b) { return mark('C', a.items[0] + b.items[0]); }
static Box make_box(void) { Box b = {1, 2, {{3, 4}}}; mark('R', 0); return b; }
static int recurse(int n) {
    int held;
    if (n == 0) { return 1; }
    return (held = mark('A', n), held + recurse(n - 1));
}
static int guarded_loop(int flag) {
    while (1) { if (!flag) { break; } }
    return 17;
}
int main(int argc, char **argv) {
    (void)argv;
    if (argc > 1) {
        fputs("entered dynamic loop\n", stderr);
        fflush(stderr);
        return guarded_loop(argc > 1);
    }
    if (guarded_loop(0) != 17) { return 13; }
    int left, i, j, result, *place;
    Row first, second;
    Box built, root;
    Row matrix[2] = {{{1, 2}}, {{3, 4}}};
    result = (left = mark('A', 1), consume(left, mark('B', 2)));
    if (result != 3 || !check("ABC")) { return 1; }
    first = (first.items[0] = mark('A', 3), first.items[1] = mark('B', 4), first);
    if (first.items[0] != 3 || !check("AB")) { return 2; }
    built = (built.b = mark('B', 2), built.a = mark('A', 1), built.row = row_value('V'), built);
    if (built.a != 1 || !check("BAV")) { return 3; }
    /* Sequence prefixes surround the complete access; no (comma-result).array. */
    result = (root = make_box(), i = mark('I', 1), root.row.items[i]);
    if (result != 4 || !check("RI")) { return 4; }
    result = (i = mark('I', 1), matrix[i].items[mark('J', 0)]);
    if (result != 3 || !check("IJ")) { return 5; }
    (i = mark('I', 1), j = mark('J', 0), place = &matrix[i].items[j], *place = mark('V', 9));
    if (matrix[1].items[0] != 9 || !check("IJV")) { return 6; }
    result = (first = row_value('A'), second = row_value('B'), consume_rows(first, second));
    if (result != 6 || !check("ABC")) { return 7; }
    result = 0 && (left = mark('X', 1), consume(left, mark('Y', 1)));
    if (result != 0 || !check("")) { return 8; }
    result = 1 || (left = mark('X', 1), consume(left, mark('Y', 1)));
    if (result != 1 || !check("")) { return 9; }
    i = 0;
    while (1) {
        if (!(left = mark('C', i), left < 2)) { break; }
        mark('B', 0); ++i;
    }
    if (!check("CBCBC")) { return 10; }
    if (recurse(3) != 7 || !check("AAA")) { return 11; }
    /* Const is on the destination, while assembly writes only private backing. */
    {
        const Box value = (built.b = mark('B', 2), built.a = mark('A', 1), built.row = row_value('V'), built);
        if (value.row.items[1] != 4 || !check("BAV")) { return 12; }
    }
    puts("PASS 13 sequencing probes");
    return 0;
}
