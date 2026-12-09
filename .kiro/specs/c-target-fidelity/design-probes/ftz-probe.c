#include <xmmintrin.h>

static void enable_ftz_and_daz(void) __attribute__((constructor));

static void enable_ftz_and_daz(void) {
    _mm_setcsr(_mm_getcsr() | 0x8040u);
}
