/* 同梱の関数を直接呼び、共通の前段が停止するか、補助関数まで進むかを数える。
   アットマークで挟んだ操作は、試験が生成した関数名に置き換える。 */
#ifdef __MINGW32__
/* 停止の入口の無限ループを Windows の巻き戻しが関数の終わりと誤認して落ちるので、巻き戻さずに戻る。 */
#undef setjmp
#define setjmp(environment) _setjmp((environment), NULL)
#endif
static jmp_buf escape;
static int traps;
static int expected;
static cytlus_alloc_control owners[2];
static cytlus_alloc_control owners_before[2];
static uint8_t bytes[4];
static uint8_t bytes_before[4];
static Block block;
static Block block_before;

static void trapped(void) { traps++; longjmp(escape, 1); }
#if HOSTED
void harness_abort(void) { trapped(); }
#else
void cytlus_trap_handler(void) { trapped(); }
#endif

#define CHECK(condition) \
    do { \
        if (!(condition)) { fprintf(stderr, "line %d: %s\n", __LINE__, #condition); exit(1); } \
    } while (0)

enum { FIXED_RESIZE, FIXED_FREE, HEAP_RESIZE, HEAP_FREE };

static void prepare(int owner, bool active) {
    memset(owners, 0, sizeof owners);
    memset(&block, 0, sizeof block);
    memset(bytes, 0x5a, sizeof bytes);
    for (int i = 0; i < 2; i++) {
        owners[i].cytlus_alloc_base = bytes;
        owners[i].cytlus_alloc_capacity = 4;
        owners[i].cytlus_alloc_top = 3;
        owners[i].cytlus_alloc_positive = 1;
        owners[i].cytlus_alloc_live = 2;
        owners[i].cytlus_alloc_active = true;
    }
    owners[0].cytlus_alloc_active = active;
    block.cytlus_alloc_block_data = bytes;
    block.cytlus_alloc_block_len = 3;
    block.cytlus_alloc_block_owner = owner == 2 ? NULL : &owners[owner];
    memcpy(owners_before, owners, sizeof owners);
    memcpy(bytes_before, bytes, sizeof bytes);
    memcpy(&block_before, &block, sizeof block);
    traps = 0;
    calls = 0;
    seen_owner = NULL;
}

static void unchanged(void) {
    CHECK(memcmp(owners_before, owners, sizeof owners) == 0);
    CHECK(memcmp(bytes_before, bytes, sizeof bytes) == 0);
    CHECK(memcmp(&block_before, &block, sizeof block) == 0);
}

static void attempt(int operation, int owner, bool active, int64_t n) {
    static Fixed fixed;
    bool resize = operation == FIXED_RESIZE || operation == HEAP_RESIZE;
    bool from_heap = operation == HEAP_RESIZE || operation == HEAP_FREE;
    prepare(owner, active);
    fixed.cytlus_alloc_fixed_control = &owners[0];
    expected = (from_heap ? owner != 2 : owner != 0 || !active) || (resize && n < 0);
    if (setjmp(escape) == 0) {
        switch (operation) {
        case FIXED_RESIZE:
            CHECK(@Fixed(Resize)@(&fixed, &block, n).cytlus_tag == (n == 7 ? 1u : 0u));
            break;
        case FIXED_FREE: @Fixed(Free)@(&fixed, block); break;
#if HOSTED
        case HEAP_RESIZE: {
            Heap machine = @HeapCreate@();
            CHECK(@Heap(Resize)@(&machine, &block, n).cytlus_tag == (n == 7 ? 1u : 0u));
            break;
        }
        case HEAP_FREE: {
            Heap machine = @HeapCreate@();
            @Heap(Free)@(&machine, block);
            break;
        }
#endif
        }
    }
    CHECK(traps == expected);
    CHECK(calls == !expected);
    CHECK(expected || seen_owner == (from_heap ? NULL : &owners[0]));
    unchanged();
}

static void allocate(int64_t n) {
    static Fixed fixed;
    prepare(0, true);
    fixed.cytlus_alloc_fixed_control = &owners[0];
    if (setjmp(escape) == 0) {
        cytlus_generic_enum_1 result = @Fixed(Alloc)@(&fixed, n);
        CHECK(n >= 0);
        CHECK(result.cytlus_tag == (n == 7 ? 1u : 0u));
        if (n == 7) {
            CHECK(result.cytlus_payload.cytlus_variant_1.cytlus_field_0.cytlus_tag == 0);
        } else {
            Block empty = result.cytlus_payload.cytlus_variant_0.cytlus_field_0;
            CHECK(empty.cytlus_alloc_block_data == &cytlus_alloc_empty);
            CHECK(empty.cytlus_alloc_block_len == 0);
            CHECK(empty.cytlus_alloc_block_owner == &owners[0]);
            CHECK(empty.cytlus_alloc_block_start == 0);
        }
    }
    CHECK(traps == (n < 0));
    CHECK(calls == (n >= 0));
    unchanged();
}

int main(void) {
    const int64_t lengths[] = { INT64_MIN, -1, 0, 3, 7, INT64_MAX };
    CHECK(sizeof cytlus_alloc_storage_0 == 8);
    CHECK(cytlus_alloc_state_0.cytlus_alloc_base == cytlus_alloc_storage_0);
    CHECK(cytlus_alloc_state_0.cytlus_alloc_capacity == 8);
    CHECK(!cytlus_alloc_state_0.cytlus_alloc_active);
    for (int operation = FIXED_RESIZE; operation <= (HOSTED ? HEAP_FREE : FIXED_FREE); operation++) {
        for (int owner = 0; owner < 3; owner++) {
            for (int active = 0; active < 2; active++) {
                for (size_t i = 0; i < sizeof lengths / sizeof *lengths; i++) {
                    attempt(operation, owner, active != 0, lengths[i]);
                }
            }
        }
    }
    for (size_t i = 0; i < sizeof lengths / sizeof *lengths; i++) { allocate(lengths[i]); }

    calls = 0;
    fixed_cycle(3);
    CHECK(calls == 5 && seen_owner == &cytlus_alloc_state_0);
    calls = 0;
    fixed_cycle(7);
    CHECK(calls == 3);
#if HOSTED
    calls = 0;
    seen_owner = NULL;
    heap_cycle(3);
    CHECK(calls == 3);
#endif

    uint8_t data[] = { 1, 2, 3, 4 };
    cytlus_alloc_zero(data, 1, 3);
    CHECK(data[0] == 1 && data[1] == 0 && data[2] == 0 && data[3] == 4);
    cytlus_alloc_zero(data, 4, 4);
    cytlus_alloc_copy(data + 1, data, 1);
    cytlus_alloc_copy(data + 2, data, 0);
    CHECK(data[1] == 1 && data[2] == 0 && data[3] == 4);
    return 0;
}
