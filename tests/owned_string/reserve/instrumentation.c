#if CYTLUS_TEST_HOSTED
#undef malloc
#undef realloc
static int owned_fail;
static int64_t owned_calls;
void fail_allocations(void) { owned_fail = 1; }
int64_t allocation_calls(void) { return owned_calls; }
void *owned_malloc(size_t size) {
    owned_calls++;
    if (owned_fail) { return NULL; }
    return malloc(size);
}
void *owned_realloc(void *pointer, size_t size) {
    owned_calls++;
    return owned_fail ? NULL : realloc(pointer, size);
}
#endif
