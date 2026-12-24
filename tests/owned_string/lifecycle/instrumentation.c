#if CYTLUS_TEST_HOSTED

#undef malloc
static int owned_fail;
static int64_t owned_malloc_calls;
void *owned_malloc(size_t size) {
    owned_malloc_calls++;
    return owned_fail ? NULL : malloc(size);
}
void fail_malloc(void) { owned_fail = 1; }
int64_t malloc_calls(void) { return owned_malloc_calls; }
#endif
/* Same synthetic live-count boundary used by the allocator fixed harness. */
void set_live_limit(void) { cytlus_alloc_state_0.cytlus_alloc_live = UINTMAX_MAX; }
