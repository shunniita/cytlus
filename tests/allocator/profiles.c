static const uint8_t *lent;
static int64_t lent_length;
static uint8_t lent_bytes[8];

void note(int64_t v) { printf("%lld ", (long long)v); }

void dump(const uint8_t *bytes, int64_t n) {
    printf("[");
    for (int64_t i = 0; i < n; i++) { printf("%d,", bytes[i]); }
    printf("] ");
}

void lend(const uint8_t *bytes, int64_t n) {
    CHECK(n > 0 && n <= 8);
    lent = bytes;
    lent_length = n;
    memcpy(lent_bytes, bytes, (size_t)n);
}

void check(const uint8_t *bytes, int64_t n) {
    bool same = bytes == lent && n == lent_length && memcmp(bytes, lent_bytes, (size_t)n) == 0;
    printf(same ? "same " : "moved ");
}

void trapped(void) { CHECK(!"trap"); }
void cytlus_trap_handler(void) { trapped(); }

int main(void) {
    int code = (int)profile_run();
    printf("end %d\n", code);
    CHECK(mallocs == 0 && reallocs == 0 && frees == 0);
    return 0;
}
