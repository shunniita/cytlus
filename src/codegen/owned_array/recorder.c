/* 生成した関数からの確保と解放だけを記録し、指定した回を失敗させる。 */
static int attempts, successes, releases, failing_attempt, failing_count = 1;
static size_t largest_size = 4096;
static size_t last_size;
static void *last_data, *last_released;
static void *recorded_malloc(size_t size) {
    last_size = size;
    attempts++;
    int failing = attempts >= failing_attempt && attempts < failing_attempt + failing_count;
    /* 大きな要求は、大きさだけを記録して失敗させる。 */
    last_data = failing || size > largest_size ? NULL : malloc(size);
    /* 値を入れていない要素を読んだり移したりすれば、この印で分かる。 */
    if (last_data != NULL) { memset(last_data, 0xA5, size); }
    successes += last_data != NULL;
    return last_data;
}
static void recorded_free(void *data) {
    releases++;
    last_released = data;
    free(data);
}
#define malloc recorded_malloc
#define free recorded_free
