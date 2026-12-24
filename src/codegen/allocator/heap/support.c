#include <stdio.h>
#include <string.h>

#define CHECK(condition) \
    do { \
        if (!(condition)) { fprintf(stderr, "line %d: %s\n", __LINE__, #condition); exit(1); } \
    } while (0)

static Heap machine;
static Block block;

static bool allocate(Block *target, int64_t n) {
    cytlus_generic_enum_1 result = @Heap(Alloc)@(&machine, n);
    if (result.cytlus_tag != 0) {
        CHECK(result.cytlus_tag == 1);
        CHECK(result.cytlus_payload.cytlus_variant_1.cytlus_field_0.cytlus_tag == 0);
        return false;
    }
    *target = result.cytlus_payload.cytlus_variant_0.cytlus_field_0;
    CHECK(target->cytlus_alloc_block_data != NULL);
    CHECK(target->cytlus_alloc_block_len == n);
    CHECK(target->cytlus_alloc_block_owner == NULL);
    CHECK(target->cytlus_alloc_block_start == 0);
    return true;
}

static bool resize(Block *target, int64_t n) {
    /* 同じヒープを指す別の値から操作しても、確保元は一致する。 */
    Heap other = @HeapCreate@();
    Block before = *target;
    bool succeeded = @Heap(Resize)@(&other, target, n).cytlus_tag == 0;
    CHECK(target->cytlus_alloc_block_len == (succeeded ? n : before.cytlus_alloc_block_len));
    CHECK(succeeded || target->cytlus_alloc_block_data == before.cytlus_alloc_block_data);
    CHECK(target->cytlus_alloc_block_data != NULL);
    CHECK(target->cytlus_alloc_block_owner == NULL);
    CHECK(target->cytlus_alloc_block_start == 0);
    return succeeded;
}

static void release(Block target) { @Heap(Free)@(&machine, target); }

/* 0 は消し忘れと区別できないので、1から始まる値を書く。 */
static void fill(Block *target) {
    for (int64_t i = 0; i < target->cytlus_alloc_block_len; i++) {
        target->cytlus_alloc_block_data[i] = (uint8_t)(i % 251 + 1);
    }
}

/* 先頭の kept バイトが fill の値、残りが0であることを確かめる。 */
static void holds(const Block *target, int64_t kept) {
    for (int64_t i = 0; i < target->cytlus_alloc_block_len; i++) {
        CHECK(target->cytlus_alloc_block_data[i] == (i < kept ? (uint8_t)(i % 251 + 1) : 0));
    }
}
