/* ヒープでの確保の回数と大きさ、確保元の照合を確かめる。 */
static SourceValue h, other;
static ArrayValue xs, ys, unused;

static void sizes(void) {
    int64_t limit = (int64_t)((SIZE_MAX < INT64_MAX ? SIZE_MAX : INT64_MAX) / sizeof(int32_t));
    int before = attempts;
    CHECK(create(&h, &unused, INT64_MAX) == FAILED && create(&h, &unused, limit + 1) == FAILED);
    CHECK(attempts == before);
    CHECK(create(&h, &unused, limit) == FAILED && attempts == before + 1);
    CHECK(last_size == (size_t)limit * sizeof(int32_t));
    failing_attempt = attempts + 1;
    CHECK(create(&h, &unused, 3) == FAILED && last_size == 3 * sizeof(int32_t));
    CHECK(create(&h, &unused, -1) == TRAPPED && create(&h, &unused, INT64_MIN) == TRAPPED);
    CHECK(attempts == before + 2 && successes == 0 && releases == 0);
}

static void values(void) {
    /* 容量0は確保せず、解放にも渡さない。 */
    CHECK(create(&h, &xs, 0) == SUCCEEDED && create(&h, &ys, 0) == SUCCEEDED);
    CHECK(xs.DATA == &EMPTY && ys.DATA == &EMPTY && xs.LEN == 0 && xs.CAPACITY == 0);
    CHECK(release(&other, &xs) == SUCCEEDED && release(&h, &ys) == SUCCEEDED);
    CHECK(successes == 0 && releases == 0);
    /* 何本でも同時に持て、別々に作ったヒープの値でも解放できる。 */
    CHECK(create(&h, &xs, 3) == SUCCEEDED && last_size == 3 * sizeof(int32_t));
    CHECK(xs.DATA == last_data && xs.LEN == 0 && xs.CAPACITY == 3 && xs.CONTROL == NULL);
    CHECK(create(&other, &ys, 1) == SUCCEEDED && ys.DATA == last_data && ys.CAPACITY == 1);
    int32_t *first = xs.DATA, *second = ys.DATA;
    CHECK(release(&other, &xs) == SUCCEEDED && last_released == first);
    CHECK(finish(&h) == SUCCEEDED && finish(&other) == SUCCEEDED);
    CHECK(release(&h, &ys) == SUCCEEDED && last_released == second);
    CHECK(successes == 2 && releases == 2);
}

#if FIXED
static void mixed(void) {
    static SourceValue a;
    static ArrayValue zs;
    int before = attempts;
    CHECK(open(0, &a) == SUCCEEDED);
    for (int64_t capacity = 0; capacity <= 4; capacity += 4) {
        CHECK(create(&a, &zs, capacity) == SUCCEEDED && attempts == before);
        CHECK(zs.DATA == regions[0]->BASE && zs.CONTROL == regions[0]);
        CHECK(create(&h, &xs, capacity) == SUCCEEDED && xs.CONTROL == NULL);
        before = attempts;
        int freed = releases;
        CHECK(release(&h, &zs) == TRAPPED && release(&a, &xs) == TRAPPED);
        CHECK(releases == freed && finish(&a) == TRAPPED);
        CHECK(release(&a, &zs) == SUCCEEDED && releases == freed);
        CHECK(release(&h, &xs) == SUCCEEDED && releases == freed + (capacity != 0));
    }
    CHECK(finish(&a) == SUCCEEDED && !regions[0]->ACTIVE);
}
#endif

int main(void) {
    h = ARRAY_Heap();
    other = ARRAY_Heap();
    CHECK(h.CONTROL == NULL && other.CONTROL == NULL);
    sizes();
    values();
#if FIXED
    mixed();
#endif
    CHECK(successes == releases);
    return 0;
}
