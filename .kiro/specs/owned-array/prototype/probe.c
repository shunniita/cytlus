/* A prospective C lowering, not compiler output. Each build selects exactly
   one element, allocator and storage model. Keep generated slice bodies intact. */
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#if HEAP
#include <stdlib.h>
static int failures_left;
static int denied;
static void *trial_alloc(size_t n) {
    if (failures_left) { --failures_left; ++denied; return NULL; }
    return malloc(n);
}
#if METHOD == 2
static void *trial_resize(void *p, size_t n) {
    if (failures_left) { --failures_left; ++denied; return NULL; }
    return realloc(p, n);
}
#endif
#endif

#include GENERATED
#if KIND == 1
typedef i32 Item;
typedef cytlus_slice_0 Edit;
typedef cytlus_slice_1 Read;
#define adjust correct_all
#define total sum_i
static Item sample(int n, int changes) { return n + 3 * changes; }
static bool same(Item a, Item b) { return a == b; }
#elif KIND == 2
typedef f64 Item;
typedef cytlus_slice_2 Edit;
typedef cytlus_slice_3 Read;
#define adjust add_f
#define total sum_f
static Item sample(int n, int changes) { return n + 0.5 * changes; }
static bool same(Item a, Item b) { return a == b; }
#else
typedef Row Item;
typedef cytlus_slice_4 Edit;
typedef cytlus_slice_5 Read;
#define adjust add_r
#define total sum_r
static Item sample(int n, int changes) { return (Row){n + 3 * changes, n + 0.5 * changes}; }
static bool same(Item a, Item b) { return a.key == b.key && a.value == b.value; }
#endif

enum { BUDGET = 256, LIMIT = BUDGET / sizeof(Item) };
typedef char compatible_budget[(BUDGET % sizeof(Item) == 0 && LIMIT >= 16) ? 1 : -1];
typedef struct {
#if METHOD == 3
    Item *ptr;
#else
    Block block;
#endif
    i64 len, cap;
    const void *owner;
    bool lent;
} Array;

static bool bytes_for(i64 n, size_t *out) {
    if (n < 0 || (uintmax_t)n > SIZE_MAX / sizeof(Item)
              || (uintmax_t)n > (uintmax_t)INT64_MAX / sizeof(Item)) return false;
    *out = (size_t)n * sizeof(Item);
    return true;
}

#if METHOD != 3
/* Same Recorder methods as the regular program, no new trait method. */
static Recorder recorder;
static bool take(i64 bytes, Block *b) {
    cytlus_generic_enum_1 r = take_block(&recorder, bytes);
    if (r.cytlus_tag != 0) return false;
    *b = r.cytlus_payload.cytlus_variant_0.cytlus_field_0;
    return true;
}
static void start(void) { recorder = open_pool(); }
static void stop_probe(void) { close_pool(recorder); }
static const void *identity(void) {
#if HEAP
    static const char heap_token = 1;
    return &heap_token;
#else
    return recorder.inner.cytlus_alloc_fixed_control;
#endif
}
static bool open_array(Array *v) {
    *v = (Array){.owner = identity()};
    return take(0, &v->block);
}
static bool expand(Array *v, size_t bytes) {
    return grow_block(&recorder, &v->block, (i64)bytes);
}
static void release(Array *v) { drop_block(&recorder, v->block); }
#else
/* A typed allocation domain. A fixed site lends all its storage to one
   owner. A heap site uses typed assignment before discarding old storage. */
#if !HEAP
static Item slots[LIMIT];
static bool in_use;
#endif
static void start(void) {}
static void stop_probe(void) {}
static const void *identity(void) {
#if HEAP
    static const char heap_token = 1;
    return &heap_token;
#else
    return slots;
#endif
}
static bool open_array(Array *v) {
#if !HEAP
    if (in_use) return false;
    in_use = true;
#endif
    *v = (Array){.owner = identity()};
    return true;
}
static bool expand(Array *v, size_t bytes) {
#if HEAP
    Item *p = trial_alloc(bytes);
    if (!p) return false;
    for (i64 i = 0; i < v->len; ++i) p[i] = v->ptr[i];
    free(v->ptr);
    v->ptr = p;
#else
    if (bytes > sizeof slots) return false;
    v->ptr = slots;
#endif
    return true;
}
static void release(Array *v) {
#if HEAP
    free(v->ptr);
#else
    (void)v;
    in_use = false;
#endif
}
#endif

