/* 生成した関数からの確保と解放だけを記録し、指定した回を失敗させる。 */
static int attempts, successes, releases, failing_attempt;
static size_t last_size;
static void *last_data, *last_released;
static void *recorded_malloc(size_t size) {
    last_size = size;
    /* 大きな要求は、大きさだけを記録して失敗させる。 */
    last_data = ++attempts == failing_attempt || size > 4096 ? NULL : malloc(size);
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
