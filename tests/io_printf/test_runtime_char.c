/*
 * Driver for the format_char fragment, fed "flags width precision conversion codepoint" lines.
 * Kept apart from test_runtime_int_text.c because the char-type compatibility baseline
 * freezes the hash of that file.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#include "format.h"

int main(void) {
    unsigned flags, width;
    int precision;
    char conversion;
    unsigned long value;
    while (scanf("%u %u %d %c %lu", &flags, &width, &precision, &conversion, &value) == 5) {
        cytlus_io_fmt_sink count = {0}, output = {0};
        unsigned char buf[4098];
        cytlus_io_fmt_char(&count, (uint32_t)value, flags, width);
        if (count.status != 0 || count.len >= sizeof buf) return 1;
        buf[count.len] = 0xa5;
        output.buf = buf;
        cytlus_io_fmt_char(&output, (uint32_t)value, flags, width);
        if (output.status != 0 || output.len != count.len || buf[count.len] != 0xa5) return 1;
        for (size_t i = 0; i < count.len; ++i) printf("%02x", (unsigned)buf[i]);
        putchar('\n');
    }
    return !feof(stdin) || ferror(stdin) || ferror(stdout);
}