enum Result { OK, FOREIGN, BUSY, TOO_LARGE, NO_SPACE };
static enum Result permission(const Array *v, const void *owner) {
    if (!owner || v->owner != owner) return FOREIGN;
    return v->lent ? BUSY : OK;
}
static enum Result reserve(Array *v, const void *owner, i64 n) {
    enum Result r = permission(v, owner);
    if (r != OK) return r;
    size_t bytes;
    if (!bytes_for(n, &bytes)) return TOO_LARGE;
    if (n <= v->cap) return OK;
    if (!expand(v, bytes)) return NO_SPACE;
    v->cap = n;
    return OK;
}
static enum Result dispose(Array *v, const void *owner) {
    enum Result r = permission(v, owner);
    if (r != OK) return r;
    release(v);
    *v = (Array){0};
    return OK;
}

#if METHOD == 2
/* Only the initialized prefix is ever read. No cast from a byte array
   to Item*. The reference implementation stages a complete slice. */
static void load_item(const Array *v, i64 i, Item *x) {
    unsigned char *dst = (unsigned char *)x;
    const uint8_t *src = v->block.cytlus_alloc_block_data + (size_t)i * sizeof *x;
    for (size_t k = 0; k < sizeof *x; ++k) dst[k] = src[k];
}
static void store_item(Array *v, i64 i, Item x) {
    const unsigned char *src = (const unsigned char *)&x;
    uint8_t *dst = v->block.cytlus_alloc_block_data + (size_t)i * sizeof x;
    for (size_t k = 0; k < sizeof x; ++k) dst[k] = src[k];
}
#else
static Item empty;
static Item *data(const Array *v) {
    if (!v->cap) return &empty;
#if METHOD == 1
    /* The slot comes from the declared array, not a cast of the Block. */
    uint64_t index = v->block.cytlus_alloc_block_start;
    if (index % sizeof(Item) || index >= BUDGET ||
        v->block.cytlus_alloc_block_owner != &cytlus_alloc_state_0 ||
        (uint64_t)v->cap > (BUDGET - index) / sizeof(Item) ||
        v->block.cytlus_alloc_block_len != (i64)(v->cap * sizeof(Item))) cytlus_trap();
    return cytlus_alloc_storage_0 + index / sizeof(Item);
#else
    return v->ptr;
#endif
}
static void load_item(const Array *v, i64 i, Item *x) { *x = data(v)[i]; }
static void store_item(Array *v, i64 i, Item x) { data(v)[i] = x; }
#endif

static enum Result push(Array *v, const void *owner, Item value) {
    enum Result r = permission(v, owner);
    if (r != OK) return r;
    if (v->len == INT64_MAX) return TOO_LARGE;
    if (v->len == v->cap) {
        i64 need = v->len + 1;
        i64 target = v->cap && v->cap <= INT64_MAX / 2 ? v->cap * 2 : need;
        r = reserve(v, owner, target);
        if (r != OK && target > need) r = reserve(v, owner, need);
        if (r != OK) return r;
    }
    store_item(v, v->len, value);
    ++v->len;
    return OK;
}
static bool pop(Array *v, Item *value) {
    if (!v->len || v->lent) return false;
    load_item(v, --v->len, value);
    return true;
}

