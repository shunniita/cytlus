#include <stdint.h>

int32_t api(int32_t x);

int32_t dispatch(int32_t (*cb)(int32_t)) { return api(4) + cb(5); }
