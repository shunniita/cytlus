#include <stdint.h>

static int32_t trace;

int32_t mutable_slice_event(int32_t digit, int32_t value) {
    trace = trace * 10 + digit;
    return value;
}

int32_t mutable_slice_trace(void) {
    return trace;
}
