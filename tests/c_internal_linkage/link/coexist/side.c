#include <stdint.h>
#include <stdio.h>

int32_t root_pub(int32_t x) { return x + 5000; }
int32_t local_fn(int32_t x) { return x + 6000; }
int32_t helper(int32_t x) { return x + 1000; }
int32_t cb_fn(int32_t x) { return x + 2000; }
int32_t shared(int32_t x) { return x + 3000; }
uint32_t char_from_u32(uint32_t x) { return x + 4000; }

int32_t dispatch(int32_t (*cb)(int32_t)) {
    printf("c: helper=%d cb_fn=%d shared=%d char=%u\n", (int)helper(1), (int)cb_fn(1), (int)shared(1),
        (unsigned)char_from_u32(1));
    printf("root_pub=%d local_fn=%d\n", (int)root_pub(2), (int)local_fn(2));
    fflush(stdout);
    return cb(5);
}
