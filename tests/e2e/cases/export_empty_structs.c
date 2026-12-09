#include <stdint.h>

static int32_t trace;

int32_t c_empty_step(int32_t value) {
    trace = trace * 10 + value;
    return value;
}

int32_t empty_struct_roundtrip(void);

int main(void) {
    if (empty_struct_roundtrip() != 5) { return 1; }
    if (trace != 1234567) { return 2; }
    return 0;
}
