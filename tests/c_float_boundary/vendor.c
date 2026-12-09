#include "vendor.h"
#include <inttypes.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

/* IEEE 754の固定ビット列。生成Cや往復した値から期待値を作らない */
static const struct {
    const char *name;
    uint32_t narrow;
    uint64_t wide;
    int nan;
} values[] = {
    {"positive-zero", UINT32_C(0x00000000), UINT64_C(0x0000000000000000), 0},
    {"negative-zero", UINT32_C(0x80000000), UINT64_C(0x8000000000000000), 0},
    {"positive-infinity", UINT32_C(0x7f800000), UINT64_C(0x7ff0000000000000), 0},
    {"negative-infinity", UINT32_C(0xff800000), UINT64_C(0xfff0000000000000), 0},
    {"minimum-subnormal", UINT32_C(0x00000001), UINT64_C(0x0000000000000001), 0},
    {"maximum-subnormal", UINT32_C(0x007fffff), UINT64_C(0x000fffffffffffff), 0},
    {"minimum-normal", UINT32_C(0x00800000), UINT64_C(0x0010000000000000), 0},
    {"maximum-normal", UINT32_C(0x7f7fffff), UINT64_C(0x7fefffffffffffff), 0},
    {"ordinary-positive", UINT32_C(0x3fc00000), UINT64_C(0x3ff8000000000000), 0},
    {"ordinary-negative", UINT32_C(0xc0200000), UINT64_C(0xc004000000000000), 0},
    {"quiet-nan", UINT32_C(0x7fc00001), UINT64_C(0x7ff8000000000001), 1}
};

#define VALUE_COUNT (sizeof(values) / sizeof(values[0]))
static size_t current;
static unsigned failures;
static unsigned calls;

static float make_f32(size_t index) {
    float value;
    memcpy(&value, &values[index].narrow, sizeof(value));
    return value;
}

static double make_f64(size_t index) {
    double value;
    memcpy(&value, &values[index].wide, sizeof(value));
    return value;
}

static void check_f32(const char *stage, float value, size_t expected) {
    uint32_t bits;
    memcpy(&bits, &value, sizeof(bits));
    if (values[expected].nan ? value == value : bits != values[expected].narrow) {
        fprintf(stderr, "mismatch %s f32 %s: got %08" PRIx32 "\n", stage, values[expected].name, bits);
        ++failures;
    }
}

static void check_f64(const char *stage, double value, size_t expected) {
    uint64_t bits;
    memcpy(&bits, &value, sizeof(bits));
    if (values[expected].nan ? value == value : bits != values[expected].wide) {
        fprintf(stderr, "mismatch %s f64 %s: got %016" PRIx64 "\n", stage, values[expected].name, bits);
        ++failures;
    }
}

static Sample make_sample(size_t index) {
    Sample value = {make_f32(index), make_f64(index), (int8_t)((int)index - 5)};
    return value;
}

static void check_sample(const char *stage, const Sample *value, size_t expected) {
    check_f32(stage, value->narrow, expected);
    check_f64(stage, value->wide, expected);
    if (value->tag != (int8_t)((int)expected - 5)) {
        fprintf(stderr, "mismatch %s tag %s: got %d\n", stage, values[expected].name, (int)value->tag);
        ++failures;
    }
}

static size_t next_value(void) { return (current + 1) % VALUE_COUNT; }

float vendor_f32(float value) {
    ++calls;
    check_f32("extern-input", value, current);
    return make_f32(next_value());
}

double vendor_f64(double value) {
    ++calls;
    check_f64("extern-input", value, current);
    return make_f64(next_value());
}

Sample vendor_value(Sample value) {
    ++calls;
    check_sample("extern-value-input", &value, current);
    return make_sample(next_value());
}

Sample vendor_reference(const Sample *value, float narrow, double wide, int8_t tag) {
    Sample fields = {narrow, wide, tag};
    ++calls;
    check_sample("extern-reference-input", value, current);
    check_sample("cytlus-field-layout", &fields, current);
    return make_sample(next_value());
}

int main(void) {
    if (sizeof(float) != sizeof(uint32_t) || sizeof(double) != sizeof(uint64_t)) {
        fprintf(stderr, "unsupported C float object size\n");
        return 1;
    }
    printf("layout Sample size=%zu narrow=%zu wide=%zu tag=%zu\n", sizeof(Sample),
           offsetof(Sample, narrow), offsetof(Sample, wide), offsetof(Sample, tag));
    for (current = 0; current < VALUE_COUNT; ++current) {
        Sample input = make_sample(current);
        Sample output;
        check_f32("export-return", boundary_f32(input.narrow), next_value());
        check_f64("export-return", boundary_f64(input.wide), next_value());
        output = boundary_value(input);
        check_sample("export-value-return", &output, next_value());
        output = boundary_reference(input);
        check_sample("export-reference-return", &output, next_value());
        check_sample("reference-input-unchanged", &input, current);
    }
    if (calls != VALUE_COUNT * 4) {
        fprintf(stderr, "mismatch extern calls: got %u expected %zu\n", calls, VALUE_COUNT * 4);
        ++failures;
    }
    if (failures) { return 1; }
    printf("PASS roundtrip values=%zu routes=4 calls=%u\n", VALUE_COUNT, calls);
    return 0;
}
