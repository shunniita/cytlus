
#include <string.h>
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) {
        /* 解放と使用終了の後に、同じ固定領域を使い直す。 */
        if (fixed_case(2) != 7) { return 93; }
        return (int)fixed_case(0);
    }
    if (strcmp(name, "bounds") == 0) {
        (void)fixed_case(4);
        return 94;
    }
#if CYTLUS_TEST_HOSTED
    if (strcmp(name, "injected") == 0) {
        test_fail_mask = 1;
        if (heap_case() != 0) { return 95; }
        note(test_attempts);
        note(test_allocations);
        note(test_releases);
        return 0;
    }
#endif
    return 96;
}
