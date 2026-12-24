#include <signal.h>

static void stopped(int signal_number) {
    (void)signal_number;
    _Exit(0);
}

int main(void) {
    const int64_t sizes[] = { 100000, 7, 0, 64, 1, 5000 };
    volatile int64_t huge = INT64_MAX;
    int64_t kept = 3;
    CHECK(allocate(&block, 3));
    holds(&block, 0);
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        fill(&block);
        CHECK(!resize(&block, huge));
        CHECK(resize(&block, sizes[i]));
        holds(&block, kept < sizes[i] ? kept : sizes[i]);
        kept = sizes[i];
    }
    release(block);
    CHECK(!allocate(&block, huge));
    f();

    static cytlus_alloc_control control;
    block.cytlus_alloc_block_len = 0;
    block.cytlus_alloc_block_owner = &control;
    CHECK(signal(SIGABRT, stopped) != SIG_ERR);
    resize(&block, 0);
    return 1;
}
