#include <string.h>

void note(int64_t value);
int run_case(const char *name);

/* この関数の本体には停止する処理がない。停止の入口は、C からの入口だけが使う。 */
int run_case(const char *name) {
    int32_t value = 1;
    if (strcmp(name, "normal") == 0) {
        note(accepts(&value, 1));
        note(accepts(0, 0));
        return 0;
    }
    if (strcmp(name, "bounds") == 0) {
        note(accepts(0, 1));
        return 93;
    }
    return 97;
}
