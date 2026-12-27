#include <stddef.h>
#include <stdint.h>
/* 確保の成否と回数を観測する。fail_mask の下位から n ビット目が立つと、n 回目の確保を失敗させる。 */
extern int64_t test_allocations, test_releases, test_attempts;
extern uint64_t test_fail_mask;
void *test_malloc(size_t size);
void test_free(void *pointer);
#if CYTLUS_TEST_HOSTED
#include <stdlib.h>
#define malloc(size) test_malloc(size)
#define free(pointer) test_free(pointer)
#endif
