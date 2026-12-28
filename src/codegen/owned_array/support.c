/* 同梱の関数を、停止しても戻れる形で呼ぶ。生成名と regions は、この前に試験が定義する。 */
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
#if FIXED
    Control *region;
#endif
    SourceValue *source;
    ArrayValue *array;
    int64_t n;
    Outcome outcome;
} call;

#if FIXED
static void do_open(void) { *call.source = ARRAY_Fixed(call.region); call.outcome = SUCCEEDED; }
#endif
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
#if FIXED
    enum { REGIONS = sizeof regions / sizeof *regions };
    static Control before[REGIONS];
    for (int i = 0; i < REGIONS; i++) { before[i] = *regions[i]; }
#endif
    call.outcome = TRAPPED;
    if (setjmp(escape) == 0) { operation(); }
#if FIXED
    if (call.outcome != SUCCEEDED) {
        for (int i = 0; i < REGIONS; i++) {
            CHECK(before[i].BASE == regions[i]->BASE && before[i].CAPACITY == regions[i]->CAPACITY);
            CHECK(before[i].ACTIVE == regions[i]->ACTIVE && before[i].LIVE == regions[i]->LIVE);
        }
    }
#endif
    return call.outcome;
}

#if FIXED
static Outcome open(int region, SourceValue *a) {
    call.region = regions[region];
    call.source = a;
    return run(do_open);
}
#endif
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
