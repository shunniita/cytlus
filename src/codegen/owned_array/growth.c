#ifndef HEAP
#define HEAP 0
#endif
/* 容量の伸び方、失敗時の状態、移す要素の範囲を、手で決めた値と照合する。
   HEAP は、確保を記録する関数を差し込んだときだけ1になる。 */
static void do_reserve(void) {
    StepResult result = ARRAY_reserve(call.source, call.array, call.n);
    call.outcome = result.cytlus_tag == 0 ? SUCCEEDED : FAILED;
}
static void do_push(void) {
    StepResult result = ARRAY_push(call.source, call.array, (int32_t)call.n);
    call.outcome = result.cytlus_tag == 0 ? SUCCEEDED : FAILED;
}

static void same(const ArrayValue *left, const ArrayValue *right) {
    CHECK(left->DATA == right->DATA && left->LEN == right->LEN);
    CHECK(left->CAPACITY == right->CAPACITY && left->CONTROL == right->CONTROL);
}

/* 失敗と停止では、配列の4つの値も変わらない。 */
static Outcome grow(void (*operation)(void), SourceValue *a, ArrayValue *xs, int64_t n) {
    static ArrayValue before;
    before = *xs;
    call.source = a;
    call.array = xs;
    call.n = n;
    Outcome outcome = run(operation);
    if (outcome != SUCCEEDED) { same(&before, xs); }
    CHECK(xs->CONTROL == before.CONTROL);
    return outcome;
}
static Outcome reserve(SourceValue *a, ArrayValue *xs, int64_t n) { return grow(do_reserve, a, xs, n); }
static Outcome push(SourceValue *a, ArrayValue *xs, int64_t n) { return grow(do_push, a, xs, n); }

/* i 番目の要素が 7 - 3 * i の列であることを確かめる。 */
static int32_t value(int64_t i) { return (int32_t)(7 - 3 * i); }
static void holds(const ArrayValue *xs, int64_t len, int64_t capacity) {
    CHECK(xs->LEN == len && xs->CAPACITY == capacity);
    for (int64_t i = 0; i < len; i++) { CHECK(xs->DATA[i] == value(i)); }
}
static void fill(SourceValue *a, ArrayValue *xs, int64_t to) {
    while (xs->LEN < to) { CHECK(push(a, xs, value(xs->LEN)) == SUCCEEDED); }
}
/* 1つずつ `to` 個まで追加し、容量が変わった回数を返す。 */
static int changes(SourceValue *a, ArrayValue *xs, int64_t to) {
    int count = 0;
    while (xs->LEN < to) {
        int64_t capacity = xs->CAPACITY;
        CHECK(push(a, xs, value(xs->LEN)) == SUCCEEDED);
        count += xs->CAPACITY != capacity;
    }
    return count;
}

#if FIXED
static void fixed_steps(void) {
    static SourceValue a, b;
    static ArrayValue xs;
    static const int64_t capacities[] = { 1, 2, 4, 4, 8, 8, 8, 8, 9, 10 };
    CHECK(open(0, &a) == SUCCEEDED && open(1, &b) == SUCCEEDED);
    CHECK(create(&a, &xs, 0) == SUCCEEDED);
    /* 確保元の照合は、増分や空きの判定より先に決まる。 */
    CHECK(reserve(&b, &xs, 0) == TRAPPED && reserve(&b, &xs, -1) == TRAPPED);
    CHECK(reserve(&b, &xs, INT64_MAX) == TRAPPED && push(&b, &xs, 1) == TRAPPED);
    CHECK(reserve(&a, &xs, -1) == TRAPPED && reserve(&a, &xs, INT64_MIN) == TRAPPED);
    CHECK(reserve(&a, &xs, 0) == SUCCEEDED);
    holds(&xs, 0, 0);
    for (int64_t i = 0; i < 10; i++) {
        CHECK(push(&a, &xs, value(i)) == SUCCEEDED);
        holds(&xs, i + 1, capacities[i]);
        CHECK(xs.DATA == regions[0]->BASE && reserve(&b, &xs, 0) == TRAPPED);
    }
    CHECK(push(&a, &xs, 1) == FAILED && reserve(&a, &xs, 1) == FAILED);
    CHECK(reserve(&a, &xs, INT64_MAX) == FAILED && reserve(&a, &xs, 0) == SUCCEEDED);
    CHECK(reserve(&a, &xs, -1) == TRAPPED);
    holds(&xs, 10, 10);
    ARRAY_clear(&xs);
    holds(&xs, 0, 10);
    CHECK(xs.DATA == regions[0]->BASE && xs.CONTROL == regions[0]);
    fill(&a, &xs, 10);
    holds(&xs, 10, 10);
    CHECK(release(&a, &xs) == SUCCEEDED);

    /* 空き以内の増分は容量を変えず、足りなければ倍と必要数の大きいほうを試す。 */
    CHECK(create(&a, &xs, 3) == SUCCEEDED);
    fill(&a, &xs, 2);
    CHECK(reserve(&a, &xs, 1) == SUCCEEDED);
    holds(&xs, 2, 3);
    CHECK(reserve(&a, &xs, 2) == SUCCEEDED);
    holds(&xs, 2, 6);
    CHECK(reserve(&a, &xs, 9) == FAILED && reserve(&a, &xs, 8) == SUCCEEDED);
    holds(&xs, 2, 10);
    CHECK(release(&a, &xs) == SUCCEEDED);
    CHECK(finish(&a) == SUCCEEDED && finish(&b) == SUCCEEDED);
}

