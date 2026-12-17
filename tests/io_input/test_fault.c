/* Insert an I/O error after a successful prefix, including while discarding
   a long line. The ordinary drivers exercise the real OS adapters. */
#include <stddef.h>
#include <stdint.h>

static const char *pending;
static int fail_after_peek;

static int cytlus_io_read_byte(int *out) {
    if (*pending == '\0' || fail_after_peek == 2) {
        return 7;
    }
    *out = (unsigned char)*pending++;
    return 0;
}

static int cytlus_io_peek_byte(int *out) {
    if (*pending == '\0') {
        return 7;
    }
    if (fail_after_peek == 1) {
        fail_after_peek = 2;
    }
    *out = (unsigned char)*pending;
    return 0;
}

#include "fault.h"

int main(void) {
    unsigned char buf[4] = { 17, 0, 0, 71 };
    int64_t n = 0;
    pending = "a";
    if (cytlus_io_read(buf + 1, 2, &n) != 7) {
        return 1;
    }
    pending = "a";
    if (cytlus_io_read_line(buf + 1, 2, &n) != 7) {
        return 2;
    }
    pending = "abcd";
    if (cytlus_io_read_line(buf + 1, 2, &n) != 7 || *pending != '\0') {
        return 3;
    }
    pending = "abc\r";
    if (cytlus_io_read_line(buf + 1, 2, &n) != 7) {
        return 4;
    }
    pending = "ab\r\n";
    fail_after_peek = 1;
    if (cytlus_io_read_line(buf + 1, 2, &n) != 7 || fail_after_peek != 2) {
        return 5;
    }
    return buf[0] == 17 && buf[3] == 71 ? 0 : 6;
}
