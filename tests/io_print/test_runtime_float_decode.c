/* Raw IEEE bit inputs exercise the runtime union decoders. */
#ifdef _MSC_VER
#define _CRT_SECURE_NO_WARNINGS
#endif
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
#include "float_runtime.h"
int main(int argc, char **argv) {
    int width, stream = 0;
    uint64_t bits;
    wanted_status = argc > 1 ? atoi(argv[1]) : 0;
    while (scanf("%d %" SCNx64, &width, &bits) == 2) {
        int status;
        size_t i;
        calls = 0;
        captured_len = 0;
        wanted_stream = stream;
        if (width == 32) {
            union { uint32_t bits; float value; } input;
            input.bits = (uint32_t)bits;
            status = cytlus_io_write_f32(stream, input.value);
        } else if (width == 64) {
            union { uint64_t bits; double value; } input;
            input.bits = bits;
            status = cytlus_io_write_f64(stream, input.value);
        } else return 94;
        if (calls != 1 || status != wanted_status) return 91;
        for (i = 0; i < captured_len; ++i) {
            if (printf("%02x", (unsigned int)captured[i]) < 0) return 92;
        }
        if (putchar('\n') == EOF) return 92;
        stream = 1 - stream;
    }
    return ferror(stdin) ? 93 : 0;
}
