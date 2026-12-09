#include <stdbool.h>

#define tu_run sub_run
#define TU_NAME "sub_run"
#define TU_CASE_COUNT 24
#include "../tagged_unions/driver.c"

int32_t sub_boundary_cases(int32_t code);
bool sub_i8_matches(int8_t a, int8_t b, int8_t want, bool fits);
bool sub_u8_matches(uint8_t a, uint8_t b, uint8_t want, bool fits);
bool negate_i8_matches(int8_t a, int8_t want, bool fits);

/* A widened difference covers the whole Cartesian product without narrowing its result. */
static int32_t exhaust_sub_i8(void) {
    for (int32_t a = INT8_MIN; a <= INT8_MAX; ++a) {
        for (int32_t b = INT8_MIN; b <= INT8_MAX; ++b) {
            int32_t result = a - b;
            bool fits = INT8_MIN <= result && result <= INT8_MAX;
            if (!sub_i8_matches((int8_t)a, (int8_t)b, fits ? (int8_t)result : 0, fits)) {
                return -1 - (a - INT8_MIN) * 256 - (b - INT8_MIN);
            }
        }
    }
    return 1;
}

static int32_t exhaust_sub_u8(void) {
    for (int32_t a = 0; a <= UINT8_MAX; ++a) {
        for (int32_t b = 0; b <= UINT8_MAX; ++b) {
            int32_t result = a - b;
            bool fits = result >= 0;
            if (!sub_u8_matches((uint8_t)a, (uint8_t)b, fits ? (uint8_t)result : 0, fits)) {
                return -1 - a * 256 - b;
            }
        }
    }
    return 1;
}

static int32_t exhaust_negate_i8(void) {
    for (int32_t a = INT8_MIN; a <= INT8_MAX; ++a) {
        int32_t result = -a;
        bool fits = INT8_MIN <= result && result <= INT8_MAX;
        if (!negate_i8_matches((int8_t)a, fits ? (int8_t)result : 0, fits)) {
            return -1 - (a - INT8_MIN);
        }
    }
    return 1;
}

int32_t sub_run(int32_t code) {
    if (code == 20) { return exhaust_sub_i8(); }
    if (code == 21) { return exhaust_sub_u8(); }
    if (code == 22) { return exhaust_negate_i8(); }
    return sub_boundary_cases(code);
}
