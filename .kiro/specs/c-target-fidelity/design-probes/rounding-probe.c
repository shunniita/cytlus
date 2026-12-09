#include <fenv.h>
#include <float.h>
#include <limits.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef PROBE_RAW_RESULT
static float add32(float a, float b) { return a + b; }
static float sub32(float a, float b) { return a - b; }
static float mul32(float a, float b) { return a * b; }
static float div32(float a, float b) { if (b == 0.0f) abort(); return a / b; }
static double add64(double a, double b) { return a + b; }
static double sub64(double a, double b) { return a - b; }
static double mul64(double a, double b) { return a * b; }
static double div64(double a, double b) { if (b == 0.0) abort(); return a / b; }
#else
static float add32(float a, float b) { volatile float r = a + b; return r; }
static float sub32(float a, float b) { volatile float r = a - b; return r; }
static float mul32(float a, float b) { volatile float r = a * b; return r; }
static float div32(float a, float b) { if (b == 0.0f) abort(); volatile float r = a / b; return r; }
static double add64(double a, double b) { volatile double r = a + b; return r; }
static double sub64(double a, double b) { volatile double r = a - b; return r; }
static double mul64(double a, double b) { volatile double r = a * b; return r; }
static double div64(double a, double b) { if (b == 0.0) abort(); volatile double r = a / b; return r; }
#endif

static uint32_t bits32(float x) { uint32_t r; memcpy(&r, &x, sizeof r); return r; }
static uint64_t bits64(double x) { uint64_t r; memcpy(&r, &x, sizeof r); return r; }
static int observed_rounding_mode(void) {
    int (*volatile observe)(void) = fegetround;
    return observe();
}

int main(int argc, char **argv) {
    if (CHAR_BIT != 8 || FLT_RADIX != 2 || FLT_MANT_DIG != 24 || DBL_MANT_DIG != 53 ||
        FLT_MIN_EXP != -125 || FLT_MAX_EXP != 128 ||
        DBL_MIN_EXP != -1021 || DBL_MAX_EXP != 1024 || FLT_EVAL_METHOD != 0 ||
        sizeof(float) != 4 || sizeof(double) != 8 || observed_rounding_mode() != FE_TONEAREST) return 10;

    float a = 0x1.000002p0f, b = 0x1.fffffcp-1f;
    double x = 0x1.0000000000001p0, y = 0x1.ffffffffffffep-1;
    if (argc == 17) {
        a = strtof(argv[1], 0); b = strtof(argv[2], 0);
        x = strtod(argv[3], 0); y = strtod(argv[4], 0);
    } else if (argc != 1) {
        return 22;
    }

    uint32_t r32 = bits32(add32(mul32(a, b), -1.0f));
    uint64_t r64 = bits64(add64(mul64(x, y), -1.0));
    if (r32 != 0 || r64 != 0) return 11;
    if (bits64(add64(0x1.0000000000001p0, 0x1.ffep-54)) != UINT64_C(0x3ff0000000000001)) return 21;

    if (argc == 17) {
        float min_normal32 = strtof(argv[5], 0);
        float min_sub32 = strtof(argv[6], 0);
        float neg_min_sub32 = strtof(argv[7], 0);
        float neg_zero32 = strtof(argv[8], 0);
        float max32 = strtof(argv[9], 0);
        float nan_input32 = strtof(argv[10], 0);
        double min_normal64 = strtod(argv[11], 0);
        double min_sub64 = strtod(argv[12], 0);
        double neg_min_sub64 = strtod(argv[13], 0);
        double neg_zero64 = strtod(argv[14], 0);
        double max64 = strtod(argv[15], 0);
        double nan_input64 = strtod(argv[16], 0);

        if (bits32(mul32(min_normal32, 0.5f)) != UINT32_C(0x00400000)) return 12;
        if (bits64(mul64(min_normal64, 0.5)) != UINT64_C(0x0008000000000000)) return 13;
        if (bits32(mul32(min_sub32, 1.0f)) != UINT32_C(0x00000001)) return 23;
        if (bits64(mul64(min_sub64, 1.0)) != UINT64_C(0x0000000000000001)) return 24;
        if (bits32(mul32(neg_min_sub32, 0.5f)) != UINT32_C(0x80000000) ||
            bits64(mul64(neg_min_sub64, 0.5)) != UINT64_C(0x8000000000000000)) return 14;
        if (bits32(mul32(neg_zero32, 1.0f)) != UINT32_C(0x80000000) ||
            bits64(div64(neg_zero64, 1.0)) != UINT64_C(0x8000000000000000)) return 15;

        float inf32 = mul32(max32, 2.0f), nan32 = sub32(inf32, inf32);
        double inf64 = mul64(max64, 2.0), nan64 = sub64(inf64, inf64);
        if (!isinf(inf32) || !isinf(inf64) || !isnan(nan32) || !isnan(nan64)) return 16;
        if (!isnan(add32(nan_input32, 1.0f)) || !isnan(add64(nan_input64, 1.0)) ||
            !isnan(-nan_input32) || !isnan(-nan_input64)) return 25;
        if (nan32 == nan32 || nan64 == nan64 || !(nan32 != nan32) || !(nan64 != nan64)) return 17;
        if (bits32(div32(-2.0f, inf32)) != UINT32_C(0x80000000)) return 18;
        if (bits64(div64(-2.0, inf64)) != UINT64_C(0x8000000000000000)) return 19;
    }

    printf("round32=%08lx round64=%016llx eval=%d mode=%s\n",
           (unsigned long)r32, (unsigned long long)r64, FLT_EVAL_METHOD,
           argc == 17 ? "runtime" : "constant");
    return 0;
}
