/*
 * Unit driver for the hosted write and flush fragments in src/codegen/io_runtime.c.
 * With CYTLUS_IO_TEST_MOCK, fwrite/ferror/fflush are replaced by recorders that
 * inject failures; otherwise the real streams are used and the caller checks bytes.
 */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#ifdef CYTLUS_IO_TEST_MOCK

static struct {
    size_t short_by;
    int ferror_result;
    int fflush_result;
    int fwrite_calls;
    int fflush_calls;
    FILE *fwrite_fp;
    FILE *fflush_fp;
    unsigned char bytes[64];
    size_t byte_count;
} mock;

static size_t mock_fwrite(const void *ptr, size_t size, size_t count, FILE *fp) {
    size_t written = count - mock.short_by;
    mock.fwrite_calls++;
    mock.fwrite_fp = fp;
    memcpy(mock.bytes + mock.byte_count, ptr, size * written);
    mock.byte_count += size * written;
    return written;
}

static int mock_ferror(FILE *fp) {
    (void)fp;
    return mock.ferror_result;
}

static int mock_fflush(FILE *fp) {
    mock.fflush_calls++;
    mock.fflush_fp = fp;
    return mock.fflush_result;
}

#undef fwrite
#undef ferror
#undef fflush
/* Exercise the portable branch even when this mock runs on Windows. */
#undef _WIN32
#define fwrite mock_fwrite
#define ferror mock_ferror
#define fflush mock_fflush
#include "../../src/codegen/io_runtime.c"
#undef fwrite
#undef ferror
#undef fflush

static int failures;

static void reset(void) {
    memset(&mock, 0, sizeof mock);
}

static void check(int ok, const char *name) {
    if (!ok) {
        failures++;
        fprintf(stderr, "FAIL %s\n", name);
    }
}

int main(void) {
    static const unsigned char text[] = {'a', 0, 'b', '\r', '\n'};
    int stream;

    /* The format fragments are covered by test_runtime_format.c. */
    (void)cytlus_io_write_signed;
    (void)cytlus_io_write_unsigned;
    (void)cytlus_io_write_bool;
    (void)cytlus_io_write_newline;
    for (stream = 0; stream < 2; stream++) {
        FILE *fp = stream == 0 ? stdout : stderr;

        reset();
        check(cytlus_io_write_bytes(stream, text, sizeof text) == 0, "write ok");
        check(mock.fwrite_calls == 1 && mock.fwrite_fp == fp, "write stream");
        check(mock.byte_count == sizeof text && memcmp(mock.bytes, text, sizeof text) == 0, "write bytes");
        check(mock.fflush_calls == 1 && mock.fflush_fp == fp, "write flushes");

        reset();
        check(cytlus_io_write_bytes(stream, NULL, 0) == 0, "empty ok");
        check(mock.fwrite_calls == 0 && mock.fflush_calls == 1 && mock.fflush_fp == fp, "empty only flushes");

        reset();
        mock.short_by = 1;
        check(cytlus_io_write_bytes(stream, text, sizeof text) == 2, "short write");
        check(mock.fflush_calls == 0, "short write skips flush");

        reset();
        mock.ferror_result = 1;
        check(cytlus_io_write_bytes(stream, text, sizeof text) == 2, "stream error");
        check(mock.fflush_calls == 0, "stream error skips flush");

        reset();
        mock.fflush_result = EOF;
        check(cytlus_io_write_bytes(stream, text, sizeof text) == 3, "implicit flush failure");

        reset();
        mock.fflush_result = EOF;
        check(cytlus_io_write_bytes(stream, NULL, 0) == 3, "empty flush failure");

        reset();
        check(cytlus_io_flush(stream) == 0, "explicit flush ok");
        check(mock.fwrite_calls == 0 && mock.byte_count == 0, "explicit flush adds no bytes");
        check(mock.fflush_calls == 1 && mock.fflush_fp == fp, "explicit flush stream");

        reset();
        mock.fflush_result = EOF;
        check(cytlus_io_flush(stream) == 3, "explicit flush failure");
        check(mock.fwrite_calls == 0, "failed flush adds no bytes");
    }

    if (failures != 0) {
        return 1;
    }
    puts("PASS mock");
    return 0;
}

#else

#ifdef _WIN32
#include <limits.h>
#include <io.h>
#include <fcntl.h>
#endif
#include "../../src/codegen/io_runtime.c"

/* Exit status is the first nonzero runtime code, so the caller can see which stage failed. */
int main(int argc, char **argv) {
    static const unsigned char out[] = {'a', 0, 'b', '\n'};
    static const unsigned char err[] = {'e', '\r', '\n'};
    int code = 0;

    /* The format fragments are covered by test_runtime_format.c. */
    (void)cytlus_io_write_signed;
    (void)cytlus_io_write_unsigned;
    (void)cytlus_io_write_bool;
    (void)cytlus_io_write_newline;
    if (argc != 2) {
        return 100;
    }
    if (strcmp(argv[1], "mixed") == 0) {
        for (int stream = 0; stream < 2; stream++) {
            FILE *fp = stream == 0 ? stdout : stderr;
            if (fprintf(fp, "pre\n") < 0) {
                return 102;
            }
            code = cytlus_io_write_bytes(stream, out, sizeof out);
            if (code != 0) {
                return code;
            }
            if (fprintf(fp, "post\n") < 0 || fflush(fp) != 0) {
                return 103;
            }
        }
        return 0;
    }
    if (strcmp(argv[1], "write") == 0) {
        code = cytlus_io_write_bytes(0, out, sizeof out);
        code = code ? code : cytlus_io_write_bytes(1, err, sizeof err);
        code = code ? code : cytlus_io_write_bytes(0, NULL, 0);
        code = code ? code : cytlus_io_write_bytes(1, NULL, 0);
        code = code ? code : cytlus_io_flush(0);
        code = code ? code : cytlus_io_flush(1);
        return code;
    }
    if (strcmp(argv[1], "write-stdout") == 0) {
        return cytlus_io_write_bytes(0, out, sizeof out);
    }
    if (strcmp(argv[1], "flush-stdout") == 0) {
        if (fputs("x", stdout) == EOF) {
            return 101;
        }
        return cytlus_io_flush(0);
    }
    return 100;
}

#endif
