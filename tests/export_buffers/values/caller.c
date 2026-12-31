#include <string.h>

void note(int64_t value);
int run_case(const char *name);

int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) {
        Point point = {3, 8};
        note(add(2, -5));
        point = mirrored(point);
        note(point.x);
        note(point.y);
        announce(-7);
        note(is_large(100));
        note(is_large(101));
        note(nth(2));
        return 0;
    }
    if (strcmp(name, "bounds") == 0) {
        note(nth(3));
        return 93;
    }
    return 97;
}
