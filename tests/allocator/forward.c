static long long entries[128];
static int count;

void note(int64_t v) { CHECK(count < 128); entries[count++] = v; }
void note_memory(void) { note(mallocs); note(reallocs); note(frees); mallocs = reallocs = frees = 0; }
void trapped(void) { CHECK(!"trap"); }
void cytlus_trap_handler(void) { trapped(); }

static void run(void (*scenario)(void)) {
    count = 0;
    scenario();
    for (int i = 0; i < count; i++) { printf("%s%lld", i == 0 ? "[" : ", ", entries[i]); }
    printf("]\n");
}

int main(void) {
    run(fixed_bare);
    run(fixed_counted);
    run(fixed_nested);
    run(moved_region);
#if HEAP
    run(heap_bare);
    run(heap_counted);
    run(same_heap);
    run(no_fallback);
#endif
    return 0;
}
