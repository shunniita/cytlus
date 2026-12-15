/*
 * Driver for the value and newline fragments in src/codegen/io_runtime.c.
 * Writes the same sequence to stdout and stderr; verify_runtime.py compares the bytes.
 */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#ifdef _WIN32
#include <limits.h>
#include <io.h>
#include <fcntl.h>
#endif
#include "../../src/codegen/io_runtime.c"

enum { NATIVE = 0, LF = 1, CRLF = 2 };

/* Exit status is the first nonzero runtime code. */
#define TRY(call) do { int status_ = (call); if (status_ != 0) return status_; } while (0)

static int write_sequence(int stream) {
    static const int64_t signed_values[] = {
        0, INT8_MIN, INT8_MAX, INT16_MIN, INT16_MAX, INT32_MIN, INT32_MAX, INT64_MIN, INT64_MAX,
    };
    static const uint64_t unsigned_values[] = {0, UINT8_MAX, UINT16_MAX, UINT32_MAX, UINT64_MAX};
    static const unsigned char nul[] = {'a', 0, 'b'};
    static const unsigned char breaks[] = {'a', '\n', 'b', '\r', 'c', '\r', '\n', 'd'};
    size_t i;

    for (i = 0; i < sizeof signed_values / sizeof signed_values[0]; i++) {
        TRY(cytlus_io_write_signed(stream, signed_values[i]));
        TRY(cytlus_io_write_newline(stream, LF));
    }
    for (i = 0; i < sizeof unsigned_values / sizeof unsigned_values[0]; i++) {
        TRY(cytlus_io_write_unsigned(stream, unsigned_values[i]));
        TRY(cytlus_io_write_newline(stream, LF));
    }
    TRY(cytlus_io_write_bool(stream, true));
    TRY(cytlus_io_write_newline(stream, LF));
    TRY(cytlus_io_write_bool(stream, false));
    TRY(cytlus_io_write_newline(stream, LF));
    TRY(cytlus_io_write_bytes(stream, nul, sizeof nul));
    TRY(cytlus_io_write_newline(stream, LF));
    TRY(cytlus_io_write_bytes(stream, breaks, sizeof breaks));
    TRY(cytlus_io_write_newline(stream, LF));
    TRY(cytlus_io_write_newline(stream, LF));
    TRY(cytlus_io_write_newline(stream, CRLF));
    TRY(cytlus_io_write_newline(stream, NATIVE));
    TRY(cytlus_io_write_newline(stream, LF));
    TRY(cytlus_io_write_newline(stream, NATIVE));
    return 0;
}

int main(void) {
    (void)cytlus_io_flush;
    TRY(write_sequence(0));
    TRY(write_sequence(1));
    return 0;
}
