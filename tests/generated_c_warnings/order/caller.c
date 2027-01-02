#include <stdint.h>
#include <string.h>

void note(int64_t value);
int run_case(const char *name);

int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { in_order(); return 0; }
    if (strcmp(name, "bounds") == 0) { overflow(); return 93; }
    return 97;
}
