
#include <string.h>
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { normal_case(); return 0; }
    if (strcmp(name, "values") == 0) { value_case(); return 0; }
    if (strcmp(name, "elements") == 0) { element_case(); return 0; }
    if (strcmp(name, "order") == 0) { order_case(); return 0; }
    if (strcmp(name, "owners") == 0) { owner_case(); return 0; }
    if (strcmp(name, "bounds") == 0) { range_case(); return 93; }
    if (strcmp(name, "range-i32") == 0) { range_i32_case(); return 93; }
    if (strcmp(name, "index") == 0) { index_case(); return 93; }
    if (strcmp(name, "index-i32") == 0) { index_i32_case(); return 93; }
#if CYTLUS_TEST_HOSTED
    if (strcmp(name, "heap") == 0) {
        heap_case();
        note(test_allocations);
        note(test_releases);
        return 0;
    }
#endif
    return 97;
}
