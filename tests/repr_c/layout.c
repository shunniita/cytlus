/* Includes the generated C unmodified; the runner supplies its directory with -I. */
#include "layout_generated.c"

#include <stddef.h>

/* Mirrors use different tags so they are distinct types from the generated ones.
   Keep each mirror on one line: run_matrix.ps1 -NegativeControl swaps fields by text. */
struct M_PadU8U64 { uint8_t a; uint64_t b; };
struct M_PadBoolI32 { bool f; int32_t v; };
struct M_AllInts { int8_t a; uint8_t b; int16_t c; uint16_t d; int32_t e; uint32_t f; int64_t g; uint64_t h; bool flag; };
struct M_Small { uint8_t a; uint16_t b; uint8_t c; };
struct M_Eight { uint32_t a; uint8_t b; uint16_t c; };
struct M_Twelve { uint32_t a; uint32_t b; uint8_t c; };
struct M_Sixteen { uint8_t a; uint64_t b; };
struct M_Large { uint8_t a; uint64_t b; uint8_t c; uint64_t d; };
struct M_Inner { uint8_t a; int32_t b; };
struct M_Outer { bool f; struct M_Inner inner; int64_t tail; };
struct M_Deep { uint8_t a; struct M_Outer outer; uint16_t z; };

/* Exit code is derived from the line so each check is distinguishable with ISO C only; stderr names the failing check. */
#define CHECK(cond) \
    do { if (!(cond)) { fprintf(stderr, "layout mismatch: %s\n", #cond); return __LINE__ % 250 + 1; } } while (0)
#define SAME_SIZE(T) CHECK(sizeof(T) == sizeof(struct M_##T))
#define SAME_OFF(T, f) CHECK(offsetof(T, f) == offsetof(struct M_##T, f))

int main(void) {
    SAME_SIZE(PadU8U64);
    SAME_OFF(PadU8U64, a); SAME_OFF(PadU8U64, b);
    SAME_SIZE(PadBoolI32);
    SAME_OFF(PadBoolI32, f); SAME_OFF(PadBoolI32, v);
    SAME_SIZE(AllInts);
    SAME_OFF(AllInts, a); SAME_OFF(AllInts, b); SAME_OFF(AllInts, c); SAME_OFF(AllInts, d);
    SAME_OFF(AllInts, e); SAME_OFF(AllInts, f); SAME_OFF(AllInts, g); SAME_OFF(AllInts, h);
    SAME_OFF(AllInts, flag);
    SAME_SIZE(Small);
    SAME_OFF(Small, a); SAME_OFF(Small, b); SAME_OFF(Small, c);
    SAME_SIZE(Eight);
    SAME_OFF(Eight, a); SAME_OFF(Eight, b); SAME_OFF(Eight, c);
    SAME_SIZE(Twelve);
    SAME_OFF(Twelve, a); SAME_OFF(Twelve, b); SAME_OFF(Twelve, c);
    SAME_SIZE(Sixteen);
    SAME_OFF(Sixteen, a); SAME_OFF(Sixteen, b);
    SAME_SIZE(Large);
    SAME_OFF(Large, a); SAME_OFF(Large, b); SAME_OFF(Large, c); SAME_OFF(Large, d);
    SAME_SIZE(Inner);
    SAME_OFF(Inner, a); SAME_OFF(Inner, b);
    SAME_SIZE(Outer);
    SAME_OFF(Outer, f); SAME_OFF(Outer, inner); SAME_OFF(Outer, tail);
    SAME_SIZE(Deep);
    SAME_OFF(Deep, a); SAME_OFF(Deep, outer); SAME_OFF(Deep, z);
    /* Nested field offsets, reached through the outer struct. */
    CHECK(offsetof(Outer, inner) + offsetof(Inner, b) ==
          offsetof(struct M_Outer, inner) + offsetof(struct M_Inner, b));
    CHECK(offsetof(Deep, outer) + offsetof(Outer, inner) ==
          offsetof(struct M_Deep, outer) + offsetof(struct M_Outer, inner));
    return 0;
}
