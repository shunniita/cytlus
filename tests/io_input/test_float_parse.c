#include <time.h>
#include <locale.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

#ifndef FLOAT_DRIVER_FAULT
#define FLOAT_DRIVER_FAULT 0
#endif

#ifdef FLOAT_DRIVER_PERFORMANCE
#define CYTLUS_IO_PARSE_FLOAT
#include "normalize_runtime.h"
#elif defined(FLOAT_DRIVER_REAL)
#define CYTLUS_IO_PARSE_FLOAT
#ifndef FLOAT_DRIVER_ONLY_F64
#define CYTLUS_IO_PARSE_F32
#endif
#ifndef FLOAT_DRIVER_ONLY_F32
#define CYTLUS_IO_PARSE_F64
#endif
#include "normalize_runtime.h"
static int mock_parse(const unsigned char *ptr, size_t len, int wide, unsigned char *out) {
    if (wide) {
#ifndef FLOAT_DRIVER_ONLY_F32
        return cytlus_io_parse_f64(ptr, len, (double *)(void *)out);
#else
        return 1;
#endif
    }
#ifndef FLOAT_DRIVER_ONLY_F64
    return cytlus_io_parse_f32(ptr, len, (float *)(void *)out);
#else
    return 1;
#endif
}

#else
/* This is deliberately a fixed mock, not a decimal parser. Replace this
   adapter only when the production conversion is introduced in task 2.3. */
#if !defined(FLOAT_DRIVER_NORMALIZE) && !defined(FLOAT_DRIVER_MIDPOINT)
static int mock_parse(const unsigned char *ptr, size_t len, int wide,
                      unsigned char *out) {
    uint64_t bits;
    int status = 1;
    if (len == 1 && ptr[0] == '1') {
        bits = wide ? UINT64_C(0x3ff0000000000000) : UINT64_C(0x3f800000);
        status = 0;
    } else if (len == 1 && ptr[0] == 'N') {
        bits = wide ? UINT64_C(0x7ff8000000000000) : UINT64_C(0x7fc00000);
        status = 0;
    } else if (len == 2 && ptr[0] == '-' && ptr[1] == '0') {
        bits = wide ? UINT64_C(0x8000000000000000) : UINT64_C(0x80000000);
        status = 0;
    } else if (len == 1 && ptr[0] == 'R') {
        status = 2;
    }
    if (status == 0) {
        if (wide) {
            double value;
            memcpy(&value, &bits, sizeof value);
            memcpy(out, &value, sizeof value);
        } else {
            uint32_t narrow = (uint32_t)bits;
            float value;
            memcpy(&value, &narrow, sizeof value);
            memcpy(out, &value, sizeof value);
        }
    }
    return status;
}

#endif

#endif

#ifndef FLOAT_DRIVER_MIDPOINT
static int size_arg(const char *text, size_t *out) {
    size_t value = 0;
    if (*text == '\0') return 0;
    while (*text != '\0') {
        unsigned digit = (unsigned)(*text++ - '0');
        if (digit > 9 || value > (SIZE_MAX - digit) / 10) return 0;
        value = value * 10 + digit;
    }
    *out = value;
    return 1;
}

#endif


#ifdef FLOAT_DRIVER_PERFORMANCE
/* Volatile indirect calls prevent invariant-input conversion hoisting at O2. */
static int (* volatile performance_parse)(const unsigned char *, size_t, int,
                                         uint64_t *) = cytlus_io_parse_float;

#ifndef FLOAT_DRIVER_COUNTERS
static int performance_batch(const unsigned char *raw, size_t length, int wide,
                             int expected_status, uint64_t expected, int timed) {
    clock_t start = clock();
    size_t count = 0;
    double elapsed;
    do {
        uint64_t bits = 0;
        int status = performance_parse(raw, length, wide, &bits);
        if (status != expected_status || (status == 0 && bits != expected)) return 9;
        ++count;
        elapsed = (double)(clock() - start) / CLOCKS_PER_SEC;
    } while (elapsed < 0.100);
    if (timed) printf("sample %.9f %llu %.9f\n", elapsed,
                      (unsigned long long)count, elapsed / (double)count);
    return 0;
}

#endif

