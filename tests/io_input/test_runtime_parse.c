#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "parse.h"

/* Each input line is "<type> <hex bytes>", with "-" for an empty range.
   Each output line is "ok <value>", "invalid" or "range". */
static int hex_value(int c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}

static void report(int status, int is_signed, int64_t s, uint64_t u) {
    if (status == 1) {
        printf("invalid\n");
    } else if (status == 2) {
        printf("range\n");
    } else if (status != 0) {
        printf("bad status %d\n", status);
        exit(1);
    } else if (is_signed) {
        printf("ok %lld\n", (long long)s);
    } else {
        printf("ok %llu\n", (unsigned long long)u);
    }
}

int main(void) {
    static char line[8192];
    static unsigned char bytes[4096];
    static const struct { const char *name; int is_signed; int64_t min; int64_t max; uint64_t umax; } types[] = {
        {"i8", 1, INT8_MIN, INT8_MAX, 0},
        {"i16", 1, INT16_MIN, INT16_MAX, 0},
        {"i32", 1, INT32_MIN, INT32_MAX, 0},
        {"i64", 1, INT64_MIN, INT64_MAX, 0},
        {"u8", 0, 0, 0, UINT8_MAX},
        {"u16", 0, 0, 0, UINT16_MAX},
        {"u32", 0, 0, 0, UINT32_MAX},
        {"u64", 0, 0, 0, UINT64_MAX},
    };
    while (fgets(line, sizeof line, stdin) != NULL) {
        char *space = strchr(line, ' ');
        char *hex;
        size_t len = 0;
        size_t t;
        if (space == NULL) {
            return 2;
        }
        *space = '\0';
        hex = space + 1;
        if (hex[0] != '-') {
            while (hex_value((unsigned char)hex[0]) >= 0 && hex_value((unsigned char)hex[1]) >= 0) {
                if (len == sizeof bytes) {
                    return 2;
                }
                bytes[len++] = (unsigned char)(hex_value((unsigned char)hex[0]) * 16 + hex_value((unsigned char)hex[1]));
                hex += 2;
            }
        }
        for (t = 0; t < sizeof types / sizeof types[0]; ++t) {
            if (strcmp(line, types[t].name) == 0) {
                break;
            }
        }
        if (t == sizeof types / sizeof types[0]) {
            return 2;
        }
        if (types[t].is_signed) {
#ifdef CYTLUS_IO_PARSE_SIGNED
            int64_t value = 0;
            int status = cytlus_io_parse_signed(len == 0 ? NULL : bytes, len, types[t].min, types[t].max, &value);
            report(status, 1, value, 0);
#else
            printf("skip\n");
#endif
        } else {
#ifdef CYTLUS_IO_PARSE_UNSIGNED
            uint64_t value = 0;
            int status = cytlus_io_parse_unsigned(len == 0 ? NULL : bytes, len, types[t].umax, &value);
            report(status, 0, 0, value);
#else
            printf("skip\n");
#endif
        }
        fflush(stdout);
    }
    return 0;
}
