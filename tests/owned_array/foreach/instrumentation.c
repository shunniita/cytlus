
#include <string.h>
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { normal_case(); return 0; }
    if (strcmp(name, "bounds") == 0) { stop_case(); return 93; }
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
