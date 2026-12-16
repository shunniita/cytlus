/* Direct decomposed-input driver; no float bit decoding belongs to task 2.1. */
#include <inttypes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
static unsigned char captured[32];
static size_t captured_len;
static int calls, wanted_stream, wanted_status;
static int cytlus_io_write_bytes(int stream, const unsigned char *ptr, size_t len) {
    size_t i;
    ++calls;
    if (stream != wanted_stream || len > sizeof captured) exit(90);
    for (i = 0; i < len; ++i) captured[i] = ptr[i];
    captured_len = len;
    return wanted_status;
}
#include "float_digits.h"
int main(int argc, char **argv) {
    int sign, exponent, narrow, stream = 0;
    uint64_t significand;
    wanted_status = argc > 1 ? atoi(argv[1]) : 0;
    while (scanf("%d %" SCNu64 " %d %d", &sign, &significand, &exponent, &narrow) == 4) {
        int status;
        calls = 0;
        captured_len = 0;
        wanted_stream = stream;
        status = cytlus_io_float_digits(stream, sign, significand, exponent, narrow);
        if (calls != 1 || status != wanted_status) return 91;
        if (fwrite(captured, 1, captured_len, stdout) != captured_len || putchar('\n') == EOF) return 92;
        stream = 1 - stream;
    }
    return ferror(stdin) ? 93 : 0;
}
