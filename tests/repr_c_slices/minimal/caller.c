#include <string.h>

void note(int64_t value);
int run_case(const char *name);

/* どの関数の本体にも停止する処理がない。停止の入口は、C からの入口だけが使う。 */
int run_case(const char *name) {
    const Point points[2] = {{3, 4}, {5, 6}};
    if (strcmp(name, "normal") == 0) {
        note(accepts(points, 2));
        note(accepts(0, 0));
        note(inspect(&points[1]));
        return 0;
    }
    if (strcmp(name, "bounds") == 0) {
        note(accepts(0, 1));
        return 93;
    }
    if (strcmp(name, "null-reference") == 0) {
        note(inspect(0));
        return 93;
    }
    return 97;
}