static uint64_t moved_bytes;
static double loan(Array *v, i64 first, i64 n, bool edit) {
    if (v->lent || !v->owner || first < 0 || first > v->len || n < 0 || n > v->len-first)
        return -1;
    v->lent = true;
#if METHOD == 2
    Item stage[LIMIT];
    if (n > LIMIT) { v->lent = false; return -2; }
    for (i64 i = 0; i < n; ++i) load_item(v, first + i, &stage[i]);
    moved_bytes += (uint64_t)n * sizeof(Item);
    Item *p = stage;
#else
    Item *p = data(v) + first;
#endif
    double value = 0;
    if (edit) {
        adjust((Edit){p, n});
#if METHOD == 2
        for (i64 i = 0; i < n; ++i) store_item(v, first + i, stage[i]);
        moved_bytes += (uint64_t)n * sizeof(Item);
#endif
    } else {
        value = total((Read){p, n});
    }
    v->lent = false;
    return value;
}

/* The oracle checks fields rather than object representations. */
#define CHECK(x) do { if (!(x)) return __LINE__; } while (0)
static int foreign;
static uint64_t high_water;
static i64 calls;
static int changed_address;
static bool holds(const Array *v, int i, int changes) {
    Item x;
    load_item(v, i, &x);
    return same(x, sample(i+1, changes));
}

static int check_empty(Array *v) {
    Item out;
    CHECK(!pop(v, &out));
    CHECK(reserve(v, &foreign, 0) == FOREIGN);
    CHECK(dispose(v, &foreign) == FOREIGN);
    CHECK(loan(v, 0, 0, false) == 0);
    CHECK(loan(v, 0, 0, true) == 0);
    CHECK(loan(v, 0, 1, false) == -1);
    CHECK(reserve(v, identity(), INT64_MAX) == TOO_LARGE);
    CHECK(v->len == 0 && v->cap == 0);
    return 0;
}

static int check_busy(Array *v) {
    Item out;
    v->lent = true; /* model an active call, including an empty loan */
    CHECK(reserve(v, identity(), 2) == BUSY);
    CHECK(push(v, identity(), sample(1, 0)) == BUSY);
    CHECK(!pop(v, &out));
    CHECK(dispose(v, identity()) == BUSY);
    v->lent = false;
    return 0;
}

static int check_move(Array *v) {
    CHECK(reserve(v, identity(), 4) == OK);
    for (int i = 0; i < 4; ++i) CHECK(push(v, identity(), sample(i+1, 0)) == OK);
    CHECK(loan(v, 0, 4, false) == 10);
    CHECK(loan(v, 0, 4, true) == 0);
    CHECK(loan(v, 0, 4, false) == (KIND == 1 ? 22 : 12));
    CHECK(check_busy(v) == 0);
#if METHOD != 3 && !HEAP
    Block neighbor;
    uint8_t *before = v->block.cytlus_alloc_block_data;
    v->lent = true;
    CHECK(take(sizeof(Item), &neighbor));
    CHECK(before == v->block.cytlus_alloc_block_data && holds(v, 0, 1));
    neighbor.cytlus_alloc_block_data[0] = 73;
    v->lent = false;
#endif
    CHECK(reserve(v, identity(), 8) == OK);
#if METHOD != 3 && !HEAP
    CHECK(v->block.cytlus_alloc_block_data != before);
    CHECK(v->block.cytlus_alloc_block_start == 5 * sizeof(Item));
    CHECK(neighbor.cytlus_alloc_block_data[0] == 73);
    high_water = cytlus_alloc_state_0.cytlus_alloc_top;
    CHECK(high_water == 13 * sizeof(Item));
    changed_address = 1;
    drop_block(&recorder, neighbor);
#elif METHOD == 3 && HEAP
    /* Both old and new buffers are live during the copy. */
    high_water = 12 * sizeof(Item);
    changed_address = 1;
#elif METHOD == 3
    high_water = sizeof slots;
    CHECK(data(v) == slots);
#else
    high_water = 8 * sizeof(Item); /* live bytes, actual realloc peak unknown */
    changed_address = -1;
#endif
    for (int i = 0; i < 4; ++i) CHECK(holds(v, i, 1));
    for (int i = 4; i < 8; ++i) CHECK(push(v, identity(), sample(i+1, 0)) == OK);
    CHECK(loan(v, 8, 0, true) == 0 && loan(v, 8, 0, false) == 0);
    CHECK(loan(v, 1, 6, true) == 0);
    CHECK(loan(v, 1, 6, false) == (KIND == 1 ? 54 : 31.5));
    CHECK(loan(v, 1, INT64_MAX, true) == -1);
    return 0;
}
static int check_failure(Array *v) {
    const void *owner = v->owner;
#if METHOD != 3
    uint8_t *before = v->block.cytlus_alloc_block_data;
#else
    Item *before = data(v);
#endif
    CHECK(reserve(v, &foreign, v->cap) == FOREIGN);
    CHECK(reserve(v, owner, INT64_MAX) == TOO_LARGE);
#if HEAP
    failures_left = 1;
#endif
    CHECK(reserve(v, owner, LIMIT + 1) == NO_SPACE);
#if HEAP
    CHECK(!failures_left && denied == 1);
#endif
    CHECK(v->len == 8 && v->cap == 8 && owner == v->owner);
#if METHOD != 3
    CHECK(v->block.cytlus_alloc_block_data == before);
    CHECK(v->block.cytlus_alloc_block_len == (i64)(8*sizeof(Item)));
#else
    CHECK(data(v) == before);
#endif
    for (int i = 0; i < 8; ++i) CHECK(holds(v, i, (i<4) + (i>=1 && i<7)));
    Item x;
    CHECK(pop(v, &x) && same(x, sample(8, 0)));
    CHECK(push(v, owner, sample(8, 1)) == OK && holds(v, 7, 1));
    CHECK(reserve(v, owner, 9) == OK && holds(v, 7, 1));
    return 0;
}

