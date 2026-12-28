/* 要素数4の固定領域2つを、同梱の関数だけで操作する。生成名と regions は、この前に試験が定義する。 */
#ifdef __MINGW32__
/* 停止の入口の無限ループを Windows の巻き戻しが関数の終わりと誤認して落ちるので、巻き戻さずに戻る。 */
#undef setjmp
#define setjmp(environment) _setjmp((environment), NULL)
#endif

#define CHECK(condition) \
    do { \
        if (!(condition)) { fprintf(stderr, "line %d: %s\n", __LINE__, #condition); exit(1); } \
    } while (0)

typedef enum { FAILED, SUCCEEDED, TRAPPED } Outcome;

static jmp_buf escape;
#if HOSTED
void harness_abort(void) { longjmp(escape, 1); }
#else
void cytlus_trap_handler(void) { longjmp(escape, 1); }
#endif

/* setjmp をまたぐ局所変数は値が不定になり得るので、呼び出しの引数は静的に置く。 */
static struct {
    Control *region;
    SourceValue *source;
    ArrayValue *array;
    int64_t n;
    Outcome outcome;
} call;

static void do_open(void) { *call.source = ARRAY_Fixed(call.region); call.outcome = SUCCEEDED; }
static void do_finish(void) { ARRAY_Finish(*call.source); call.outcome = SUCCEEDED; }
static void do_free(void) { ARRAY_Free(call.source, *call.array); call.outcome = SUCCEEDED; }
static void do_create(void) {
    CreateResult result = ARRAY_Create(call.source, call.n);
    call.outcome = FAILED;
    if (result.cytlus_tag == 0) {
        *call.array = result.cytlus_payload.cytlus_variant_0.cytlus_field_0;
        call.outcome = SUCCEEDED;
    }
}

/* 成功以外では、どの領域も変わらないことまで確かめる。 */
static Outcome run(void (*operation)(void)) {
    static Control before[2];
    for (int i = 0; i < 2; i++) { before[i] = *regions[i]; }
    call.outcome = TRAPPED;
    if (setjmp(escape) == 0) { operation(); }
    if (call.outcome != SUCCEEDED) {
        for (int i = 0; i < 2; i++) {
            CHECK(before[i].BASE == regions[i]->BASE && before[i].CAPACITY == regions[i]->CAPACITY);
            CHECK(before[i].ACTIVE == regions[i]->ACTIVE && before[i].LIVE == regions[i]->LIVE);
        }
    }
    return call.outcome;
}

static Outcome open(int region, SourceValue *a) {
    call.region = regions[region];
    call.source = a;
    return run(do_open);
}
static Outcome finish(SourceValue *a) { call.source = a; return run(do_finish); }
static Outcome create(SourceValue *a, ArrayValue *xs, int64_t n) {
    call.source = a;
    call.array = xs;
    call.n = n;
    return run(do_create);
}
static Outcome release(SourceValue *a, ArrayValue *xs) {
    call.source = a;
    call.array = xs;
    return run(do_free);
}

static void created(const SourceValue *a, const ArrayValue *xs, int64_t capacity) {
    CHECK(xs->LEN == 0 && xs->CAPACITY == capacity);
    CHECK(xs->DATA == a->CONTROL->BASE && xs->CONTROL == a->CONTROL);
    CHECK(a->CONTROL->LIVE && a->CONTROL->ACTIVE);
}

int main(void) {
    static SourceValue a, b, again;
    static ArrayValue xs, ys, unused;
    CHECK(sizeof regions / sizeof *regions == 2 && regions[0]->BASE != regions[1]->BASE);
    for (int round = 0; round < 2; round++) {
        CHECK(open(0, &a) == SUCCEEDED && a.CONTROL == regions[0]);
        CHECK(open(0, &again) == TRAPPED);
        CHECK(create(&a, &unused, -1) == TRAPPED && create(&a, &unused, INT64_MIN) == TRAPPED);
        CHECK(create(&a, &unused, 5) == FAILED && create(&a, &unused, INT64_MAX) == FAILED);
        for (int64_t capacity = 0; capacity <= 4; capacity++) {
            CHECK(create(&a, &xs, capacity) == SUCCEEDED);
            created(&a, &xs, capacity);
            /* 生存中は容量0でも作れず、負の容量は空きの判定より先に停止する。 */
            CHECK(create(&a, &unused, 0) == FAILED && create(&a, &unused, 5) == FAILED);
            CHECK(create(&a, &unused, -1) == TRAPPED);
            CHECK(open(0, &again) == TRAPPED && finish(&a) == TRAPPED);
            CHECK(open(1, &b) == SUCCEEDED);
            /* 別の領域へは、作れない容量0の配列でも返せない。 */
            CHECK(release(&b, &xs) == TRAPPED);
            CHECK(create(&b, &ys, capacity) == SUCCEEDED);
            created(&b, &ys, capacity);
            CHECK(release(&b, &xs) == TRAPPED && release(&a, &ys) == TRAPPED);
            CHECK(release(&a, &xs) == SUCCEEDED && !regions[0]->LIVE && regions[1]->LIVE);
            CHECK(release(&b, &ys) == SUCCEEDED && finish(&b) == SUCCEEDED);
        }
        CHECK(finish(&a) == SUCCEEDED && !regions[0]->ACTIVE && !regions[1]->ACTIVE);
    }
    return 0;
}
