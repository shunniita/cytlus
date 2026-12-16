/* Public CLI-generated float output with raw IEEE input and observable failures. */
#ifdef _MSC_VER
#define _CRT_SECURE_NO_WARNINGS
#endif
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#ifdef _WIN32
#include <io.h>
#include <fcntl.h>
#endif

static FILE *selected;
static int fault, writes, flushes, wrong_stream, evaluation;

static int checked_flush(FILE *stream) {
    if (stream != selected) wrong_stream = 1;
    ++flushes;
    if (fault == 2 && flushes == 1) return EOF;
    return fflush(stream);
}

static int fail_write(void) {
    ++writes;
    return (fault == 1 && writes == 1) || (fault == 3 && writes == 2);
}

#ifdef _WIN32
static int checked_write(int fd, const void *data, unsigned int len) {
    if (fail_write()) return -1;
    return _write(fd, data, len);
}
#define _write checked_write
#else
static size_t checked_write(const void *data, size_t size, size_t count, FILE *stream) {
    if (stream != selected) wrong_stream = 1;
    if (fail_write()) return 0;
    return fwrite(data, size, count, stream);
}
#define fwrite checked_write
#endif
#define fflush checked_flush
#include "generated.c"
#undef fflush
#undef fwrite
#undef _write

void evaluated(i32 event) {
    evaluation = evaluation * 10 + event;
}

static int emit(int width, uint64_t bits, int stream, int mode) {
    if (width == 32) {
        union { uint32_t bits; float value; } value;
        value.bits = (uint32_t)bits;
        return stream ? emit32Err(value.value, mode) : emit32Out(value.value, mode);
    }
    {
        union { uint64_t bits; double value; } value;
        value.bits = bits;
        return stream ? emit64Err(value.value, mode) : emit64Out(value.value, mode);
    }
}

static int counters_ok(int mode) {
    int lines = mode != 0 && mode != 5;
    int want_writes = lines ? 2 : 1;
    int want_flushes = want_writes;
    int want_evaluation = mode == 0 || mode == 1 || mode == 5 ? 1 : 12;
    if (fault == 1) {
        want_writes = 1;
#ifdef _WIN32
        want_flushes = 1;
#else
        want_flushes = 0;
#endif
    } else if (fault == 2) {
#ifdef _WIN32
        want_writes = 0;
#else
        want_writes = 1;
#endif
        want_flushes = 1;
    } else if (fault == 3) {
        want_writes = 2;
#ifdef _WIN32
        want_flushes = 2;
#else
        want_flushes = 1;
#endif
    }
    return !wrong_stream && writes == want_writes && flushes == want_flushes
        && evaluation == want_evaluation;
}

int main(int argc, char **argv) {
    int width, scan, status = 0;
    unsigned long rows = 0, expected_rows;
    char raw[17];
    if (argc != 5) return 90;
    int stream = atoi(argv[1]);
    int mode = atoi(argv[2]);
    fault = atoi(argv[3]);
    expected_rows = strtoul(argv[4], NULL, 10);
    if (stream < 0 || stream > 1 || mode < 0 || mode > 8 || fault < 0 || fault > 3) return 91;
    selected = stream ? stderr : stdout;
#ifdef _WIN32
    if (_setmode(_fileno(stdin), _O_BINARY) == -1) return 92;
#endif
    while ((scan = scanf("%d %16s", &width, raw)) == 2) {
        char *end;
        uint64_t bits = (uint64_t)strtoull(raw, &end, 16);
        if (*end || (width != 32 && width != 64) || (width == 32 && bits > UINT32_MAX)) return 93;
        writes = flushes = wrong_stream = evaluation = 0;
        status = emit(width, bits, stream, mode);
        if (status != (fault == 2 ? 3 : (fault ? 2 : 0)) || !counters_ok(mode)) return 94;
        ++rows;
    }
    if (scan != EOF || ferror(stdin) || rows != expected_rows || rows == 0) return 95;
    return status;
}
