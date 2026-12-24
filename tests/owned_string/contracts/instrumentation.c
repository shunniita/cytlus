
#include <string.h>
#include <stdlib.h>
#include <stdio.h>
#include <inttypes.h>
#if CYTLUS_TEST_HOSTED
#undef malloc
#undef realloc
#undef free
static uint64_t allocation_calls;
void *contract_malloc(size_t n) { allocation_calls++; return malloc(n); }
void *contract_realloc(void *p, size_t n) { allocation_calls++; return realloc(p, n); }
void contract_free(void *p) { allocation_calls++; free(p); }
static uint64_t before_calls;
#endif
static const int64_t *watched_length;
static const uint8_t *watched_data;
static int64_t before_length, before_capacity;
static uint8_t before_bytes[10];
static cytlus_alloc_control before_controls[4];
static cytlus_alloc_control *const controls[] = {
    &cytlus_alloc_state_0, &cytlus_alloc_state_1, &cytlus_alloc_state_2,
#if CYTLUS_TEST_HOSTED
    &cytlus_alloc_state_3,
#endif
};
void remember(const int64_t *length, const uint8_t *data, int64_t capacity) {
#if CYTLUS_TEST_HOSTED
    before_calls = allocation_calls;
#endif
    if (length == NULL || data == NULL || capacity < 0 || capacity > 10 || *length < 0 || *length > capacity) { _Exit(96); }
    watched_length = length; watched_data = data;
    before_length = *length; before_capacity = capacity;
    memcpy(before_bytes, data, (size_t)capacity);
    for (size_t i = 0; i < sizeof controls / sizeof *controls; ++i) { memcpy(&before_controls[i], controls[i], sizeof before_controls[i]); }
}
int stopped_unchanged(void) {
    if (watched_length == NULL) { return 1; }
    int same = *watched_length == before_length && memcmp(watched_data, before_bytes, (size_t)before_capacity) == 0;
    for (size_t i = 0; i < sizeof controls / sizeof *controls; ++i) {
        same = same && memcmp(controls[i], &before_controls[i], sizeof before_controls[i]) == 0;
    }
#if CYTLUS_TEST_HOSTED
    same = same && before_calls == allocation_calls;
#endif
    printf("state %d %" PRId64 " %" PRId64 " ", same, *watched_length, before_capacity);
    for (int64_t i = 0; i < before_length; ++i) { printf("%u ", (unsigned)watched_data[i]); }
    fflush(stdout); return same;
}
