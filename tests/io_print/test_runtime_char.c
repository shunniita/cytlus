/*
 * Driver for the encode_utf8 and write_char fragments in src/codegen/io_runtime.c.
 * Writes the same sequence to stdout and stderr; verify_runtime.py compares the bytes.
 * Kept apart from test_runtime_format.c because the char-type compatibility baseline
 * freezes the hash of that file.
 */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#ifdef _WIN32
#include <limits.h>
#include <io.h>
#include <fcntl.h>
#endif
#define CYTLUS_IO_ENCODE_UTF8
#define CYTLUS_IO_WRITE_CHAR
#include "../../src/codegen/io_runtime.c"

static const uint32_t CHARS[] = {0, 0x7f, 0x80, 0x7ff, 0x800, 0xffff, 0x10000, 0x10ffff};
static const size_t LENGTHS[] = {1, 1, 2, 2, 3, 3, 4, 4};

int main(void) {
    (void)cytlus_io_flush;
    (void)cytlus_io_write_signed;
    (void)cytlus_io_write_unsigned;
    (void)cytlus_io_write_bool;
    for (size_t i = 0; i < sizeof CHARS / sizeof CHARS[0]; i++) {
        unsigned char out[4];
        if (cytlus_io_encode_utf8(CHARS[i], out) != LENGTHS[i]) return 100 + (int)i;
    }
    for (int stream = 0; stream < 2; stream++) {
        for (size_t i = 0; i < sizeof CHARS / sizeof CHARS[0]; i++) {
            int status = cytlus_io_write_char(stream, CHARS[i]);
            if (status != 0) return status;
            status = cytlus_io_write_newline(stream, 1);
            if (status != 0) return status;
        }
    }
    return 0;
}