static int check_limit(Array *v) {
    CHECK(reserve(v, identity(), LIMIT) == OK);
    for (int i = 0; i < LIMIT; ++i) CHECK(push(v, identity(), sample(i+1, 0)) == OK);
#if HEAP
    failures_left = 2;
#endif
    CHECK(push(v, identity(), sample(99, 0)) == NO_SPACE);
#if HEAP
    CHECK(!failures_left && denied == 3);
#endif
    CHECK(v->len == LIMIT && v->cap == LIMIT);
    CHECK(holds(v, LIMIT-1, 0));
    for (int i = LIMIT; i > 0; --i) {
        Item x;
        CHECK(pop(v, &x) && same(x, sample(i, 0)));
    }
    CHECK(v->len == 0);
    return 0;
}

static int check_growth(void) {
    Array v;
    CHECK(open_array(&v));
    int changes = 0;
    for (int i = 0; i < 16; ++i) {
        i64 cap = v.cap;
        CHECK(push(&v, identity(), sample(i+1, 0)) == OK);
        changes += cap != v.cap;
    }
    CHECK(v.cap == 16 && changes == 5);
    for (int i = 0; i < 16; ++i) CHECK(holds(&v, i, 0));
    CHECK(dispose(&v, identity()) == OK);
    CHECK(open_array(&v));
    int n = LIMIT/2 + 1;
    CHECK(reserve(&v, identity(), n) == OK);
    for (int i = 0; i < n; ++i) CHECK(push(&v, identity(), sample(i+1, 0)) == OK);
#if HEAP
    failures_left = 1; /* reject requested doubling only */
#endif
    CHECK(push(&v, identity(), sample(n+1, 0)) == OK);
    CHECK(v.len == n+1 && v.cap == n+1 && holds(&v, n, 0));
#if HEAP
    CHECK(!failures_left && denied == 4);
#endif
    CHECK(dispose(&v, identity()) == OK);
    return 0;
}

