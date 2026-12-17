#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include "format.h"

struct input {
    unsigned flags, width;
    int precision;
    char conversion, value[33];
};

static void render(cytlus_io_fmt_sink *sink, const struct input *in) {
#ifdef CYTLUS_IO_FORMAT_INT
    int is_signed = in->conversion == 'd' || in->conversion == 'i';
    int64_t signed_value = is_signed ? strtoll(in->value, NULL, 10) : 0;
    uint64_t unsigned_value = is_signed ? 0 : strtoull(in->value, NULL, 10);
    cytlus_io_fmt_int(sink, signed_value, unsigned_value, in->conversion,
                      in->flags, in->width, in->precision);
#else
    unsigned char bytes[16];
    size_t len = 0;
    if (in->value[0] != '-') {
        for (size_t i = 0; in->value[i] != '\0'; i += 2) {
            unsigned byte;
            if (in->value[i + 1] == '\0' || sscanf(in->value + i, "%2x", &byte) != 1) exit(1);
            bytes[len++] = (unsigned char)byte;
        }
    }
    cytlus_io_fmt_text(sink, len ? bytes : NULL, len, in->flags, in->width, in->precision);
#endif
}

int main(void) {
    struct input in;
    while (scanf("%u %u %d %c %32s", &in.flags, &in.width, &in.precision, &in.conversion, in.value) == 5) {
        cytlus_io_fmt_sink count = {0}, output = {0};
        unsigned char buf[4098];
        render(&count, &in);
        if (count.status != 0 || count.len >= sizeof buf) return 1;
        buf[count.len] = 0xa5;
        output.buf = buf;
        render(&output, &in);
        if (output.status != 0 || output.len != count.len || buf[count.len] != 0xa5) return 1;
        for (size_t i = 0; i < count.len; ++i) printf("%02x", (unsigned)buf[i]);
        putchar('\n');
    }
    return !feof(stdin) || ferror(stdin) || ferror(stdout);
}
