#undef malloc
#undef realloc
#undef free
#undef abort
#ifdef __MINGW32__
/* 停止の入口の無限ループを Windows の巻き戻しが関数の終わりと誤認して落ちるので、巻き戻さずに戻る。 */
#undef setjmp
#define setjmp(environment) _setjmp((environment), NULL)
#endif

enum { HEADER = 16 };
static jmp_buf escape;
static int traps, mallocs, reallocs, frees, live;
static bool fail;
static size_t last_size;
static void *last_data;

void record_abort(void) { traps++; longjmp(escape, 1); }

static uint8_t *obtain(size_t size) {
    last_size = size;
    CHECK(size != 0);
    if (fail) { return NULL; }
    uint8_t *raw = malloc(size + HEADER);
    CHECK(raw != NULL);
    memcpy(raw, &size, sizeof size);
    memset(raw + HEADER, 0xa5, size);
    live++;
    return raw + HEADER;
}

static void discard(uint8_t *data) {
    size_t size;
    memcpy(&size, data - HEADER, sizeof size);
    memset(data, 0xdd, size);
    live--;
    free(data - HEADER);
}

void *record_malloc(size_t size) {
    mallocs++;
    return obtain(size);
}

/* 必ず移動し、増分には0以外を残す。 */
void *record_realloc(void *data, size_t size) {
    reallocs++;
    last_data = data;
    CHECK(data != NULL);
    uint8_t *moved = obtain(size);
    if (moved == NULL) { return NULL; }
    size_t old;
    memcpy(&old, (uint8_t *)data - HEADER, sizeof old);
    memcpy(moved, data, old < size ? old : size);
    discard(data);
    return moved;
}

void record_free(void *data) {
    frees++;
    last_data = data;
    CHECK(data != NULL);
    discard(data);
}

static void reset(void) { mallocs = reallocs = frees = traps = 0; last_size = 0; last_data = NULL; }

static void called(int expected_mallocs, int expected_reallocs, int expected_frees) {
    CHECK(mallocs == expected_mallocs);
    CHECK(reallocs == expected_reallocs);
    CHECK(frees == expected_frees);
    CHECK(traps == 0);
    reset();
}

static void empty_blocks(void) {
    CHECK(allocate(&block, 0));
    CHECK(resize(&block, 0));
    release(block);
    called(0, 0, 0);

    /* 空からの伸長は、失敗しても空のまま再試行できる。 */
    CHECK(allocate(&block, 0));
    fail = true;
    CHECK(!resize(&block, 4));
    fail = false;
    called(1, 0, 0);
    release(block);
    called(0, 0, 0);
    CHECK(resize(&block, 4));
    CHECK(last_size == 4);
    holds(&block, 0);
    called(1, 0, 0);
    release(block);
    called(0, 0, 1);
}

static void failures_keep_the_block(void) {
    Block neighbor;
    CHECK(allocate(&neighbor, 7));
    fill(&neighbor);
    reset();

    fail = true;
    CHECK(!allocate(&block, 5));
    called(1, 0, 0);
    fail = false;
    CHECK(allocate(&block, 5));
    CHECK(last_size == 5);
    called(1, 0, 0);
    holds(&block, 0);
    fill(&block);

    const int64_t sizes[] = { 9, 2, 1 };
    int64_t kept = 5;
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        uint8_t *old = block.cytlus_alloc_block_data;
        fail = true;
        CHECK(!resize(&block, sizes[i]));
        fail = false;
        CHECK(last_data == old && last_size == (size_t)sizes[i]);
        called(0, 1, 0);
        holds(&block, kept);
        block.cytlus_alloc_block_data[0] = 1;

        CHECK(resize(&block, block.cytlus_alloc_block_len));
        called(0, 0, 0);
        CHECK(block.cytlus_alloc_block_data == old);

        CHECK(resize(&block, sizes[i]));
        CHECK(last_data == old && last_size == (size_t)sizes[i]);
        CHECK(block.cytlus_alloc_block_data != old);
        called(0, 1, 0);
        kept = kept < sizes[i] ? kept : sizes[i];
        holds(&block, kept);
    }

    /* 縮小で捨てた値は、再び伸ばしても読めない。 */
    CHECK(resize(&block, 6));
    holds(&block, 1);
    fail = true;
    CHECK(!resize(&block, 3));
    fail = false;
    reset();
    uint8_t *old = block.cytlus_alloc_block_data;
    CHECK(resize(&block, 0));
    CHECK(last_data == old);
    called(0, 0, 1);
    release(block);
    called(0, 0, 0);

    /* 伸縮に失敗した直後のブロックも、そのまま解放できる。 */
    const int64_t targets[] = { 9, 2 };
    for (size_t i = 0; i < sizeof targets / sizeof *targets; i++) {
        CHECK(allocate(&block, 5));
        fail = true;
        CHECK(!resize(&block, targets[i]));
        fail = false;
        old = block.cytlus_alloc_block_data;
        release(block);
        CHECK(last_data == old);
        called(1, 1, 1);
    }

    holds(&neighbor, 7);
    release(neighbor);
    reset();
    CHECK(live == 0);
}

