void note(int64_t v) { (void)v; }

#ifdef REAL
void trapped(void) { exit(99); }
void cytlus_trap_handler(void) { trapped(); }
void watch(const uint8_t *x, int64_t nx, const uint8_t *y, int64_t ny) { (void)x; (void)nx; (void)y; (void)ny; }
int32_t guard(int (*attempt)(int, void *), void *env) { return attempt(0, env); }

/* 停止しなければ0で終わり、呼び出し側が失敗にする。 */
int main(void) {
    const char *op = getenv("STOP_OP");
    CHECK(op != NULL);
    stop_case(0, 1, 1, 4, atoi(op));
    return 0;
}
#else
#define STATES (HEAP ? 2 : 3)

static cytlus_alloc_control *const controls[] = {
    &cytlus_alloc_state_0, &cytlus_alloc_state_1,
#if !HEAP
    &cytlus_alloc_state_2,
#endif
};

static struct {
    cytlus_alloc_control controls[STATES];
    uint8_t bytes[STATES][16];
    const uint8_t *data[2];
    uint8_t copy[2][8];
    size_t length[2];
    int mallocs, reallocs, frees;
} before;
static jmp_buf *escape;
static int armed, traps;

void watch(const uint8_t *x, int64_t nx, const uint8_t *y, int64_t ny) {
    memset(&before, 0, sizeof before);
    for (int i = 0; i < STATES; i++) {
        memcpy(&before.controls[i], controls[i], sizeof before.controls[i]);
        memcpy(before.bytes[i], controls[i]->cytlus_alloc_base, 16);
    }
    before.data[0] = x;
    before.data[1] = y;
    before.length[0] = (size_t)nx;
    before.length[1] = (size_t)ny;
    for (int i = 0; i < 2; i++) { memcpy(before.copy[i], before.data[i], before.length[i]); }
    before.mallocs = mallocs;
    before.reallocs = reallocs;
    before.frees = frees;
    armed = 1;
}

void trapped(void) {
    CHECK(armed);
    armed = 0;
    for (int i = 0; i < STATES; i++) {
        CHECK(memcmp(&before.controls[i], controls[i], sizeof before.controls[i]) == 0);
        CHECK(memcmp(before.bytes[i], controls[i]->cytlus_alloc_base, 16) == 0);
    }
    CHECK(before.mallocs == mallocs && before.reallocs == reallocs && before.frees == frees);
    for (int i = 0; i < 2; i++) { CHECK(memcmp(before.copy[i], before.data[i], before.length[i]) == 0); }
    traps++;
    longjmp(*escape, 1);
}

void cytlus_trap_handler(void) { trapped(); }

/* 停止をここで受け、ブロックを持つ Cytlus の関数へ戻って続きを確かめる。 */
int32_t guard(int (*attempt)(int, void *), void *env) {
    jmp_buf here;
    jmp_buf *outer = escape;
    if (setjmp(here) == 0) {
        escape = &here;
        attempt(0, env);
        escape = outer;
        return 0;
    }
    escape = outer;
    return 1;
}

int main(void) {
    /* `longjmp` をまたいで使うので静的にする。 */
    static int pair, variant, wrapped, len, op;
    static const int pairs[][2] = { { 0, 1 }, { 1, 0 }, { 0, 2 }, { 2, 0 } };
    for (pair = 0; pair < (HEAP ? 4 : 2); pair++) {
        for (variant = 0; variant < 20; variant++) {
            wrapped = variant / 10;
            len = variant / 5 % 2 * 4;
            op = variant % 5;
            jmp_buf here;
            /* `free` の停止はブロックを捨てて戻るので、次の組の前に領域を未使用に戻す。 */
            for (int i = 0; i < STATES; i++) { controls[i]->cytlus_alloc_active = false; }
            traps = 0;
            if (setjmp(here) == 0) {
                escape = &here;
                int code = stop_case(pairs[pair][0], pairs[pair][1], wrapped, len, op);
                if (op == 4 || code != 0 || traps != 1) {
                    fprintf(stderr, "pair %d variant %d: code %d traps %d\n", pair, variant, code, traps);
                    return 1;
                }
            } else {
                CHECK(op == 4 && traps == 1);
            }
        }
    }
    return 0;
}
#endif
