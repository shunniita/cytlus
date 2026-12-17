#include <locale.h>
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

static int check_round(double value, int limit) {
    cytlus_io_fmt_float_ratio ratio = {0};
    cytlus_io_fmt_float_decimal result = {0};
    cytlus_io_fmt_float_normalize(&ratio, value);
    cytlus_io_fmt_float_round(&result, &ratio, limit);
    if (result.count > 767 || result.count < 0) return 1;
    printf("%d ", result.order);
    if (result.count == 0) putchar('-');
    for (int i = 0; i < result.count; ++i) putchar(result.digits[i]);
    putchar('\n');
    return 0;
}

static int check_format(double value) {
    unsigned flags, width;
    int precision;
    char conversion;
    if (scanf("%u %u %d %c", &flags, &width, &precision, &conversion) != 4) return 1;
    cytlus_io_fmt_sink count = {0}, output = {0};
    unsigned char buf[4500];
    cytlus_io_fmt_float(&count, value, conversion, flags, width, precision);
    if (count.status != 0 || count.len >= sizeof buf) return 1;
    buf[count.len] = 0xa5;
    output.buf = buf;
    cytlus_io_fmt_float(&output, value, conversion, flags, width, precision);
    if (output.status != 0 || output.len != count.len || buf[count.len] != 0xa5) return 1;
    if (fwrite(buf, 1, count.len, stdout) != count.len) return 1;
    putchar('\n');
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 2) {
        if (!setlocale(LC_NUMERIC, argv[1]) || localeconv()->decimal_point[0] != ',') return 2;
    }
    unsigned width;
    char hex[17];
    char stage;
    while (scanf(" %c %u %16s", &stage, &width, hex) == 3) {
        double value = decode(width, hex);
        if (stage == 'N') {
            if (check_ratio(value)) return 1;
        } else if (stage == 'F') {
            if (check_format(value)) return 1;
        } else {
            int limit;
            if (scanf("%d", &limit) != 1 || check_round(value, limit)) return 1;
        }
    }
    return !feof(stdin) || ferror(stdin) || ferror(stdout);
}
