
#include <string.h>
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { fixed_case(1); fixed_case(1); return 0; }
    if (strcmp(name, "full") == 0) { fixed_case(0); return 0; }
    if (strcmp(name, "bounds") == 0) { stop_case(0); return 93; }
    if (strcmp(name, "foreign") == 0) { stop_case(1); return 94; }
#if CYTLUS_TEST_HOSTED
    if (strncmp(name, "heap", 4) == 0) {
        /* 3回目の確保は 2 から 4 への倍増、4回目は必要数の 3。 */
        if (strcmp(name, "heap-double") == 0) { test_fail_mask = 4; }
        if (strcmp(name, "heap-both") == 0) { test_fail_mask = 12; }
        heap_case();
        note(test_attempts);
        note(test_allocations);
        note(test_releases);
        return 0;
    }
#endif
    return 97;
}
