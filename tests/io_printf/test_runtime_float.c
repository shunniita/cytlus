#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include "format.h"

static double decode(unsigned width, const char *hex) {
    uint64_t bits = strtoull(hex, NULL, 16);
    if (width == 32) {
        union { uint32_t bits; float value; } repr = { (uint32_t)bits };
        return repr.value;
    }
    union { uint64_t bits; double value; } repr = { bits };
    return repr.value;
}

static int check_ratio(double value) {
    cytlus_io_fmt_float_ratio ratio = {0};
    cytlus_io_fmt_float_normalize(&ratio, value);
    int first = 0;
    if (ratio.r.used != 0) {
        if (ratio.r.used > 34 || ratio.s.used > 34 ||
            cytlus_io_fmt_float_cmp(&ratio.r, &ratio.s) >= 0) return 1;
        cytlus_io_fmt_float_mul(&ratio.r, 10);
        while (cytlus_io_fmt_float_cmp(&ratio.r, &ratio.s) >= 0) {
            cytlus_io_fmt_float_sub(&ratio.r, &ratio.s);
            ++first;
        }
        if (first < 1 || first > 9) return 1;
    }
    printf("%d %d %d %d\n", ratio.negative, ratio.special, ratio.order, first);
    return 0;
}

int main(void) {
    unsigned width;
    char hex[17];
    while (scanf("%u %16s", &width, hex) == 2) {
        if (check_ratio(decode(width, hex))) return 1;
    }
    return !feof(stdin) || ferror(stdin) || ferror(stdout);
}
