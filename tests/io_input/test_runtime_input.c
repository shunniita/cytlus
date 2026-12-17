#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <limits.h>
#include <io.h>
#include <fcntl.h>
#endif

#include "input.h"

#define GUARD 0xA5
#define CAP_MAX 4096

static unsigned char area[CAP_MAX + 2];

static void check_untouched(size_t from, size_t to) {
    size_t i;
    for (i = from; i < to; ++i) {
        if (area[i] != GUARD) {
            printf("clobber %u\n", (unsigned)i);
            exit(1);
        }
    }
}

typedef int (*reader)(unsigned char *, size_t, int64_t *);

/* Prints one result and checks that nothing outside the allowed range changed. */
static int step(const char *tag, reader fn, size_t cap) {
    int64_t n = -1;
    int status;
    memset(area, GUARD, sizeof area);
    status = fn(area + 1, cap, &n);
    if (status == 0) {
        int64_t i;
        if (n < 0 || (size_t)n > cap) {
            printf("bad length %d\n", (int)n);
            exit(1);
        }
        printf("%sok %d", tag, (int)n);
        for (i = 0; i < n; ++i) {
            printf(" %02X", area[1 + i]);
        }
        printf("\n");
        check_untouched(0, 1);
        check_untouched(1 + (size_t)n, sizeof area);
    } else {
        printf("%scode %d\n", tag, status);
        if (status == 7 || status == 8) {
            check_untouched(0, 1);
            check_untouched(1 + cap, sizeof area);
        } else {
            check_untouched(0, sizeof area);
        }
    }
    return status;
}

/* Reads until end of input has been reported twice, to show it is remembered. */
static void until_eof(const char *tag, reader fn, size_t cap) {
    int eofs = 0;
    int rounds;
    for (rounds = 0; rounds < 100000; ++rounds) {
        int status = step(tag, fn, cap);
        if (status == 5 && ++eofs == 2) {
            return;
        }
        if (status == 7) {
            return;
        }
    }
    printf("too many rounds\n");
    exit(1);
}

int main(int argc, char **argv) {
    const char *mode = argc > 1 ? argv[1] : "";
    size_t cap = argc > 2 ? (size_t)strtoul(argv[2], NULL, 10) : 0;
    if (cap > CAP_MAX) {
        return 2;
    }
#ifdef CYTLUS_IO_READ
    if (strcmp(mode, "bytes") == 0) {
        until_eof("", cytlus_io_read, cap);
        return 0;
    }
#endif
#ifdef CYTLUS_IO_READ_LINE
    if (strcmp(mode, "lines") == 0) {
        until_eof("", cytlus_io_read_line, cap);
        return 0;
    }
#endif
#if defined(CYTLUS_IO_READ) && defined(CYTLUS_IO_READ_LINE)
    if (strcmp(mode, "mixed") == 0) {
        int eofs = 0;
        int rounds;
        for (rounds = 0; rounds < 1000 && eofs < 2; ++rounds) {
            int status = rounds % 2 == 0 ? step("B ", cytlus_io_read, cap) : step("L ", cytlus_io_read_line, cap);
            if (status == 5) {
                ++eofs;
            }
        }
        return 0;
    }
    if (strcmp(mode, "empty") == 0) {
        int64_t n = -1;
        printf("null %d %d\n", cytlus_io_read(NULL, 0, &n), cytlus_io_read_line(NULL, 0, &n));
        step("B ", cytlus_io_read, 0);
        step("L ", cytlus_io_read_line, 0);
        until_eof("L ", cytlus_io_read_line, cap);
        return 0;
    }
#endif
    return 2;
}
