#include <stdbool.h>

#define tu_run div_run
#define TU_NAME "div_run"
#define TU_CASE_COUNT 17
#include "../tagged_unions/driver.c"

int32_t div_boundary_cases(int32_t code);
bool div_i8_matches(int8_t a, int8_t b, int8_t want, bool fits);
bool div_u8_matches(uint8_t a, uint8_t b, uint8_t want, bool fits);

/* A 32-bit quotient can represent INT8_MIN / -1 before the result is narrowed. */
static int32_t exhaust_div_i8(void) {
    for (int32_t a = INT8_MIN; a <= INT8_MAX; ++a) {
        for (int32_t b = INT8_MIN; b <= INT8_MAX; ++b) {
            int32_t result = b == 0 ? 0 : a / b;
            bool fits = b != 0 && INT8_MIN <= result && result <= INT8_MAX;
            if (!div_i8_matches((int8_t)a, (int8_t)b, fits ? (int8_t)result : 0, fits)) {
                return -1 - (a - INT8_MIN) * 256 - (b - INT8_MIN);
            }
        }
    }
    return 1;
}

static int32_t exhaust_div_u8(void) {
    for (int32_t a = 0; a <= UINT8_MAX; ++a) {
        for (int32_t b = 0; b <= UINT8_MAX; ++b) {
            int32_t result = b == 0 ? 0 : a / b;
            bool fits = b != 0;
            if (!div_u8_matches((uint8_t)a, (uint8_t)b, fits ? (uint8_t)result : 0, fits)) {
                return -1 - a * 256 - b;
            }
        }
    }
    return 1;
}

int32_t div_run(int32_t code) {
    if (code == 13) { return exhaust_div_i8(); }
    if (code == 14) { return exhaust_div_u8(); }
    return div_boundary_cases(code);
}
