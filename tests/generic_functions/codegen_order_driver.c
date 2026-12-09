#include <stdint.h>

int32_t run_generic(void);

static int32_t next = 1;
static int mismatch;

int32_t mark(int32_t value) {
    if (value != next) {
        mismatch = 1;
    }
    ++next;
    return value;
}

int main(void) {
    int32_t result = run_generic();
    return mismatch || next != 8 || result != 4;
}
