static char record[64];

/* `abort` で失われないように、停止の調査では1件ごとに書き出す。 */
void note(int64_t v) {
    if (getenv("STOP_CASE") != NULL) {
        printf("%lld ", (long long)v);
        fflush(stdout);
    } else {
        size_t used = strlen(record);
        snprintf(record + used, sizeof record - used, "%lld ", (long long)v);
    }
}

void call_back(int32_t depth) { reenter(depth); }

void cytlus_trap_handler(void) {
    printf("trap ");
    fflush(stdout);
    if (getenv("RETURNS") == NULL) { exit(99); }
}

#define EXPECT(call, order) \
    do { \
        record[0] = 0; \
        call; \
        if (strcmp(record, order) != 0) { \
            fprintf(stderr, "line %d: [%s], expected [%s]\n", __LINE__, record, order); \
            return 1; \
        } \
    } while (0)

int main(void) {
    const char *stop = getenv("STOP_CASE");
    if (stop != NULL) {
        stop_case(atoi(stop));
        return 0;
    }
    /* 同じ公開関数を続けて呼び、毎回全容量が取れることを確かめる。 */
    for (int round = 0; round < 3; round++) {
        /* 後から登録した解放が先で、使用終了が最後。 */
        EXPECT(CHECK(scoped(4, 5, 7) == 0), "16 1 105 107 -3 ");
        EXPECT(CHECK(scoped(17, 5, 7) == 1), "16 -3 ");
        EXPECT(CHECK(scoped(4, 17, 7) == 1), "16 104 -3 ");
        EXPECT(CHECK(scoped(4, 5, 17) == 1), "16 105 104 -3 ");
        /* 成功では呼び出し元の解放だけ、失敗では `errdefer` の解放だけが動く。 */
        EXPECT(CHECK(transfer(2) == 0), "16 102 3 103 -3 ");
        EXPECT(CHECK(transfer(17) == 1), "16 103 -3 ");
        EXPECT(separate(), "16 16 ");
    }
    return 0;
}
