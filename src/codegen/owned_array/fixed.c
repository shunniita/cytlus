/* 要素数4の固定領域2つを、同梱の関数だけで操作する。 */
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