static void fixed_counts(void) {
    static SourceValue a;
    static ArrayValue xs;
    static const int64_t limits[] = { 10, 1023, 1024 };
    static const int expected[] = { 6, 521, 11 };
    for (int region = 0; region < 3; region++) {
        CHECK(regions[region]->CAPACITY == limits[region]);
        CHECK(open(region, &a) == SUCCEEDED && create(&a, &xs, 0) == SUCCEEDED);
        CHECK(changes(&a, &xs, limits[region]) == expected[region]);
        CHECK(push(&a, &xs, 1) == FAILED);
        holds(&xs, limits[region], limits[region]);
        CHECK(release(&a, &xs) == SUCCEEDED && finish(&a) == SUCCEEDED);
    }
}
#endif

#if FIXED
/* どの確保元の配列も、ほかの確保元を渡すと、空きや増分によらず何も変えずに停止する。
   移動した後の同じ領域と、別に作ったヒープの値は、同じ確保元として受理する。 */
static void owners(void) {
    enum { OWNERS = HEAP ? 3 : 2 };
    static SourceValue source[3], same[3];
    static ArrayValue xs;
    static const int64_t extras[] = { 0, 1, -1, INT64_MIN, INT64_MAX - 1, INT64_MAX };
    CHECK(open(0, &source[0]) == SUCCEEDED && open(1, &source[1]) == SUCCEEDED);
    same[0] = source[0];
    same[1] = source[1];
#if HEAP
    source[2] = ARRAY_Heap();
    same[2] = ARRAY_Heap();
#endif
    for (int owner = 0; owner < OWNERS; owner++) {
        for (int64_t capacity = 0; capacity <= 4; capacity += 4) {
            CHECK(create(&source[owner], &xs, capacity) == SUCCEEDED);
            fill(&source[owner], &xs, capacity / 2);
#if HEAP
            int made = attempts, freed = releases;
#endif
            for (int other = 0; other < OWNERS; other++) {
                if (other == owner) { continue; }
                for (int i = 0; i < (int)(sizeof extras / sizeof *extras); i++) {
                    CHECK(reserve(&source[other], &xs, extras[i]) == TRAPPED);
                }
                CHECK(push(&source[other], &xs, 1) == TRAPPED);
                CHECK(release(&source[other], &xs) == TRAPPED);
                holds(&xs, capacity / 2, capacity);
            }
#if HEAP
            CHECK(attempts == made && releases == freed);
#endif
            CHECK(reserve(&same[owner], &xs, 0) == SUCCEEDED);
            CHECK(push(&same[owner], &xs, value(xs.LEN)) == SUCCEEDED);
            holds(&xs, capacity / 2 + 1, capacity == 0 ? 1 : 4);
            CHECK(reserve(&same[owner], &xs, -1) == TRAPPED);
            CHECK(release(&same[owner], &xs) == SUCCEEDED);
        }
    }
    CHECK(finish(&same[0]) == SUCCEEDED && finish(&same[1]) == SUCCEEDED);
}
#endif

