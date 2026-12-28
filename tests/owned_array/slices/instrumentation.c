
#include <string.h>
int64_t c_sum(const int32_t *data, size_t n) {
    int64_t sum = 0;
    if (data == NULL) { return -1; }
    for (size_t i = 0; i < n; i++) { sum += data[i]; }
    return (int64_t)n * 100 + sum;
}
void c_add(int32_t *data, size_t n) { for (size_t i = 0; i < n; i++) { data[i] += 2; } }
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { normal_case(); return 0; }
    if (strcmp(name, "inside") == 0) { stop_case(0, 2); stop_case(2, 2); return 0; }
    /* 容量は4でも、長さの2を超える終了は停止する。 */
    if (strcmp(name, "bounds") == 0) { stop_case(0, 3); return 93; }
    if (strcmp(name, "reversed") == 0) { stop_case(2, 1); return 93; }
    if (strcmp(name, "negative") == 0) { stop_case(-1, 1); return 93; }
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
