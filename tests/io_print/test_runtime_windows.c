/* Record the exact order and arguments of the Windows CRT calls. */
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <limits.h>
#include <io.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>

static const unsigned char bytes[] = {'a', 0, 'b', '\r', '\n', 'c', 'd'};
enum { original = 17, copy_fd = 23 };
static FILE *expected_fp;
static const char *scenario;
static const char *calls;
static size_t remaining;
static size_t offset;

static void check(int ok) {
    if (!ok) {
        fprintf(stderr, "FAIL %s at offset %zu, remaining calls '%s'\n", scenario, offset, calls);
        exit(1);
    }
}

/* Each character consumes exactly one expected call, including failed calls. */
static void record(char call) {
    check(*calls == call);
    calls++;
}

static int mock_fflush(FILE *fp) {
    record('F');
    check(fp == expected_fp);
    return strcmp(scenario, "flush error") == 0 ? EOF : 0;
}

static int mock_fileno(FILE *fp) {
    record('I');
    check(fp == expected_fp);
    return strcmp(scenario, "fileno error") == 0 ? -1 : original;
}

static int mock_dup(int fd) {
    record('D');
    check(fd == original);
    return strcmp(scenario, "dup error") == 0 ? -1 : copy_fd;
}

static int mock_setmode(int fd, int mode) {
    record('M');
    check(fd == copy_fd && mode == _O_BINARY);
    return strcmp(scenario, "mode error") == 0 ? -1 : _O_TEXT;
}

static int mock_write(int fd, const void *ptr, unsigned int count) {
    record('W');
    check(fd == copy_fd && ptr == bytes + offset);
    check(count == (remaining > 5 ? 5 : remaining));
    if (strcmp(scenario, "zero") == 0) {
        return 0;
    }
    if (offset != 0 && strstr(scenario, "write error") != NULL) {
        return -1;
    }
    if (offset == 0 && (strcmp(scenario, "partial") == 0 || strstr(scenario, "write error") != NULL)) {
        count = 2;
    }
    offset += count;
    remaining -= count;
    return (int)count;
}

static int mock_close(int fd) {
    record('C');
    check(fd == copy_fd);
    return strstr(scenario, "close error") != NULL ? -1 : 0;
}

#undef fflush
#define fflush mock_fflush
#define _fileno mock_fileno
#define _dup mock_dup
#define _setmode mock_setmode
#define _write mock_write
#define _close mock_close
/* Scale the chunk boundary down so both pointer advances stay inside bytes. */
#undef INT_MAX
#define INT_MAX 5
#include "../../src/codegen/io_runtime.c"

static void run_case(int stream, const char *name, const char *sequence, int length, int status) {
    scenario = name;
    calls = sequence;
    expected_fp = stream == 0 ? stdout : stderr;
    offset = 0;
    remaining = length > 0 ? (size_t)length : 0;
    if (length < 0) {
        check(cytlus_io_flush(stream) == status);
    } else {
        check(cytlus_io_write_bytes(stream, length ? bytes : NULL, remaining) == status);
    }
    check(*calls == '\0');
    check(status != 0 || remaining == 0);
}

int main(void) {
    /* The format fragments are covered by test_runtime_format.c. */
    (void)cytlus_io_write_signed;
    (void)cytlus_io_write_unsigned;
    (void)cytlus_io_write_bool;
    (void)cytlus_io_write_newline;
    for (int stream = 0; stream < 2; stream++) {
        run_case(stream, "flush error", "F", 5, 3);
        run_case(stream, "empty", "F", 0, 0);
        run_case(stream, "flush error", "F", 0, 3);
        run_case(stream, "fileno error", "FI", 5, 2);
        run_case(stream, "dup error", "FID", 5, 2);
        run_case(stream, "mode error", "FIDMC", 5, 2);
        run_case(stream, "partial", "FIDMWWC", 5, 0);
        run_case(stream, "zero", "FIDMWC", 5, 2);
        run_case(stream, "write error", "FIDMWWC", 5, 2);
        run_case(stream, "write error + close error", "FIDMWWC", 5, 2);
        run_case(stream, "close error", "FIDMWC", 5, 2);
        run_case(stream, "split", "FIDMWWC", 7, 0);
        run_case(stream, "explicit", "F", -1, 0);
        run_case(stream, "flush error", "F", -1, 3);
    }
    puts("PASS windows");
    return 0;
}
