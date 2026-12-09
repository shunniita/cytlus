#include "layout_generated.c"

#include <stddef.h>
#include <stdio.h>

/* Give the vendor's definitions distinct tags and typedefs in this translation unit. */
#define Point M_Point
#define Segment M_Segment
#include <vendor.h>
#undef Segment
#undef Point

#define CHECK(cond) \
    do { if (!(cond)) { fprintf(stderr, "layout mismatch: %s\n", #cond); return __LINE__ % 250 + 1; } } while (0)
#define SAME_SIZE(T) CHECK(sizeof(T) == sizeof(struct M_##T))
#define SAME_OFF(T, f) CHECK(offsetof(T, f) == offsetof(struct M_##T, f))

int main(void) {
    SAME_SIZE(Point);
    SAME_OFF(Point, x);
    SAME_OFF(Point, ready);
    SAME_OFF(Point, y);
    SAME_SIZE(Segment);
    SAME_OFF(Segment, kind);
    SAME_OFF(Segment, start);
    SAME_OFF(Segment, end);
    SAME_OFF(Segment, tail);
    return 0;
}
