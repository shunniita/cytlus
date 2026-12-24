/* 停止を数え、評価された順と C に渡った範囲を記録する。
   生成 C の後に置く。どの関数を使うかは試験によるので、警告を避けて外部リンケージにする。 */
#ifdef __MINGW32__
/* 停止の入口の無限ループを Windows の巻き戻しが関数の終わりと誤認して落ちるので、巻き戻さずに戻る。 */
#undef setjmp
#define setjmp(environment) _setjmp((environment), NULL)
#endif
#define CHECK(condition) \
    do { \
        if (!(condition)) { \
            fprintf(stderr, "line %d: %s [%s]\n", __LINE__, #condition, record); \
            exit(1); \
        } \
    } while (0)

static jmp_buf escape;
static int traps;
static char record[4096];
uint8_t *exposed;
static uint8_t before[8];

static void trapped(void) { traps++; longjmp(escape, 1); }
#if HOSTED
void harness_abort(void) { trapped(); }
#else
void cytlus_trap_handler(void) { trapped(); }
#endif

int64_t t(int64_t n) {
    size_t used = strlen(record);
    snprintf(record + used, sizeof record - used, "%lld ", (long long)n);
    return n;
}
uint8_t t8(uint8_t n) { return (uint8_t)t(n); }

int64_t c_sum(const uint8_t *data, size_t n) {
    int64_t sum = 0;
    CHECK(data != NULL);
    for (size_t i = 0; i < n; i++) { sum += data[i]; }
    return t((int64_t)n * 1000 + sum);
}
void c_add(uint8_t *data, int32_t n, uint8_t by) {
    CHECK(data != NULL);
    for (int32_t i = 0; i < n; i++) { data[i] = (uint8_t)(data[i] + by); }
}
void expose(uint8_t *data, size_t n) {
    CHECK(n == sizeof before);
    exposed = data;
    memcpy(before, data, n);
}

static void reset(void) {
    record[0] = 0;
    traps = 0;
}

void expect(const char *name, int64_t (*run)(void), const char *order, int64_t value) {
    reset();
    if (setjmp(escape) == 0) {
        int64_t actual = run();
        if (traps == 0 && actual == value && strcmp(record, order) == 0) { return; }
        fprintf(stderr, "%s: %lld [%s], expected %lld [%s]\n", name, (long long)actual, record,
                (long long)value, order);
    } else {
        fprintf(stderr, "%s: stopped after [%s]\n", name, record);
    }
    exit(1);
}

enum { ELEMENT_OPERATIONS = 5, OPERATIONS = 11 };

/* 要素の操作は 0 <= i < 8、範囲の操作は 0 <= i <= 8 だけで完了する。
   停止は後始末を飛ばすので、次の呼び出しのために `regions` を使用前へ戻す。 */
#define ACT(function, type, value, inside, boundary) \
    for (volatile int32_t operation = 0; operation < OPERATIONS; operation++) { \
        bool completes = (inside) || ((boundary) && operation >= ELEMENT_OPERATIONS); \
        reset(); \
        if (setjmp(escape) == 0) { \
            function(operation, (type)(value)); \
            CHECK(completes && traps == 0 && record[0] != 0); \
        } else { \
            if (completes) { fprintf(stderr, "%s(%d, %s)\n", #function, (int)operation, #value); } \
            CHECK(!completes && traps == 1 && record[0] == 0); \
            CHECK(memcmp(exposed, before, sizeof before) == 0); \
            for (int region = 0; region < 8; region++) { regions[region]->cytlus_alloc_active = false; } \
        } \
    }
#define COMMON(function, type) \
    ACT(function, type, 0, true, true) \
    ACT(function, type, 7, true, true) \
    ACT(function, type, 8, false, true) \
    ACT(function, type, 9, false, false)
#define SIGNED(function, type, min, max) \
    COMMON(function, type) \
    ACT(function, type, -1, false, false) \
    ACT(function, type, min, false, false) \
    ACT(function, type, max, false, false)
/* 32ビット以下へ切り詰めると範囲内に見える値も試す。 */
#define UNSIGNED(function, type, max) \
    COMMON(function, type) \
    ACT(function, type, max, false, false)
#define TRUNCATED(function, type) \
    ACT(function, type, INT64_C(0x100000000), false, false)
#define ALL_TYPES(source) \
    SIGNED(source##_i8, int8_t, INT8_MIN, INT8_MAX) \
    SIGNED(source##_i16, int16_t, INT16_MIN, INT16_MAX) \
    SIGNED(source##_i32, int32_t, INT32_MIN, INT32_MAX) \
    SIGNED(source##_i64, int64_t, INT64_MIN, INT64_MAX) \
    UNSIGNED(source##_u8, uint8_t, UINT8_MAX) \
    UNSIGNED(source##_u16, uint16_t, UINT16_MAX) \
    UNSIGNED(source##_u32, uint32_t, UINT32_MAX) \
    UNSIGNED(source##_u64, uint64_t, UINT64_MAX) \
    TRUNCATED(source##_i64, int64_t) \
    TRUNCATED(source##_u64, uint64_t)
