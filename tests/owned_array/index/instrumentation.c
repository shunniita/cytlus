
#include <string.h>
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { normal_case(); return 0; }
    if (strcmp(name, "bounds") == 0) { stop_case(0, 2); return 93; }
    if (strcmp(name, "write") == 0) { stop_case(1, 3); return 93; }
    if (strcmp(name, "update") == 0) { stop_case(2, -1); return 93; }
    if (strcmp(name, "borrow") == 0) { stop_case(3, 4); return 93; }
    if (strcmp(name, "largest") == 0) { stop_case(4, 0); return 93; }
    if (strcmp(name, "cleared") == 0) { stop_case(5, 0); return 93; }
    if (strcmp(name, "inside") == 0) { stop_case(0, 1); stop_case(1, 0); return 0; }
#if CYTLUS_TEST_HOSTED
    if (strcmp(name, "heap") == 0) { heap_case(); note(test_allocations - test_releases); return 0; }
#endif
    return 97;
}
