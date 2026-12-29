/* E: 要素のC型、P: 名前の接頭辞、HEAP/FIXED: その要素型で到達した確保元 */
#define CAT_(a, b) a##b
#define CAT(a, b) CAT_(a, b)
#define N(x) CAT(P, x)
typedef struct N(control) N(control);
typedef struct { N(control) *control; } N(Source);
typedef struct { E *data; int64_t len; int64_t capacity; N(control) *control; } N(Array);
struct N(control) { E *data; int64_t capacity; bool active; bool live; };
#if HEAP
static E N(empty);
#endif
#if FIXED
static N(Source) N(fixed)(N(control) *control) {
    if (control->active) { trap(); }
    control->active = true;
    return (N(Source)){ .control = control };
}
#endif
#if HEAP
static N(Source) N(heap)(void) { return (N(Source)){ .control = 0 }; }
#endif
static void N(finish)(N(Source) a) {
#if HEAP && FIXED
    if (a.control == 0) { return; }
#endif
#if FIXED
    if (a.control->live) { trap(); }
    a.control->active = false;
#else
    (void)a;
#endif
}
static bool N(create)(N(Source) *a, int64_t capacity, N(Array) *out) {
    if (capacity < 0) { trap(); }
#if HEAP
#if FIXED
    if (a->control == 0)
#endif
    {
        E *data = &N(empty);
        if (capacity != 0) {
            if ((uint64_t)capacity > ALLOC_LIMIT / sizeof(E)) { return false; }
            data = malloc((size_t)capacity * sizeof(E));
            if (data == 0) { return false; }
        }
        *out = (N(Array)){ .data = data, .len = 0, .capacity = capacity, .control = a->control };
        return true;
    }
#endif
#if FIXED
    if (a->control->live || capacity > a->control->capacity) { return false; }
    a->control->live = true;
    *out = (N(Array)){ .data = a->control->data, .len = 0, .capacity = capacity, .control = a->control };
    return true;
#endif
}
static void N(check)(const N(Source) *a, const N(Array) *xs, int64_t extra) {
    if (xs->control != a->control || extra < 0) { trap(); }
}
static bool N(resize)(N(Array) *xs, int64_t capacity) {
#if HEAP
#if FIXED
    if (xs->control == 0)
#endif
    {
        if ((uint64_t)capacity > ALLOC_LIMIT / sizeof(E)) { return false; }
        E *data = malloc((size_t)capacity * sizeof(E));
        if (data == 0) { return false; }
        for (int64_t i = 0; i < xs->len; i++) { data[i] = xs->data[i]; }
        if (xs->capacity != 0) { free(xs->data); }
        xs->data = data;
        xs->capacity = capacity;
        return true;
    }
#endif
#if FIXED
    if (capacity > xs->control->capacity) { return false; }
    xs->capacity = capacity;
    return true;
#endif
}
static void N(append)(N(Array) *xs, E value) { xs->data[xs->len] = value; xs->len += 1; }
static void N(truncate)(N(Array) *xs, int64_t len) { xs->len = len; }
static void N(free)(N(Source) *a, N(Array) xs) {
    if (xs.control != a->control) { trap(); }
#if HEAP
#if FIXED
    if (xs.control == 0)
#endif
    { if (xs.capacity != 0) { free(xs.data); } }
#endif
#if HEAP && FIXED
    else
#endif
#if FIXED
    { xs.control->live = false; }
#endif
}
