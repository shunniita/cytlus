#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>
#include <stdio.h>
static void trap(void) { exit(77); }
#define ALLOC_LIMIT ((uint64_t)SIZE_MAX < (uint64_t)INT64_MAX ? (uint64_t)SIZE_MAX : (uint64_t)INT64_MAX)
typedef struct { int32_t k; double v; } Row;
typedef unsigned char Unit;
typedef struct { int32_t items[3]; } Arr3;
#define E int32_t
#define P I_
#define HEAP 1
#define FIXED 1
#include "array_runtime.h"
#undef E
#undef P
#undef HEAP
#undef FIXED
#define E Row
#define P R_
#define HEAP 0
#define FIXED 1
#include "array_runtime.h"
#undef E
#undef P
#undef HEAP
#undef FIXED
#define E Unit
#define P U_
#define HEAP 1
#define FIXED 0
#include "array_runtime.h"
#undef E
#undef P
#undef HEAP
#undef FIXED
#define E Arr3
#define P A_
#define HEAP 1
#define FIXED 1
#include "array_runtime.h"
static int32_t is[4]; static I_control ic = { .data = is, .capacity = 4 };
static Row rs[2]; static R_control rc = { .data = rs, .capacity = 2 };
static Arr3 as[2]; static A_control ac = { .data = as, .capacity = 2 };
static int run_i(I_Source a) {
    I_Array x, y;
    if (!I_create(&a, 0, &x) || x.data == 0) return 1;
    for (int64_t n = 0; n < 4; n++) { I_check(&a, &x, 1); if (x.len == x.capacity && !I_resize(&x, x.len + 1)) return 2; I_append(&x, (int32_t)n); }
    if (I_resize(&x, INT64_MAX) || x.len != 4 || x.data[3] != 3) return 3;
    if (a.control) { if (I_create(&a, 0, &y)) return 4; } else { if (!I_create(&a, 0, &y)) return 5; I_free(&a, y); }
    I_truncate(&x, 0); I_free(&a, x);
    if (!I_create(&a, 4, &x)) return 6;
    I_free(&a, x); I_finish(a); return 0;
}
int main(int argc, char **argv) {
    (void)argv;
    int r = run_i(I_fixed(&ic)); if (r) return r;
    r = run_i(I_heap()); if (r) return 10 + r;
    r = run_i(I_fixed(&ic)); if (r) return 20 + r;
    R_Source s = R_fixed(&rc); R_Array q;
    if (!R_create(&s, 2, &q)) return 31;
    R_append(&q, (Row){ 1, 2.0 }); R_check(&s, &q, 0); if (R_resize(&q, 3)) return 32;
    if (argc == 2) { R_finish(s); }
    R_truncate(&q, 0); R_free(&s, q); R_finish(s);
    U_Source u = U_heap(); U_Array v; if (!U_create(&u, 1, &v)) return 41;
    U_append(&v, 0); U_check(&u, &v, 0); if (!U_resize(&v, 2)) return 42; U_truncate(&v, 1); U_free(&u, v); U_finish(u);
    A_Source h = A_heap(), f = A_fixed(&ac); A_Array w; if (!A_create(&h, 1, &w)) return 51;
    A_append(&w, (Arr3){ { 1, 2, 3 } }); if (!A_resize(&w, 2) || w.data[0].items[2] != 3) return 52;
    A_truncate(&w, 0); A_check(argc == 3 ? &f : &h, &w, 0); A_free(&h, w); A_finish(h); A_finish(f);
    return 0;
}
