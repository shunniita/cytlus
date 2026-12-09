#include <stdint.h>
#include <stdbool.h>

typedef struct Ints { int8_t a; int16_t b; int32_t c; int64_t d; } Ints;
typedef struct Flags { bool x; bool y; bool z; } Flags;
typedef struct PadBoolI32 { bool f; int32_t v; } PadBoolI32;
typedef struct Inner { uint8_t a; int32_t b; } Inner;
typedef struct Outer { bool f; Inner inner; int64_t tail; } Outer;

Ints rt_ints(Ints v);
Flags rt_flags(Flags v);
PadBoolI32 rt_pad(PadBoolI32 v);
Outer rt_outer(Outer v);

/* Wraparound goes through unsigned arithmetic so INT_MAX + 1 is not signed overflow. */
Ints c_bump_ints(Ints v) {
    Ints r = { (int8_t)(uint8_t)(v.a + 1), (int16_t)(uint16_t)(v.b + 1),
               (int32_t)((uint32_t)v.c + 1u), (int64_t)((uint64_t)v.d + 1u) };
    return r;
}
Flags c_flip_flags(Flags v) { Flags r = { !v.x, !v.y, !v.z }; return r; }
PadBoolI32 c_bump_pad(PadBoolI32 v) {
    PadBoolI32 r = { !v.f, (int32_t)((uint32_t)v.v + 1u) };
    return r;
}
Outer c_bump_outer(Outer v) {
    Outer r = { !v.f, { (uint8_t)(v.inner.a + 1), (int32_t)((uint32_t)v.inner.b + 1u) },
                (int64_t)((uint64_t)v.tail + 1u) };
    return r;
}

int main(void) {
    Ints imax = { INT8_MAX, INT16_MAX, INT32_MAX, INT64_MAX };
    Ints r1 = rt_ints(imax);
    if (r1.a != INT8_MIN || r1.b != INT16_MIN || r1.c != INT32_MIN || r1.d != INT64_MIN) return 1;
    Ints imin = { INT8_MIN, INT16_MIN, INT32_MIN, INT64_MIN };
    Ints r1b = rt_ints(imin);
    if (r1b.a != INT8_MIN + 1 || r1b.b != INT16_MIN + 1 || r1b.c != INT32_MIN + 1 || r1b.d != INT64_MIN + 1) return 2;
    Flags f = { true, false, true };
    Flags r2 = rt_flags(f);
    if (r2.x || !r2.y || r2.z) return 3;
    PadBoolI32 p = { true, INT32_MAX };
    PadBoolI32 r3 = rt_pad(p);
    if (r3.f || r3.v != INT32_MIN) return 4;
    Outer o = { false, { 255, -1 }, INT64_MAX };
    Outer r4 = rt_outer(o);
    if (!r4.f || r4.inner.a != 0 || r4.inner.b != 0 || r4.tail != INT64_MIN) return 5;
    if (o.f || o.inner.a != 255 || o.inner.b != -1 || o.tail != INT64_MAX) return 6;
    return 0;
}
