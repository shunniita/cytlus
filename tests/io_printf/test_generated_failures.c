#include <stdio.h>
#include <stdlib.h>
#ifdef _WIN32
#include <io.h>
#include <fcntl.h>
#endif

static int fail_write, fail_flush, writes, flushes;

static int checked_flush(FILE *stream) {
    if (stream != stdout) exit(90);
    if (++flushes == fail_flush) return EOF;
    return fflush(stream);
}

#ifdef _WIN32
static int checked_write(int fd, const void *data, unsigned int len) {
    if (++writes == fail_write) return -1;
    return _write(fd, data, len);
}
#define _write checked_write
#else
static size_t checked_write(const void *data, size_t size, size_t count, FILE *stream) {
    if (stream != stdout) exit(91);
    if (++writes == fail_write) return 0;
    return fwrite(data, size, count, stream);
}
#define fwrite checked_write
#endif
#define fflush checked_flush
#include "generated.c"
#undef fflush
#undef fwrite
#undef _write

static volatile i32 observed;
void observe(i32 value) { observed = value; }

int main(int argc, char **argv) {
    static char buffer[4096];
    if (argc != 6) return 92;
    if (setvbuf(stdout, buffer, _IOFBF, sizeof buffer)) return 93;
    fail_write = atoi(argv[2]);
    fail_flush = atoi(argv[3]);
    int status = probe(atoi(argv[1]));
    if (writes != atoi(argv[4]) || flushes != atoi(argv[5])) return 94;
    if (status == 0 && observed != 7) return 95;
    return status;
}
