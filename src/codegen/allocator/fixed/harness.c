/* 同梱の関数を直接呼び、結果を手で決めた操作列と、バイトごとの持ち主で表した模型に照合する。
   生成名のマクロ、確保元の一覧 regions、結果の型は、この前に試験が定義する。 */
#ifdef __MINGW32__
/* 停止の入口の無限ループを Windows の巻き戻しが関数の終わりと誤認して落ちるので、巻き戻さずに戻る。 */
#undef setjmp
#define setjmp(environment) _setjmp((environment), NULL)
#endif

#define CHECK(condition) \
    do { \
        if (!(condition)) { fprintf(stderr, "line %d: %s\n", __LINE__, #condition); exit(1); } \
    } while (0)

enum { LARGEST = 100, REGIONS = sizeof regions / sizeof *regions };
enum { SIXTEEN, HUNDRED, SMALL, OTHER };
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
    FixedValue *owner;
    BlockValue *block;
    int64_t n;
    Outcome outcome;
} call;

static Outcome run(void (*operation)(void)) {
    call.outcome = TRAPPED;
    if (setjmp(escape) == 0) { operation(); }
    return call.outcome;
}

static void do_init(void) {
    *call.owner = INIT(call.region);
    call.outcome = SUCCEEDED;
}
static void do_finish(void) {
    FINISH(*call.owner);
    call.outcome = SUCCEEDED;
}
static void do_alloc(void) {
    AllocResult result = ALLOC(call.owner, call.n);
    if (result.cytlus_tag == 0) {
        *call.block = result.cytlus_payload.cytlus_variant_0.cytlus_field_0;
        call.outcome = SUCCEEDED;
    } else {
        call.outcome = FAILED;
    }
}
static void do_resize(void) {
    call.outcome = RESIZE(call.owner, call.block, call.n).cytlus_tag == 0 ? SUCCEEDED : FAILED;
}
static void do_free(void) {
    FREE(call.owner, *call.block);
    call.outcome = SUCCEEDED;
}

static struct {
    Control control;
    uint8_t bytes[LARGEST];
} before[REGIONS];
static BlockValue block_before;

static void snapshot(const BlockValue *block) {
    for (int i = 0; i < REGIONS; i++) {
        memcpy(&before[i].control, regions[i], sizeof(Control));
        memcpy(before[i].bytes, regions[i]->BASE, (size_t)regions[i]->CAPACITY);
    }
    if (block != NULL) { memcpy(&block_before, block, sizeof block_before); }
}

static void unchanged(const BlockValue *block) {
    for (int i = 0; i < REGIONS; i++) {
        CHECK(memcmp(&before[i].control, regions[i], sizeof(Control)) == 0);
        CHECK(memcmp(before[i].bytes, regions[i]->BASE, (size_t)regions[i]->CAPACITY) == 0);
    }
    if (block != NULL) { CHECK(memcmp(&block_before, block, sizeof block_before) == 0); }
}

/* 成功以外では、どの領域もブロックも変わらないことまで確かめる。 */
static Outcome checked(void (*operation)(void), FixedValue *a, BlockValue *b, int64_t n) {
    call.owner = a;
    call.block = b;
    call.n = n;
    snapshot(b);
    Outcome outcome = run(operation);
    if (outcome != SUCCEEDED) { unchanged(b); }
    return outcome;
}

static Outcome start(int region, FixedValue *a) {
    call.region = regions[region];
    return checked(do_init, a, NULL, 0);
}
static Outcome stop(FixedValue *a) { return checked(do_finish, a, NULL, 0); }
static Outcome resize(FixedValue *a, BlockValue *b, int64_t n) { return checked(do_resize, a, b, n); }
static Outcome release(FixedValue *a, BlockValue *b) { return checked(do_free, a, b, 0); }
static Outcome request(FixedValue *a, int64_t n) {
    BlockValue unused;
    memset(&unused, 0, sizeof unused);
    return checked(do_alloc, a, &unused, n);
}

static bool holds(const BlockValue *b, int64_t from, int64_t to, uint8_t byte) {
    for (int64_t i = from; i < to; i++) {
        if (b->DATA[i] != byte) { return false; }
    }
    return true;
}

/* 0で渡されることを確かめてから `fill` で埋める。 */
static BlockValue take(FixedValue *a, int64_t n, uint8_t fill) {
    BlockValue b;
    memset(&b, 0, sizeof b);
    CHECK(checked(do_alloc, a, &b, n) == SUCCEEDED);
    CHECK(b.LEN == n && b.OWNER == a->FIXED_CONTROL && b.DATA != NULL);
    CHECK(holds(&b, 0, n, 0));
    memset(b.DATA, fill, (size_t)n);
    return b;
}

/* 確保できる最大の長さを、確保と解放だけで測る。 */
static int64_t remaining(FixedValue *a) {
    for (int64_t n = LARGEST; n > 0; n--) {
        BlockValue b;
        memset(&b, 0, sizeof b);
        if (checked(do_alloc, a, &b, n) == SUCCEEDED) {
            CHECK(release(a, &b) == SUCCEEDED);
            return n;
        }
    }
    return 0;
}

static void sequential_allocation(void) {
    FixedValue a;
    CHECK(start(SIXTEEN, &a) == SUCCEEDED);
    BlockValue one = take(&a, 1, 1), rest = take(&a, 15, 2), empty = take(&a, 0, 0);
    CHECK(request(&a, 1) == FAILED);
    CHECK(remaining(&a) == 0);
    CHECK(holds(&one, 0, 1, 1) && holds(&rest, 0, 15, 2));
    CHECK(release(&a, &one) == SUCCEEDED);
    CHECK(request(&a, 1) == FAILED);
    CHECK(release(&a, &rest) == SUCCEEDED);
    BlockValue whole = take(&a, 16, 3);
    CHECK(request(&a, 1) == FAILED);
    CHECK(release(&a, &whole) == SUCCEEDED);
    CHECK(stop(&a) == TRAPPED);
    CHECK(release(&a, &empty) == SUCCEEDED);
    CHECK(stop(&a) == SUCCEEDED);
}

static void holes(void) {
    FixedValue a;
    CHECK(start(HUNDRED, &a) == SUCCEEDED);
    BlockValue first = take(&a, 40, 1), middle = take(&a, 30, 2), last = take(&a, 30, 3);
    CHECK(remaining(&a) == 0);
    CHECK(release(&a, &middle) == SUCCEEDED);
    CHECK(remaining(&a) == 0);
    CHECK(release(&a, &last) == SUCCEEDED);
    CHECK(remaining(&a) == 30);
    CHECK(request(&a, 60) == FAILED);
    BlockValue again = take(&a, 30, 4);
    CHECK(holds(&first, 0, 40, 1));
    CHECK(resize(&a, &again, 0) == SUCCEEDED);
    CHECK(resize(&a, &first, 0) == SUCCEEDED);
    CHECK(first.LEN == 0 && again.LEN == 0);
    BlockValue whole = take(&a, 100, 5);
    CHECK(request(&a, 1) == FAILED);
    CHECK(release(&a, &whole) == SUCCEEDED);
    CHECK(release(&a, &first) == SUCCEEDED);
    CHECK(stop(&a) == TRAPPED);
    CHECK(release(&a, &again) == SUCCEEDED);
    CHECK(stop(&a) == SUCCEEDED);
}

static void middle_growth(void) {
    FixedValue a;
    CHECK(start(HUNDRED, &a) == SUCCEEDED);
    BlockValue first = take(&a, 20, 1), second = take(&a, 20, 2);
    uint8_t *place = second.DATA;
    CHECK(resize(&a, &first, 61) == FAILED);
    CHECK(resize(&a, &first, 50) == SUCCEEDED);
    CHECK(first.LEN == 50 && holds(&first, 0, 20, 1) && holds(&first, 20, 50, 0));
    CHECK(second.DATA == place && second.LEN == 20 && holds(&second, 0, 20, 2));
    CHECK(remaining(&a) == 10);
    CHECK(release(&a, &second) == SUCCEEDED);
    CHECK(release(&a, &first) == SUCCEEDED);
    CHECK(remaining(&a) == 100);
    CHECK(stop(&a) == SUCCEEDED);
}

static void shrinking_when_full(void) {
    FixedValue a;
    CHECK(start(HUNDRED, &a) == SUCCEEDED);
    BlockValue first = take(&a, 60, 1), last = take(&a, 40, 2);
    CHECK(resize(&a, &first, 20) == SUCCEEDED);
    CHECK(first.LEN == 20 && holds(&first, 0, 20, 1));
    CHECK(remaining(&a) == 0);
    CHECK(resize(&a, &first, 21) == FAILED);
    CHECK(resize(&a, &last, 19) == SUCCEEDED);
    CHECK(resize(&a, &first, 21) == SUCCEEDED);
    CHECK(first.LEN == 21 && holds(&first, 0, 20, 1) && first.DATA[20] == 0);
    CHECK(last.LEN == 19 && holds(&last, 0, 19, 2));
    CHECK(remaining(&a) == 0);
    CHECK(release(&a, &first) == SUCCEEDED);
    CHECK(remaining(&a) == 21);
    CHECK(release(&a, &last) == SUCCEEDED);
    CHECK(stop(&a) == SUCCEEDED);
}

static void zeroing(void) {
    FixedValue a;
    CHECK(start(SIXTEEN, &a) == SUCCEEDED);
    BlockValue b = take(&a, 12, 0xff);
    CHECK(resize(&a, &b, 5) == SUCCEEDED);
    CHECK(remaining(&a) == 11);
    CHECK(resize(&a, &b, 5) == SUCCEEDED);
    CHECK(remaining(&a) == 11);
    CHECK(resize(&a, &b, 12) == SUCCEEDED);
    CHECK(b.LEN == 12 && holds(&b, 0, 5, 0xff) && holds(&b, 5, 12, 0));
    CHECK(remaining(&a) == 4);
    memset(b.DATA, 0xff, 12);
    CHECK(release(&a, &b) == SUCCEEDED);
    b = take(&a, 16, 0xff);
    CHECK(release(&a, &b) == SUCCEEDED);
    CHECK(stop(&a) == SUCCEEDED);
    /* 次の使用期間にも前の内容は見えない。 */
    CHECK(start(SIXTEEN, &a) == SUCCEEDED);
    b = take(&a, 16, 0xff);
    CHECK(release(&a, &b) == SUCCEEDED);
    CHECK(stop(&a) == SUCCEEDED);
}

static void live_limit(void) {
    FixedValue a;
    Control *state = regions[SIXTEEN];
    CHECK(start(SIXTEEN, &a) == SUCCEEDED);
    BlockValue full = take(&a, 16, 1);
    state->LIVE = UINTMAX_MAX - 1;
    BlockValue empty = take(&a, 0, 0);
    CHECK(state->LIVE == UINTMAX_MAX);
    const int64_t requests[] = { 0, 1, 16, INT64_MAX };
    for (int exhausted = 1; exhausted >= 0; exhausted--) {
        for (size_t i = 0; i < sizeof requests / sizeof *requests; i++) {
            CHECK(request(&a, requests[i]) == TRAPPED);
        }
        CHECK(resize(&a, &full, 17) == FAILED);
        CHECK(resize(&a, &full, 8) == SUCCEEDED);
        CHECK(state->LIVE == UINTMAX_MAX);
    }
    CHECK(resize(&a, &empty, 3) == SUCCEEDED);
    CHECK(resize(&a, &empty, 5) == SUCCEEDED);
    CHECK(resize(&a, &full, 0) == SUCCEEDED);
    CHECK(resize(&a, &empty, 0) == SUCCEEDED);
    CHECK(state->LIVE == UINTMAX_MAX);
    for (int64_t n = 0; n < 17; n += 16) {
        CHECK(release(&a, &empty) == SUCCEEDED);
        CHECK(state->LIVE == UINTMAX_MAX - 1);
        CHECK(request(&a, 17) == FAILED);
        empty = take(&a, n, 2);
        CHECK(request(&a, 0) == TRAPPED);
    }
    state->LIVE = 2;
    CHECK(release(&a, &empty) == SUCCEEDED);
    CHECK(release(&a, &full) == SUCCEEDED);
    CHECK(stop(&a) == SUCCEEDED);
}

static void misuse(void) {
    FixedValue a, b, again;
    CHECK(start(SIXTEEN, &a) == SUCCEEDED);
    CHECK(start(SIXTEEN, &again) == TRAPPED);
    CHECK(start(HUNDRED, &b) == SUCCEEDED);
    BlockValue blocks[] = { take(&a, 5, 1), take(&a, 0, 0) };
    BlockValue others[] = { take(&b, 5, 2), take(&b, 0, 0) };
    CHECK(start(SIXTEEN, &again) == TRAPPED);
    const int64_t lengths[] = { INT64_MIN, -1, 0, 3, 5, 8, INT64_MAX };
    for (int i = 0; i < 2; i++) {
        for (size_t j = 0; j < sizeof lengths / sizeof *lengths; j++) {
            CHECK(resize(&b, &blocks[i], lengths[j]) == TRAPPED);
            CHECK(resize(&a, &others[i], lengths[j]) == TRAPPED);
        }
        CHECK(release(&b, &blocks[i]) == TRAPPED);
        CHECK(release(&a, &others[i]) == TRAPPED);
        CHECK(resize(&a, &blocks[i], -1) == TRAPPED);
    }
    CHECK(request(&a, -1) == TRAPPED);
    CHECK(stop(&a) == TRAPPED);
    for (int i = 0; i < 2; i++) {
        CHECK(release(&a, &blocks[i]) == SUCCEEDED);
        CHECK(release(&b, &others[i]) == SUCCEEDED);
    }
    /* 空きが全容量に戻っても、終了するまでは使用中のまま。 */
    CHECK(start(SIXTEEN, &again) == TRAPPED);
    CHECK(stop(&a) == SUCCEEDED);
    CHECK(stop(&a) == TRAPPED);
    CHECK(stop(&b) == SUCCEEDED);
    Control *state = regions[SIXTEEN];
    state->TOP = 3;
    state->POSITIVE = 2;
    state->LIVE = 1;
    CHECK(start(SIXTEEN, &a) == SUCCEEDED);
    CHECK(state->TOP == 0 && state->POSITIVE == 0 && state->LIVE == 0);
    CHECK(stop(&a) == SUCCEEDED);
}

/* 模型は1バイトごとに持ち主を記録する。VACANT は末尾の空き、HOLE は再利用しない途中の穴。 */
enum { CELLS = 6, HANDLES = 3, HOLE = HANDLES, VACANT, KINDS };
enum { MODELS = 125000 };
typedef struct {
    int cell[CELLS];
    bool live[HANDLES];
} Model;

static int model_length(const Model *m, int h) {
    int n = 0;
    for (int i = 0; i < CELLS; i++) { n += m->cell[i] == h; }
    return n;
}
static int model_vacant(const Model *m) { return model_length(m, VACANT); }
static int model_first(const Model *m, int h) {
    int i = 0;
    while (i < CELLS && m->cell[i] != h) { i++; }
    return i;
}
static bool model_last(const Model *m, int h) {
    int used = CELLS - model_vacant(m);
    return used > 0 && m->cell[used - 1] == h;
}
static void model_append(Model *m, int h, int n) {
    int from = CELLS - model_vacant(m);
    for (int i = from; i < from + n; i++) { m->cell[i] = h; }
}
static void model_shrink(Model *m, int h, int keep) {
    int left = model_last(m, h) ? VACANT : HOLE;
    bool occupied = false;
    for (int i = 0; i < CELLS; i++) {
        if (m->cell[i] == h && keep-- <= 0) { m->cell[i] = left; }
        occupied = occupied || m->cell[i] < HANDLES;
    }
    for (int i = 0; i < CELLS && !occupied; i++) { m->cell[i] = VACANT; }
}
static bool model_alloc(Model *m, int h, int64_t n) {
    if (n > model_vacant(m)) { return false; }
    model_append(m, h, (int)n);
    m->live[h] = true;
    return true;
}
static bool model_resize(Model *m, int h, int64_t n) {
    int old = model_length(m, h);
    if (n <= old) {
        if (n < old) { model_shrink(m, h, (int)n); }
        return true;
    }
    bool last = model_last(m, h);
    int64_t needed = last ? n - old : n;
    if (needed > model_vacant(m)) { return false; }
    for (int i = 0; i < CELLS && !last; i++) {
        if (m->cell[i] == h) { m->cell[i] = HOLE; }
    }
    model_append(m, h, (int)needed);
    return true;
}

static int encode(const Model *m) {
    int code = 0;
    for (int i = 0; i < CELLS; i++) { code = code * KINDS + m->cell[i]; }
    for (int h = 0; h < HANDLES; h++) { code = code * 2 + m->live[h]; }
    return code;
}
static Model decode(int code) {
    Model m;
    for (int h = HANDLES - 1; h >= 0; h--) { m.live[h] = code % 2 != 0; code /= 2; }
    for (int i = CELLS - 1; i >= 0; i--) { m.cell[i] = code % KINDS; code /= KINDS; }
    return m;
}

static uint8_t content(int h, int offset) { return (uint8_t)(0x11 * (h + 1) + offset); }

/* 模型の状態を実装の表現へ写す。持ち主のないバイトは0以外にして、ゼロ初期化の漏れを見えるようにする。 */
static void build(const Model *m, BlockValue *blocks) {
    Control *state = regions[SMALL];
    memset(blocks, 0, HANDLES * sizeof *blocks);
    memset(state->BASE, 0xee, CELLS);
    state->TOP = (uint64_t)(CELLS - model_vacant(m));
    state->POSITIVE = 0;
    state->LIVE = 0;
    state->ACTIVE = true;
    for (int h = 0; h < HANDLES; h++) {
        if (!m->live[h]) { continue; }
        int n = model_length(m, h), first = n > 0 ? model_first(m, h) : 0;
        state->LIVE++;
        state->POSITIVE += n > 0;
        blocks[h].DATA = n > 0 ? state->BASE + first : &EMPTY;
        blocks[h].LEN = n;
        blocks[h].OWNER = state;
        blocks[h].START = (uint64_t)first;
        for (int i = 0; i < n; i++) { state->BASE[first + i] = content(h, i); }
    }
}

/* `changed` の先頭 `kept` バイトとほかのブロックは元の内容、`changed` の残りは0でなければならない。 */
static void compare(const Model *m, const BlockValue *blocks, int changed, int kept) {
    const Control *state = regions[SMALL];
    uint64_t positive = 0;
    uintmax_t live = 0;
    for (int h = 0; h < HANDLES; h++) {
        if (!m->live[h]) { continue; }
        const BlockValue *b = &blocks[h];
        int n = model_length(m, h);
        live++;
        CHECK(b->LEN == n && b->OWNER == state);
        if (n == 0) {
            CHECK(b->DATA == &EMPTY && b->START == 0);
            continue;
        }
        positive++;
        CHECK(b->START == (uint64_t)model_first(m, h) && b->DATA == state->BASE + b->START);
        for (int i = 0; i < n; i++) {
            CHECK(m->cell[b->START + (uint64_t)i] == h);
            CHECK(b->DATA[i] == (h == changed && i >= kept ? 0 : content(h, i)));
        }
    }
    CHECK(state->TOP == (uint64_t)(CELLS - model_vacant(m)));
    CHECK(state->POSITIVE == positive && state->LIVE == live && state->ACTIVE);
    CHECK(positive <= state->TOP && state->TOP <= CELLS && state->CAPACITY == CELLS);
    CHECK(positive > 0 || state->TOP == 0);
}

static int queue[MODELS];
static bool seen[MODELS];
static int queued;

static void visit(const Model *m) {
    int code = encode(m);
    if (!seen[code]) {
        seen[code] = true;
        queue[queued++] = code;
    }
}

/* 到達できる状態のそれぞれから全操作を1回ずつ行う。操作後の状態も模型から一意に決まるので、
   長さに上限のない操作列をすべて調べたことになる。 */
static void every_reachable_state(void) {
    FixedValue a;
    BlockValue blocks[HANDLES];
    const int64_t lengths[] = { 0, 1, 2, 3, 4, 5, 6, 7, INT64_MAX };
    long succeeded = 0, failed = 0;
    CHECK(start(SMALL, &a) == SUCCEEDED);
    Model initial;
    for (int i = 0; i < CELLS; i++) { initial.cell[i] = VACANT; }
    for (int h = 0; h < HANDLES; h++) { initial.live[h] = false; }
    visit(&initial);
    for (int next = 0; next < queued; next++) {
        const Model from = decode(queue[next]);
        for (int h = 0; h < HANDLES; h++) {
            int old = model_length(&from, h);
            for (size_t i = 0; i < sizeof lengths / sizeof *lengths; i++) {
                int64_t n = lengths[i];
                Model to = from;
                bool fits = from.live[h] ? model_resize(&to, h, n) : model_alloc(&to, h, n);
                build(&from, blocks);
                Outcome outcome = checked(from.live[h] ? do_resize : do_alloc, &a, &blocks[h], n);
                CHECK(outcome == (fits ? SUCCEEDED : FAILED));
                compare(&to, blocks, fits ? h : HANDLES, old);
                if (fits) { succeeded++; } else { failed++; }
                visit(&to);
            }
            if (from.live[h]) {
                Model to = from;
                model_shrink(&to, h, 0);
                to.live[h] = false;
                build(&from, blocks);
                CHECK(checked(do_free, &a, &blocks[h], 0) == SUCCEEDED);
                compare(&to, blocks, HANDLES, 0);
                visit(&to);
            }
        }
        build(&from, blocks);
        bool idle = !from.live[0] && !from.live[1] && !from.live[2];
        CHECK(stop(&a) == (idle ? SUCCEEDED : TRAPPED));
        CHECK(regions[SMALL]->ACTIVE == !idle);
    }
    CHECK(queued > 1000 && failed > 0);
    printf("states %d, succeeded %ld, failed %ld\n", queued, succeeded, failed);
    build(&initial, blocks);
    CHECK(stop(&a) == SUCCEEDED);
}

int main(void) {
    const uint64_t capacities[] = { 16, 100, CELLS, CELLS };
    CHECK(REGIONS == OTHER + 1);
    for (int i = 0; i < REGIONS; i++) {
        CHECK(regions[i]->CAPACITY == capacities[i] && !regions[i]->ACTIVE);
    }
    for (int repeated = 0; repeated < 2; repeated++) {
        sequential_allocation();
        holes();
        middle_growth();
        shrinking_when_full();
        zeroing();
        live_limit();
        misuse();
    }
    FixedValue other;
    CHECK(start(OTHER, &other) == SUCCEEDED);
    BlockValue neighbor = take(&other, CELLS, 0x77);
    every_reachable_state();
    CHECK(holds(&neighbor, 0, CELLS, 0x77));
    CHECK(release(&other, &neighbor) == SUCCEEDED);
    CHECK(stop(&other) == SUCCEEDED);
    /* 同じ公開関数を C から続けて呼ぶ。 */
    for (int i = 0; i < 3; i++) { cycles(16); cycles(17); }
    for (int i = 0; i < REGIONS; i++) { CHECK(!regions[i]->ACTIVE); }
    return 0;
}