/* 大きな要求は切り詰めず、狭い size_t では変換の前に失敗する。 */
static void large_requests(void) {
    const int64_t sizes[] = {
        INT64_C(0xffffffff), INT64_C(0x100000000), INT64_C(0x100000005), INT64_MAX
    };
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; i++) {
#ifdef NARROW
        int reached = sizes[i] <= INT64_C(0xffffffff);
#else
        int reached = 1;
#endif
        size_t size = reached ? (size_t)sizes[i] : 0;
        fail = true;
        CHECK(!allocate(&block, sizes[i]));
        CHECK(last_size == size);
        called(reached, 0, 0);

        CHECK(allocate(&block, 0));
        CHECK(!resize(&block, sizes[i]));
        CHECK(last_size == size);
        called(reached, 0, 0);

        fail = false;
        CHECK(resize(&block, 5));
        fill(&block);
        reset();
        fail = true;
        CHECK(!resize(&block, sizes[i]));
        CHECK(last_size == size);
        called(0, reached, 0);
        holds(&block, 5);
        fail = false;
        release(block);
        reset();
    }
    CHECK(live == 0);
}

static void stopped(int operation, int64_t n) {
    reset();
    if (setjmp(escape) == 0) {
        switch (operation) {
        case 0: @Heap(Alloc)@(&machine, n); break;
        case 1: @Heap(Resize)@(&machine, &block, n); break;
        default: @Heap(Free)@(&machine, block); break;
        }
    }
    CHECK(traps == 1);
    traps = 0;
    called(0, 0, 0);
}

static void mismatches_and_negative_lengths(void) {
    static cytlus_alloc_control control;
    static uint8_t bytes[4] = { 1, 2, 3, 4 };
    const int64_t negative[] = { -1, INT64_MIN };
    for (size_t i = 0; i < 2; i++) {
        stopped(0, negative[i]);
        for (int64_t length = 0; length < 4; length += 3) {
            CHECK(allocate(&block, length));
            fill(&block);
            Block before;
            memcpy(&before, &block, sizeof block);
            stopped(1, negative[i]);
            CHECK(memcmp(&before, &block, sizeof block) == 0);
            holds(&block, length);
            release(block);
        }
    }
    control.cytlus_alloc_base = bytes;
    control.cytlus_alloc_capacity = 4;
    control.cytlus_alloc_live = 1;
    for (int active = 0; active < 2; active++) {
        control.cytlus_alloc_active = active != 0;
        for (int64_t length = 0; length < 4; length += 3) {
            control.cytlus_alloc_top = control.cytlus_alloc_positive = length != 0;
            cytlus_alloc_control control_before;
            Block before;
            memset(&block, 0, sizeof block);
            block.cytlus_alloc_block_data = bytes;
            block.cytlus_alloc_block_len = length;
            block.cytlus_alloc_block_owner = &control;
            memcpy(&before, &block, sizeof block);
            memcpy(&control_before, &control, sizeof control);
            const int64_t sizes[] = { 0, 2, 3, 5, -1, INT64_MIN, INT64_MAX };
            for (size_t i = 0; i < sizeof sizes / sizeof *sizes; i++) { stopped(1, sizes[i]); }
            stopped(2, 0);
            CHECK(memcmp(&before, &block, sizeof block) == 0);
            CHECK(memcmp(&control_before, &control, sizeof control) == 0);
            for (int i = 0; i < 4; i++) { CHECK(bytes[i] == i + 1); }
        }
    }
    CHECK(live == 0);
}

int main(void) {
    empty_blocks();
    failures_keep_the_block();
    large_requests();
    mismatches_and_negative_lengths();
    reset();
    f();
    called(1, 1, 1);
    CHECK(live == 0);
    return 0;
}
