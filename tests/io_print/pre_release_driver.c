#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <io.h>
#include <fcntl.h>
#endif

/* Only calls in the generated translation unit consume these countdowns. */
static int write_at;
static int flush_at;

static int test_flush(FILE *stream) {
    if (flush_at > 0 && --flush_at == 0) return EOF;
    return fflush(stream);
}

#ifdef _WIN32
static int test_write(int fd, const void *data, unsigned int size) {
    if (write_at > 0 && --write_at == 0) return -1;
    return _write(fd, data, size);
}
#define _write test_write
#else
static size_t test_write(const void *data, size_t size, size_t count, FILE *stream) {
    if (write_at > 0 && --write_at == 0) return 0;
    return fwrite(data, size, count, stream);
}
#define fwrite test_write
#endif
#define fflush test_flush
#include "generated.c"
#undef fflush
#undef fwrite
#undef _write

static int marker(const char *text) {
    return fprintf(stdout, "%s\n", text) < 0 || fprintf(stderr, "%s\n", text) < 0;
}

int main(int argc, char **argv) {
    if (argc != 5) return 90;
    int mixed = strcmp(argv[4], "plain") != 0;
#ifdef _WIN32
    int mode = strcmp(argv[4], "binary") == 0 ? _O_BINARY : _O_TEXT;
    if (_setmode(_fileno(stdout), mode) == -1 ||
        _setmode(_fileno(stderr), mode) == -1) return 91;
#endif
    if (mixed && marker("pre")) return 92;
    write_at = atoi(argv[2]);
    flush_at = atoi(argv[3]);
    static const struct { const char *name; i32 (*call)(void); } cases[] = {
        {"integerOut", integerOut}, {"integerErr", integerErr},
        {"nativeOut", nativeOut}, {"nativeErr", nativeErr},
        {"fixedOut", fixedOut}, {"fixedErr", fixedErr},
        {"invalidBytes", invalidBytes}, {"brokenPrint", brokenPrint},
        {"lineOut", lineOut}, {"lineErr", lineErr},
        {"flushOut", flushOut}, {"flushErr", flushErr}
    };
    for (size_t i = 0; i < sizeof cases / sizeof cases[0]; ++i) {
        if (strcmp(argv[1], cases[i].name) != 0) continue;
        int result = cases[i].call();
        if (write_at || flush_at) return 93;
        if (mixed && marker("post")) return 94;
        return result;
    }
    return 95;
}
