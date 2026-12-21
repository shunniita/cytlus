// 6.5 accepted header: api invokes second via dispatch and returns 12.
#include "mixed.h"
int32_t dispatch(int32_t (*cb)(int32_t)) { return cb(5); }
int main(void) { return api() == 12 ? 0 : 1; }