#if HEAP
static void heap_steps(void) {
    static SourceValue h;
    static ArrayValue xs, huge;
    const size_t size = sizeof(int32_t);
    h = ARRAY_Heap();
    CHECK(create(&h, &xs, 0) == SUCCEEDED && attempts == 0);
    CHECK(push(&h, &xs, value(0)) == SUCCEEDED);
    CHECK(attempts == 1 && last_size == size && releases == 0);
    fill(&h, &xs, 3);
    holds(&xs, 3, 4);
    CHECK(successes == 3 && releases == 2 && xs.DATA == last_data);

    /* 有効な3要素だけが移り、`長さ..容量` にあった値は新しい領域に現れない。 */
    int32_t *old = xs.DATA;
    old[3] = 1234;
    CHECK(reserve(&h, &xs, 2) == SUCCEEDED && last_size == 8 * size);
    holds(&xs, 3, 8);
    CHECK(last_released == old && releases == 3);
    static unsigned char mark[sizeof(int32_t)];
    memset(mark, 0xA5, sizeof mark);
    for (int i = 3; i < 8; i++) { CHECK(memcmp(&xs.DATA[i], mark, sizeof mark) == 0); }
    CHECK(reserve(&h, &xs, 5) == SUCCEEDED && reserve(&h, &xs, 0) == SUCCEEDED && attempts == 4);

    /* 倍増だけが失敗すれば、必要数ちょうどで成功する。 */
    fill(&h, &xs, 8);
    failing_attempt = attempts + 1;
    CHECK(push(&h, &xs, value(8)) == SUCCEEDED && attempts == 6 && last_size == 9 * size);
    holds(&xs, 9, 9);
    /* 両方が失敗すれば何も変わらず、その後も追加できる。 */
    failing_attempt = attempts + 1;
    failing_count = 2;
    CHECK(push(&h, &xs, value(9)) == FAILED && attempts == 8 && last_size == 10 * size);
    holds(&xs, 9, 9);
    CHECK(reserve(&h, &xs, -1) == TRAPPED && attempts == 8);
    CHECK(push(&h, &xs, value(9)) == SUCCEEDED && last_size == 18 * size);
    holds(&xs, 10, 18);

    /* 大きさか個数を表せない要求は、確保を試みずに失敗する。 */
    int64_t limit = (int64_t)((SIZE_MAX < INT64_MAX ? SIZE_MAX : INT64_MAX) / sizeof(int32_t));
    int before = attempts;
    CHECK(reserve(&h, &xs, INT64_MAX) == FAILED && reserve(&h, &xs, INT64_MAX - 10) == FAILED);
    CHECK(reserve(&h, &xs, limit) == FAILED && attempts == before);
    CHECK(reserve(&h, &xs, limit - 10) == FAILED && attempts == before + 1);
    CHECK(last_size == (size_t)limit * size);
    huge = xs;
    huge.LEN = huge.CAPACITY = INT64_MAX - 1;
    CHECK(reserve(&h, &huge, 2) == FAILED && push(&h, &huge, 1) == FAILED);
    CHECK(attempts == before + 1);
    holds(&xs, 10, 18);

    ARRAY_clear(&xs);
    CHECK(xs.LEN == 0 && xs.CAPACITY == 18);
    fill(&h, &xs, 18);
    CHECK(attempts == before + 1);
    old = xs.DATA;
    CHECK(release(&h, &xs) == SUCCEEDED && last_released == old && successes == releases);
    CHECK(finish(&h) == SUCCEEDED);
}

static void heap_counts(void) {
    static SourceValue h;
    static ArrayValue xs;
    h = ARRAY_Heap();
    largest_size = 1 << 20;
    for (int64_t count = 1023; count <= 1024; count++) {
        int before = successes;
        CHECK(create(&h, &xs, 0) == SUCCEEDED && changes(&h, &xs, count) == 11);
        CHECK(successes - before == 11);
        holds(&xs, count, 1024);
        CHECK(release(&h, &xs) == SUCCEEDED && successes == releases);
    }
}
#endif

int main(void) {
#if FIXED
    fixed_steps();
    fixed_counts();
#endif
#if HEAP
#if FIXED
    /* 固定領域は、一度も確保せずに上限まで伸びている。 */
    CHECK(attempts == 0);
#endif
    heap_steps();
    heap_counts();
#endif
#if FIXED
    owners();
#endif
    return 0;
}
