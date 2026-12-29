
#include <string.h>
int run_case(const char *name);
int run_case(const char *name) {
    /* 使用を終えた領域は、次の呼び出しでも最大要素数まで使える。 */
    if (strcmp(name, "normal") == 0) { return normal_case() + normal_case(); }
    if (strcmp(name, "bounds") == 0) { negative_case(); return 93; }
    if (strcmp(name, "reopen") == 0) { reopen_case(); return 94; }
    if (strcmp(name, "unfinished") == 0) { unfinished_case(); return 95; }
    if (strcmp(name, "foreign") == 0) { foreign_case(); return 96; }
#if CYTLUS_TEST_HOSTED
    if (strcmp(name, "heap") == 0) {
        test_fail_mask = 1;
        if (heap_case() != 0) { return 98; }
        note(test_attempts);
        note(test_allocations);
        note(test_releases);
        return 0;
    }
    if (strcmp(name, "mixed") == 0) { mixed_case(); return 99; }
#endif
    return 97;
}
