#include <stdint.h>
#include <stdbool.h>

typedef struct Ints { int8_t a; int16_t b; int32_t c; int64_t d; } Ints;
typedef struct Uints { uint8_t a; uint16_t b; uint32_t c; uint64_t d; } Uints;
typedef struct Flags { bool x; bool y; bool z; } Flags;
typedef struct PadU8U64 { uint8_t a; uint64_t b; } PadU8U64;
typedef struct PadBoolI32 { bool f; int32_t v; } PadBoolI32;
typedef struct Inner { uint8_t a; int32_t b; } Inner;
typedef struct Outer { bool f; Inner inner; int64_t tail; } Outer;
typedef struct Wide { int64_t a; int64_t b; int64_t c; } Wide;

Ints make_ints(bool max);
bool check_ints(Ints v, bool max);
Uints make_uints(bool max);
bool check_uints(Uints v, bool max);
Flags make_flags(void);
bool check_flags(Flags v);
PadU8U64 make_pad_u8_u64(void);
bool check_pad_u8_u64(PadU8U64 v);
PadBoolI32 make_pad_bool_i32(void);
bool check_pad_bool_i32(PadBoolI32 v);
Outer make_outer(void);
bool check_outer(Outer v);
Wide make_wide(void);
bool check_wide(Wide v);

int main(void) {
    /* Cytlus -> C: returned values */
    Ints imin = make_ints(false), imax = make_ints(true);
    if (imin.a != INT8_MIN || imin.b != INT16_MIN || imin.c != INT32_MIN || imin.d != INT64_MIN) return 1;
    if (imax.a != INT8_MAX || imax.b != INT16_MAX || imax.c != INT32_MAX || imax.d != INT64_MAX) return 2;
    Uints umin = make_uints(false), umax = make_uints(true);
    if (umin.a != 0 || umin.b != 0 || umin.c != 0 || umin.d != 0) return 3;
    if (umax.a != UINT8_MAX || umax.b != UINT16_MAX || umax.c != UINT32_MAX || umax.d != UINT64_MAX) return 4;
    Flags fl = make_flags();
    if (!fl.x || fl.y || !fl.z) return 5;
    PadU8U64 p1 = make_pad_u8_u64();
    if (p1.a != UINT8_MAX || p1.b != UINT64_MAX) return 6;
    PadBoolI32 p2 = make_pad_bool_i32();
    if (!p2.f || p2.v != -1234567) return 7;
    Outer o = make_outer();
    if (!o.f || o.inner.a != 200 || o.inner.b != -5 || o.tail != -9000000000LL) return 8;
    Wide w = make_wide();
    if (w.a != INT64_MIN || w.b != 1 || w.c != INT64_MAX) return 9;

    /* C -> Cytlus: parameters */
    if (!check_ints(imin, false) || !check_ints(imax, true)) return 10;
    if (check_ints(imin, true) || check_ints(imax, false)) return 11;
    if (!check_uints(umin, false) || !check_uints(umax, true)) return 12;
    if (check_uints(umin, true) || check_uints(umax, false)) return 13;
    Flags fl2 = { true, false, true };
    if (!check_flags(fl2)) return 14;
    PadU8U64 p1c = { UINT8_MAX, UINT64_MAX };
    if (!check_pad_u8_u64(p1c)) return 15;
    PadBoolI32 p2c = { true, -1234567 };
    if (!check_pad_bool_i32(p2c)) return 16;
    Outer oc = { true, { 200, -5 }, -9000000000LL };
    if (!check_outer(oc)) return 17;
    Wide wc = { INT64_MIN, 1, INT64_MAX };
    if (!check_wide(wc)) return 18;
    Wide wbad = { INT64_MIN, 2, INT64_MAX };
    if (check_wide(wbad)) return 19;
    return 0;
}
