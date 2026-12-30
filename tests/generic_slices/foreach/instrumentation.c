
#include <string.h>
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { normal_case(); return 0; }
    if (strcmp(name, "values") == 0) { value_case(); return 0; }
    if (strcmp(name, "bounds") == 0) { stop_case(); return 93; }
    return 97;
}
