#include <math.h>
#include <stdio.h>

static void observe(double value) {
    if (isnan(value)) {
        fputs(" nan", stdout);
    } else if (isinf(value)) {
        fputs(signbit(value) ? " -inf" : " +inf", stdout);
    } else if (value == 0.0) {
        fputs(signbit(value) ? " -0" : " +0", stdout);
    } else {
        printf(" %.9g", value);
    }
}

#define OBSERVE_WIDTH(type) do {                                            \
    const type nan_value = (type)NAN;                                       \
    const type infinity = (type)INFINITY;                                   \
    fputs(#type " min:", stdout);                                           \
    observe(min_##type(7.0, 2.0));                                          \
    observe(min_##type(nan_value, 7.0));                                    \
    observe(min_##type(7.0, nan_value));                                    \
    observe(min_##type(infinity, -infinity));                               \
    observe(min_##type(-0.0, +0.0));                                        \
    observe(min_##type(+0.0, -0.0));                                        \
    fputs(" max:", stdout);                                                 \
    observe(max_##type(2.0, 7.0));                                          \
    observe(max_##type(nan_value, 7.0));                                    \
    observe(max_##type(7.0, nan_value));                                    \
    observe(max_##type(-infinity, infinity));                               \
    observe(max_##type(-0.0, +0.0));                                        \
    observe(max_##type(+0.0, -0.0));                                        \
    fputs(" clamp:", stdout);                                               \
    observe(clamp_##type(1.0, 2.0, 7.0));                                   \
    observe(clamp_##type(4.0, 2.0, 7.0));                                   \
    observe(clamp_##type(9.0, 2.0, 7.0));                                   \
    observe(clamp_##type(nan_value, 2.0, 7.0));                             \
    observe(clamp_##type(nan_value, 7.0, 2.0));                             \
    observe(clamp_##type(infinity, 2.0, 7.0));                              \
    observe(clamp_##type(-infinity, 2.0, 7.0));                             \
    observe(clamp_##type(-0.0, +0.0, 7.0));                                 \
    observe(clamp_##type(+0.0, -0.0, 7.0));                                 \
    observe(clamp_##type(9.0, nan_value, 7.0));                             \
    observe(clamp_##type(1.0, 2.0, nan_value));                             \
} while (0)

int main(void) {
    OBSERVE_WIDTH(f32);
    fputs(" | ", stdout);
    OBSERVE_WIDTH(f64);
    return 42;
}