/* The unmodified v0.3 Recorder and a typed owner can be active together. */
#if METHOD == 3
static int coexist(Array *v) {
    Recorder legacy = open_pool();
    cytlus_generic_enum_1 r = take_block(&legacy, 1);
    CHECK(r.cytlus_tag == 0);
    Block b = r.cytlus_payload.cytlus_variant_0.cytlus_field_0;
    b.cytlus_alloc_block_data[0] = 85;
    Item *p = data(v);
    v->lent = true;
    CHECK(grow_block(&legacy, &b, BUDGET));
    CHECK(!grow_block(&legacy, &b, BUDGET+1));
    CHECK(b.cytlus_alloc_block_data[0] == 85);
    CHECK(b.cytlus_alloc_block_data[BUDGET-1] == 0);
    CHECK(data(v) == p && holds(v, 0, 1));
    drop_block(&legacy, b);
    CHECK(legacy.calls == 4);
    close_pool(legacy);
    v->lent = false;
    return 0;
}
#endif

static int byte_control(void) {
#if METHOD == 2 && !HEAP
    Block prefix, whole;
    Array v;
    CHECK(take(1, &prefix));
    CHECK(open_array(&v));
    CHECK(push(&v, identity(), sample(1, 0)) == OK);
    CHECK(v.block.cytlus_alloc_block_start == 1);
    CHECK(loan(&v, 0, 1, true) == 0 && holds(&v, 0, 1));
    CHECK(dispose(&v, identity()) == OK);
    drop_block(&recorder, prefix);
    CHECK(take(BUDGET, &whole));
    CHECK(!grow_block(&recorder, &whole, BUDGET + 1));
    drop_block(&recorder, whole);
#elif METHOD == 1
    /* A byte allocator can deliver offsets outside the grid of Item slots.
       Observe this separately, never form a misaligned typed pointer. */
    Block byte, next;
    CHECK(take(1, &byte) && take(sizeof(Item), &next));
    CHECK(next.cytlus_alloc_block_start == 1);
    CHECK(next.cytlus_alloc_block_start % sizeof(Item) != 0);
    drop_block(&recorder, next);
    drop_block(&recorder, byte);
#endif
    return 0;
}

#define RUN(expr) do { int rc = (expr); if (rc) return rc; } while (0)
int probe(void) {
    CHECK(smoke() == 0);
    start();
    Array v;
    CHECK(open_array(&v));
#if METHOD == 3 && !HEAP
    Array other;
    CHECK(!open_array(&other));
#endif
    RUN(check_empty(&v));
    RUN(check_busy(&v));
    RUN(check_move(&v));
#if METHOD == 3
    RUN(coexist(&v));
#endif
    RUN(check_failure(&v));
    CHECK(dispose(&v, identity()) == OK);
    CHECK(dispose(&v, identity()) == FOREIGN);
#if METHOD != 3
    calls = recorder.calls;
    CHECK(calls == (HEAP ? 6 : 8)); /* take, four resizes, drop, optional neighbor */
#endif
    CHECK(open_array(&v));
    RUN(check_limit(&v));
    CHECK(dispose(&v, identity()) == OK);
    RUN(check_growth());
    RUN(byte_control());
    stop_probe();
    return 0;
}

uint64_t result(int field) {
    switch (field) {
        case 0: return sizeof(Item);
        case 1: return sizeof(Array);
        case 2: return high_water;
        case 3: return (uint64_t)calls;
        case 4: return moved_bytes;
        case 5: return (uint64_t)(changed_address + 1);
        case 6: return sizeof(Row) - sizeof(i32) - sizeof(f64);
        default: return 0;
    }
}

/* Two separately observable calls on eight elements. */
static Array timed;
int prepare(void) {
    start();
    CHECK(open_array(&timed));
    CHECK(reserve(&timed, identity(), 8) == OK);
    for (int i = 1; i <= 8; ++i) CHECK(push(&timed, identity(), sample(i, 0)) == OK);
    moved_bytes = 0;
    return 0;
}
int cycle_once(void) {
    if (loan(&timed, 0, 8, true) != 0) return -1;
    return (int)loan(&timed, 0, 8, false);
}
int end_cycle(void) {
    CHECK(dispose(&timed, identity()) == OK);
    stop_probe();
    return 0;
}
