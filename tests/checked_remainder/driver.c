#include <stdbool.h>

#define tu_run rem_run
#define TU_NAME "rem_run"
#define TU_CASE_COUNT 17
#include "../tagged_unions/driver.c"

int32_t rem_boundary_cases(int32_t code);
bool rem_i8_matches(int8_t a, int8_t b, int8_t want, bool fits);
bool rem_u8_matches(uint8_t a, uint8_t b, uint8_t want, bool fits);

/* A 32-bit remainder avoids the signed C overflow case for 8-bit inputs. */
static int32_t exhaust_rem_i8(void) {
    for (int32_t a = INT8_MIN; a <= INT8_MAX; ++a) {
        for (int32_t b = INT8_MIN; b <= INT8_MAX; ++b) {
            int32_t result = b == 0 ? 0 : a % b;
            bool fits = b != 0 && !(a == INT8_MIN && b == -1);
            if (!rem_i8_matches((int8_t)a, (int8_t)b, fits ? (int8_t)result : 0, fits)) {
                return -1 - (a - INT8_MIN) * 256 - (b - INT8_MIN);
            }
        }
    }
    return 1;
}

static int32_t exhaust_rem_u8(void) {
    for (int32_t a = 0; a <= UINT8_MAX; ++a) {
        for (int32_t b = 0; b <= UINT8_MAX; ++b) {
            int32_t result = b == 0 ? 0 : a % b;
            bool fits = b != 0;
            if (!rem_u8_matches((uint8_t)a, (uint8_t)b, fits ? (uint8_t)result : 0, fits)) {
                return -1 - a * 256 - b;
            }
        }
    }
    return 1;
}

int32_t rem_run(int32_t code) {
    if (code == 13) { return exhaust_rem_i8(); }
    if (code == 14) { return exhaust_rem_u8(); }
    return rem_boundary_cases(code);
}
