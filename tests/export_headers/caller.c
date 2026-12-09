#include "cytlus_exports.h"
#include "cytlus_exports.h"
#include <stdio.h>
#include <stdlib.h>

static int recorded;

void eh_record(int32_t value) { recorded = value; }
void cytlus_trap_handler(void) { abort(); }

#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "ABI check failed at line %d\n", __LINE__); return 1; \
} } while (0)

#define CHECK_PAIR(type, function, first, second) do { \
    type (*const call)(type, type) = function; \
    const type a = (type)(first); const type b = (type)(second); \
    CHECK(call(a, b) == a); CHECK(call(b, a) == b); \
} while (0)

int main(void) {
    CHECK_PAIR(int8_t, eh_i8, -103, 71);
    CHECK_PAIR(int16_t, eh_i16, -27001, 19003);
    CHECK_PAIR(int32_t, eh_i32, -1900000001, 1300000007);
    CHECK_PAIR(int64_t, eh_i64, -INT64_C(5000000003), INT64_C(7000000009));
    CHECK_PAIR(uint8_t, eh_u8, 239, 17);
    CHECK_PAIR(uint16_t, eh_u16, 60001, 271);
    CHECK_PAIR(uint32_t, eh_u32, UINT32_C(4000000001), 691);
    CHECK_PAIR(uint64_t, eh_u64, UINT64_C(15000000000000000001), UINT64_C(5000000007));
    CHECK_PAIR(char, eh_char, 97, 33);
    CHECK_PAIR(signed char, eh_schar, -101, 73);
    CHECK_PAIR(unsigned char, eh_uchar, 241, 19);
    CHECK_PAIR(short, eh_short, -27003, 19009);
    CHECK_PAIR(unsigned short, eh_ushort, 60007, 277);
    CHECK_PAIR(int, eh_int, -1900000009, 1300000021);
    CHECK_PAIR(unsigned int, eh_uint, 4000000007U, 701U);
    CHECK_PAIR(long, eh_long, -1900000021L, 1300000033L);
    CHECK_PAIR(unsigned long, eh_ulong, 4000000009UL, 709UL);
    CHECK_PAIR(long long, eh_longlong, -5000000011LL, 7000000013LL);
    CHECK_PAIR(unsigned long long, eh_ulonglong, 15000000000000000007ULL, 5000000017ULL);
    CHECK_PAIR(size_t, eh_size, UINT64_C(5000000021), 719);
    CHECK_PAIR(bool, eh_bool, true, false);
    CHECK_PAIR(float, eh_f32, -3.25f, 7.5f);
    CHECK_PAIR(double, eh_f64, -19.125, 31.75);

    int32_t (*const zero)(void) = eh_zero;
    void (*const unit)(void) = eh_unit;
    CHECK(zero() == 42);
    unit();
    CHECK(recorded == 37);
    CHECK(eh_order(-7, 3) == -67);
    CHECK(eh_order(3, -7) == 23);
    CHECK(eh_module(-29, 13) == -42);
    CHECK(eh_module(13, -29) == 42);

    const AbiOuter input = {true, {211, -137, -2.75f}, 8.125, UINT64_C(15000000000000000011)};
    AbiOuter (*const nested)(AbiOuter, int32_t, double) = eh_nested;
    const AbiOuter output = nested(input, 19, -1.5);
    CHECK(output.active == false);
    CHECK(output.inner.tag == 211);
    CHECK(output.inner.code == -156);
    CHECK(output.inner.fraction == -2.75f);
    CHECK(output.weight == 6.625);
    CHECK(output.tail == UINT64_C(15000000000000000011));
    puts("export header ABI: PASS");
    return 0;
}