static int performance_main(int argc, char **argv) {
    unsigned char *raw;
    size_t length;
    unsigned long long expected;
    int wide, status, result = 0;
#ifndef FLOAT_DRIVER_COUNTERS
    int i;
#endif
    if (argc != 5 || !size_arg(argv[2], &length) ||
        sscanf(argv[3], "%llx", &expected) != 1) return 2;
    wide = strcmp(argv[1], "f64") == 0;
    status = atoi(argv[4]);
#ifdef _WIN32
    if (_setmode(_fileno(stdin), _O_BINARY) == -1) return 3;
#endif
    raw = malloc(length + 1);
    if (!raw) return 3;
    if (fread(raw, 1, length, stdin) != length) { free(raw); return 2; }
#ifdef FLOAT_DRIVER_COUNTERS
    {
        uint64_t bits = 0;
        result = performance_parse(raw, length, wide, &bits);
        if (result != status || (result == 0 && bits != (uint64_t)expected)) {
            free(raw); return 9;
        }
        printf("counts %u %u %u %u\n", perf_steps, perf_changes,
               perf_builds, perf_repeats);
        result = 0;
    }
#else
    result = performance_batch(raw, length, wide, status, (uint64_t)expected, 0);
    for (i = 0; i < 5 && result == 0; ++i)
        result = performance_batch(raw, length, wide, status, (uint64_t)expected, 1);
#endif
    free(raw);
    return result;
}
int main(int argc, char **argv) { return performance_main(argc, argv); }
#elif defined(FLOAT_DRIVER_MIDPOINT)
#define CYTLUS_IO_PARSE_FLOAT
#include "normalize_runtime.h"
int main(void) {
    cytlus_io_parse_float_cache cache = {{0}, 0, 0, 0};
    cytlus_io_parse_float_midpoint_value value;
    unsigned long long bits;
    int wide;
    cytlus_io_parse_float_normalized normalized;
    if (cytlus_io_parse_float_normalize((const unsigned char *)"1", 1, 0, &normalized)) return 8;
    /* Deliberately alter the cache: same t must reuse it, changed t rebuild it. */
    cytlus_io_parse_float_midpoint(0, 0, &cache, &value);
    cache.power[0] = 7;
    cytlus_io_parse_float_midpoint(0, 0, &cache, &value);
    if (value.digits[value.length - 1] != 7) return 5;
    cytlus_io_parse_float_midpoint(UINT64_C(0x00800000), 0, &cache, &value);
    if (cache.power[0] != 7) return 6;
    cytlus_io_parse_float_midpoint(UINT64_C(0x01000000), 0, &cache, &value);
    if (cache.power[0] == 7) return 7;
    while (scanf("%d %llx", &wide, &bits) == 2) {
        size_t i;
        cytlus_io_parse_float_midpoint((uint64_t)bits, wide, &cache, &value);
        printf("%d ", value.exponent);
        for (i = 0; i < value.length; ++i) putchar('0' + value.digits[i]);
        putchar('\n');
    }
    return 0;
}
#elif defined(FLOAT_DRIVER_NORMALIZE)
#define CYTLUS_IO_PARSE_FLOAT
#include "normalize_runtime.h"
int main(int argc, char **argv) {
    unsigned char *raw, *saved;
    size_t allocation, offset, length, i;
    cytlus_io_parse_float_normalized value;
    int status;
#ifdef _WIN32
    if (_setmode(_fileno(stdin), _O_BINARY) == -1) return 3;
#endif
    if (argc != 5 || !size_arg(argv[2], &allocation) ||
        !size_arg(argv[3], &offset) || !size_arg(argv[4], &length) ||
        offset > allocation || length > allocation - offset) return 2;
    raw = malloc(allocation + 1);
    saved = malloc(allocation + 1);
    if (!raw || !saved) return 3;
    if (fread(raw, 1, allocation, stdin) != allocation) return 2;
    memcpy(saved, raw, allocation);
    status = cytlus_io_parse_float_normalize(raw + offset, length,
                                            strcmp(argv[1], "f64") == 0, &value);
    if (memcmp(raw, saved, allocation)) return 4;
    printf("%d", status);
    if (status == 0) {
        printf(" %d %d %d %d ", value.kind, value.negative,
               value.exponent, value.tail_nonzero);
        for (i = 0; i < 800; ++i) putchar('0' + value.digits[i]);
    }
    putchar('\n');
    free(saved);
    free(raw);
    return 0;
}
#else
int main(int argc, char **argv) {
    size_t allocation, offset, length, width;
    unsigned char *buffer, *snapshot;
    struct {
        uint64_t prefix;
        union { double wide; float narrow; } value;
        unsigned char suffix[8];
    } output_storage;
#define output (*(unsigned char (*)[sizeof output_storage])(void *)&output_storage)
    unsigned char saved[sizeof output_storage];
    uint64_t bits = 0;
    int status, wide, intact, guards, unchanged;
    #ifdef _WIN32
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 ||
        _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    #endif
#ifdef FLOAT_DRIVER_LOCALE
    if (argc != 7) return 2;
    if (setlocale(LC_NUMERIC, argv[5]) == NULL) {
        fprintf(stderr, "locale unavailable: %s\n", argv[5]);
        return 10;
    }
    if (strcmp(localeconv()->decimal_point, argv[6]) != 0) {
        fprintf(stderr, "unexpected decimal point: %s\n", localeconv()->decimal_point);
        return 11;
    }
    argc = 5;
#endif
    if (argc != 5 || (strcmp(argv[1], "f32") && strcmp(argv[1], "f64")))
        return 2;
    if (!size_arg(argv[2], &allocation) || !size_arg(argv[3], &offset) ||
        !size_arg(argv[4], &length) || offset > allocation ||
        length > allocation - offset || allocation > SIZE_MAX - 2)
        return 2;
    wide = strcmp(argv[1], "f64") == 0;
    width = wide ? 8 : 4;
    if (sizeof(float) != 4 || sizeof(double) != 8 ||
        (unsigned char *)&output_storage.value - output != 8 || sizeof output != 24) return 3;
    buffer = malloc(allocation + 2);
    snapshot = malloc(allocation + 2);
    if (buffer == NULL || snapshot == NULL) {
        free(buffer);
        free(snapshot);
        return 3;
    }
    buffer[0] = 0xa5;
    buffer[allocation + 1] = 0x5a;
    if (fread(buffer + 1, 1, allocation, stdin) != allocation ||
        fgetc(stdin) != EOF) {
        free(buffer);
        free(snapshot);
        return 2;
    }
    memcpy(snapshot, buffer, allocation + 2);
    memset(output, 0x69, sizeof output);
    memcpy(saved, output, sizeof output);
    /* Non-NUL suffix and varied out-of-range bytes expose whole-buffer reads. */
    status = mock_parse(buffer + 1 + offset,
                        FLOAT_DRIVER_FAULT == 1 ? allocation : length,
                        wide, output + 8);
    if (FLOAT_DRIVER_FAULT == 2) buffer[1] ^= 1;
    if (FLOAT_DRIVER_FAULT == 3) buffer[0] ^= 1;
    if (FLOAT_DRIVER_FAULT == 4 && status != 0) output[8] ^= 1;
    if (FLOAT_DRIVER_FAULT == 5) output[8 + width] ^= 1;
    intact = memcmp(buffer, snapshot, allocation + 2) == 0;
    guards = memcmp(output, saved, 8) == 0 &&
             memcmp(output + 8 + width, saved + 8 + width, 16 - width) == 0;
    unchanged = status == 0 || memcmp(output + 8, saved + 8, width) == 0;
    if (status == 0) {
        if (wide) memcpy(&bits, output + 8, 8);
        else {
            uint32_t narrow;
            memcpy(&narrow, output + 8, 4);
            bits = narrow;
        }
    }
    if (FLOAT_DRIVER_FAULT != 6) {
        printf("%d ", status);
        if (status == 0) printf(wide ? "%016llx" : "%08llx", (unsigned long long)bits);
        else printf("-");
        printf(" %d %d %d\n", intact, guards, unchanged);
    }
    if (FLOAT_DRIVER_FAULT == 7) printf("unexpected output\n");
    if (FLOAT_DRIVER_FAULT == 8) fprintf(stderr, "unexpected error\n");
    free(buffer);
    free(snapshot);
    return 0;
}

#endif
