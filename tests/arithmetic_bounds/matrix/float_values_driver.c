#include <float.h>
#include <inttypes.h>
#include <limits.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

static const char *class_name(int classification) {
    switch (classification) {
        case FP_INFINITE: return "inf";
        case FP_ZERO: return "zero";
        case FP_SUBNORMAL: return "subnormal";
        case FP_NORMAL: return "normal";
        default: return "unknown";
    }
}

static void observe32(const char *label, float value) {
    uint32_t bits;
    if (isnan(value)) {
        printf("%s=nan;", label);
        return;
    }
    memcpy(&bits, &value, sizeof bits);
    printf("%s=%08" PRIx32 ",%s,%d;", label, bits, class_name(fpclassify(value)), !!signbit(value));
}

static void observe64(const char *label, double value) {
    uint64_t bits;
    if (isnan(value)) {
        printf("%s=nan;", label);
        return;
    }
    memcpy(&bits, &value, sizeof bits);
    printf("%s=%016" PRIx64 ",%s,%d;", label, bits, class_name(fpclassify(value)), !!signbit(value));
}

int main(void) {
    if (CHAR_BIT != 8 || sizeof(float) != sizeof(uint32_t) || sizeof(double) != sizeof(uint64_t) ||
        FLT_RADIX != 2 || FLT_MANT_DIG != 24 || DBL_MANT_DIG != 53 ||
        FLT_MAX_EXP != 128 || DBL_MAX_EXP != 1024) {
        return 2;
    }

    observe32("f32.round", ab_add32(0x1p24f, 1.0f));
    observe32("f32.poszero", ab_div32(0.0f, 2.0f));
    observe32("f32.negzero", ab_negate32(0.0f));
    float inf32 = ab_mul32(FLT_MAX, 2.0f);
    observe32("f32.inf", inf32);
    observe32("f32.nan", ab_sub32(inf32, inf32));

    observe64("f64.round", ab_add64(0x1p53, 1.0));
    observe64("f64.poszero", ab_div64(0.0, 2.0));
    observe64("f64.negzero", ab_negate64(0.0));
    double inf64 = ab_mul64(DBL_MAX, 2.0);
    observe64("f64.inf", inf64);
    observe64("f64.nan", ab_sub64(inf64, inf64));
    return 42;
}
