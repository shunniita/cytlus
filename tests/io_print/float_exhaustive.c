/* Manual Linux/glibc exhaustive binary32 validation (io-print-float Task 2.3).
 * run_float_exhaustive.py extracts the actual production fragments unchanged.
 */
#define _POSIX_C_SOURCE 200809L
#include <fenv.h>
#include <float.h>
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#ifndef __GLIBC__
#error This oracle requires glibc strtof.
#endif
static char output[33];
static int writes;
static int cytlus_io_write_bytes(int stream, const unsigned char *ptr, size_t len) {
    if (stream != 0 || len >= sizeof output) return 90;
    memcpy(output, ptr, len);
    output[len] = '\0';
    ++writes;
    return 0;
}
#include "float_runtime.h"

typedef struct { uint64_t coefficient; int exponent, digits; } decimal;

/* Padding zeros and the required .0 are not significant digits. */
static int normalize(const char *text, decimal *value) {
    const char *p = text + (*text == '-');
    int fractional = 0, after_point = 0, seen = 0;
    value->coefficient = 0;
    value->digits = 0;
    while ((*p >= '0' && *p <= '9') || *p == '.') {
        if (*p == '.') {
            if (after_point) return 0;
            after_point = 1;
        } else {
            value->coefficient = value->coefficient * 10 + (unsigned)(*p - '0');
            if (*p != '0' || seen) { ++value->digits; seen = 1; }
            fractional += after_point;
        }
        ++p;
    }
    value->exponent = -fractional;
    if (*p == 'e') {
        char *end;
        long exponent = strtol(p + 1, &end, 10);
        if (end == p + 1 || *end || exponent < -100 || exponent > 100) return 0;
        value->exponent += (int)exponent;
    } else if (*p) return 0;
    if (!seen) return 0;
    while (value->coefficient % 10 == 0) {
        value->coefficient /= 10;
        ++value->exponent;
        --value->digits;
    }
    return value->digits >= 1 && value->digits <= 9;
}

static int reads_as(const char *text, uint32_t bits) {
    union { float value; uint32_t bits; } parsed;
    char *end;
    parsed.value = strtof(text, &end);
    return end != text && *end == '\0' && parsed.bits == bits;
}

/* Both adjacent points at the coarser decimal scale are required. Their
 * coefficient can carry (99... + 1); scientific input handles this exactly.
 * Any still shorter decimal lies on this grid, so the adjacent pair suffices.
 */
static int shorter_exists(uint32_t bits, decimal value) {
    char candidate[40];
    uint64_t lower = value.coefficient / 10;
    const char *sign = bits >> 31 ? "-" : "";
    snprintf(candidate, sizeof candidate, "%s%" PRIu64 "e%d", sign, lower, value.exponent + 1);
    if (reads_as(candidate, bits)) return 1;
    snprintf(candidate, sizeof candidate, "%s%" PRIu64 "e%d", sign, lower + 1, value.exponent + 1);
    return reads_as(candidate, bits);
}

static const char *check_text(uint32_t bits, const char *text) {
    uint32_t magnitude = bits & UINT32_C(0x7fffffff);
    decimal value;
    if (magnitude > UINT32_C(0x7f800000)) return strcmp(text, "NaN") ? "NaN spelling" : NULL;
    if (magnitude == UINT32_C(0x7f800000))
        return strcmp(text, bits >> 31 ? "-inf" : "inf") ? "infinity spelling" : NULL;
    if (!reads_as(text, bits)) return "roundtrip bits";
    if (magnitude == 0) return strcmp(text, bits >> 31 ? "-0.0" : "0.0") ? "zero spelling" : NULL;
    if (!normalize(text, &value)) return "normalized significant digits";
    if (value.digits > 1 && shorter_exists(bits, value)) return "shorter decimal exists";
    return NULL;
}

static int self_test(void) {
    static const struct { uint32_t bits; const char *text; int valid; } cases[] = {
        {0, "0.0", 1}, {UINT32_C(0x80000000), "-0.0", 1},
        {UINT32_C(0x80000000), "0.0", 0}, {UINT32_C(0x3f800000), "1.0", 1},
        {UINT32_C(0x3f800000), "1.0000001", 0},
        {UINT32_C(0x3dcccccd), "0.100000001", 0},
        /* Upper and lower coarser neighbors respectively catch these. */
        {UINT32_C(0x3f800000), "0.99999999", 0},
        {UINT32_C(0x3f800000), "1.00000001", 0},
        {1, "1e-45", 1}, {UINT32_C(0x7f800000), "inf", 1},
        {UINT32_C(0xff800000), "-inf", 1}, {UINT32_C(0xff800000), "inf", 0},
        {UINT32_C(0xff800001), "NaN", 1}, {UINT32_C(0x7fc00000), "nan", 0},
        {UINT32_C(0x4b189680), "10000000.0", 1}
    };
    size_t i;
    for (i = 0; i < sizeof cases / sizeof cases[0]; ++i) {
        const char *failure = check_text(cases[i].bits, cases[i].text);
        if ((failure == NULL) != cases[i].valid) {
            fprintf(stderr, "self-test %zu: %s\n", i, failure ? failure : "missed corruption");
            return 1;
        }
    }
    puts("PASS oracle controls: signed zero, roundtrip, both shorter neighbors/carry, significant padding, special spelling");
    return 0;
}

static int check_range(uint64_t start, uint64_t end) {
    uint64_t bits, finite = 0, nan_count = 0, infinity = 0;
    struct timespec before, after;
    clock_gettime(CLOCK_MONOTONIC, &before);
    for (bits = start; bits < end; ++bits) {
        union { uint32_t bits; float value; } input;
        const char *failure;
        uint32_t magnitude = (uint32_t)bits & UINT32_C(0x7fffffff);
        input.bits = (uint32_t)bits;
        writes = 0;
        output[0] = '\0';
        if (cytlus_io_write_f32(0, input.value) != 0 || writes != 1) failure = "memory sink write";
        else failure = check_text((uint32_t)bits, output);
        if (failure) {
            fprintf(stderr, "FAIL bits=%08" PRIx64 " output=%s reason=%s\n", bits, output, failure);
            return 1;
        }
        if (magnitude < UINT32_C(0x7f800000)) ++finite;
        else if (magnitude == UINT32_C(0x7f800000)) ++infinity;
        else ++nan_count;
    }
    clock_gettime(CLOCK_MONOTONIC, &after);
    printf("{\"start\":%" PRIu64 ",\"end\":%" PRIu64 ",\"count\":%" PRIu64
           ",\"finite\":%" PRIu64 ",\"nan\":%" PRIu64 ",\"infinity\":%" PRIu64 ",\"failures\":0,\"seconds\":%.9f}\n",
           start, end, end - start, finite, nan_count, infinity,
           after.tv_sec - before.tv_sec + (after.tv_nsec - before.tv_nsec) / 1e9);
    return 0;
}

int main(int argc, char **argv) {
    uint64_t start, end;
    char *tail;
    if (FLT_RADIX != 2 || FLT_MANT_DIG != 24 || sizeof(float) != 4 || fegetround() != FE_TONEAREST) return 95;
    if (argc == 2 && strcmp(argv[1], "--self-test") == 0) return self_test();
    if (argc != 3) return 96;
    start = strtoull(argv[1], &tail, 0);
    if (!*argv[1] || *tail) return 96;
    end = strtoull(argv[2], &tail, 0);
    if (!*argv[2] || *tail || start >= end || end > UINT64_C(4294967296)) return 96;
    return check_range(start, end);
}
