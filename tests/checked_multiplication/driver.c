#include <stdbool.h>

#define tu_run mul_run
#define TU_NAME "mul_run"
#define TU_CASE_COUNT 16
#include "../tagged_unions/driver.c"

int32_t mul_boundary_cases(int32_t code);
bool mul_i8_matches(int8_t a, int8_t b, int8_t want, bool fits);
bool mul_u8_matches(uint8_t a, uint8_t b, uint8_t want, bool fits);

/* A 32-bit product can represent every product of the input widths. */
static int32_t exhaust_mul_i8(void) {
    for (int32_t a = INT8_MIN; a <= INT8_MAX; ++a) {
        for (int32_t b = INT8_MIN; b <= INT8_MAX; ++b) {
            int32_t result = a * b;
            bool fits = INT8_MIN <= result && result <= INT8_MAX;
            if (!mul_i8_matches((int8_t)a, (int8_t)b, fits ? (int8_t)result : 0, fits)) {
                return -1 - (a - INT8_MIN) * 256 - (b - INT8_MIN);
            }
        }
    }
    return 1;
}

static int32_t exhaust_mul_u8(void) {
    for (int32_t a = 0; a <= UINT8_MAX; ++a) {
        for (int32_t b = 0; b <= UINT8_MAX; ++b) {
            int32_t result = a * b;
            bool fits = result <= UINT8_MAX;
            if (!mul_u8_matches((uint8_t)a, (uint8_t)b, fits ? (uint8_t)result : 0, fits)) {
                return -1 - a * 256 - b;
            }
        }
    }
    return 1;
}

int32_t mul_run(int32_t code) {
    if (code == 13) { return exhaust_mul_i8(); }
    if (code == 14) { return exhaust_mul_u8(); }
    return mul_boundary_cases(code);
}
