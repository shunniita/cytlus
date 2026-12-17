#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(expr) do { if (!(expr)) { \
    fprintf(stderr, "line %d: %s\n", __LINE__, #expr); exit(1); \
} } while (0)

#ifdef CYTLUS_IO_TEST_MOCK
static struct {
    size_t calls, sizes[5], total, fail_at;
    int error;
    unsigned char bytes[2048];
} mock;

static int cytlus_io_write_bytes(int stream, const unsigned char *ptr, size_t n) {
    CHECK(stream == 0);
    CHECK(mock.calls < 5 && n <= 512 && n <= sizeof mock.bytes - mock.total);
    mock.sizes[mock.calls++] = n;
    for (size_t i = 0; i < n; ++i) mock.bytes[mock.total++] = ptr[i];
    return mock.calls == mock.fail_at ? mock.error : 0;
}
#endif

#include "sink.h"

#ifdef CYTLUS_IO_FORMAT_PUT
static void put_bytes(cytlus_io_fmt_sink *sink, size_t n) {
    unsigned char bytes[2048];
    CHECK(n <= sizeof bytes);
    for (size_t i = 0; i < n; ++i) bytes[i] = (unsigned char)(i % 251);
    cytlus_io_fmt_put(sink, bytes, n);
}
#endif

#ifdef CYTLUS_IO_FORMAT_PAD
static void pad_bytes(cytlus_io_fmt_sink *sink, size_t n) {
    cytlus_io_fmt_pad(sink, 0xa5, n);
}
#endif

#if defined(CYTLUS_IO_FORMAT_PUT) || defined(CYTLUS_IO_FORMAT_PAD)
typedef void (*append_fn)(cytlus_io_fmt_sink *, size_t);

static void check_memory(append_fn append, int pad) {
    unsigned char buf[5] = {1, 2, 3, 4, 5};
    cytlus_io_fmt_sink sink = {0};
    sink.len = SIZE_MAX - 2;
    append(&sink, 2);
    CHECK(sink.status == 0 && sink.len == SIZE_MAX);
    append(&sink, 1);
    CHECK(sink.status == 4 && sink.len == SIZE_MAX);

    sink = (cytlus_io_fmt_sink){0};
    sink.buf = buf;
    sink.len = 1;
    append(&sink, 3);
    CHECK(sink.status == 0 && sink.len == 4 && buf[0] == 1 && buf[4] == 5);
    for (size_t i = 0; i < 3; ++i) CHECK(buf[i + 1] == (pad ? 0xa5 : i));

    sink.len = SIZE_MAX - 1;
    append(&sink, 2);
    CHECK(sink.status == 4 && sink.len == SIZE_MAX - 1);
    sink.len = 0;
    append(&sink, 1);
    CHECK(sink.status == 4 && sink.len == 0 && buf[0] == 1);
}

#ifdef CYTLUS_IO_FORMAT_STREAM
static void check_stream(append_fn append, int pad, size_t n) {
    cytlus_io_fmt_sink sink = {0};
    sink.drain = cytlus_io_fmt_drain;
    sink.len = SIZE_MAX;
    mock.calls = mock.total = mock.fail_at = 0;
    append(&sink, n);
    CHECK(sink.status == 0 && sink.len == SIZE_MAX && sink.used == n % 512);
    CHECK(mock.calls == n / 512);
    CHECK(sink.drain(&sink) == 0 && sink.used == 0);
    CHECK(mock.calls == n / 512 + 1 && mock.total == n);
    for (size_t i = 0; i < n / 512; ++i) CHECK(mock.sizes[i] == 512);
    CHECK(mock.sizes[n / 512] == n % 512);
    for (size_t i = 0; i < n; ++i) CHECK(mock.bytes[i] == (pad ? 0xa5 : (unsigned char)(i % 251)));
}

static void check_failure(append_fn append, int error) {
    cytlus_io_fmt_sink sink = {0};
    sink.drain = cytlus_io_fmt_drain;
    mock.calls = mock.total = 0;
    mock.fail_at = 2;
    mock.error = error;
    append(&sink, 1700);
    CHECK(sink.status == error && mock.calls == 2 && mock.total == 1024);
    size_t used = sink.used;
    mock.fail_at = 3;
    mock.error = error == 2 ? 3 : 2;
#ifdef CYTLUS_IO_FORMAT_PUT
    put_bytes(&sink, 513);
#endif
#ifdef CYTLUS_IO_FORMAT_PAD
    pad_bytes(&sink, 513);
#endif
    CHECK(sink.drain(&sink) == error);
    CHECK(sink.status == error && sink.used == used && mock.calls == 2);
}
#endif

static void check_append(append_fn append, int pad) {
    check_memory(append, pad);
#ifdef CYTLUS_IO_FORMAT_STREAM
    const size_t lengths[] = {0, 511, 512, 513, 1700};
    for (size_t i = 0; i < sizeof lengths / sizeof lengths[0]; ++i) {
        check_stream(append, pad, lengths[i]);
    }
    check_failure(append, 2);
    check_failure(append, 3);
#endif
}
#endif

/* A compile-time check: a constant runtime condition trips MSVC C4127 under /W4 /WX. */
typedef char chunk_is_512[sizeof ((cytlus_io_fmt_sink *)0)->chunk == 512 ? 1 : -1];

int main(void) {
    cytlus_io_fmt_sink sink = {0};
    (void)sink;
#ifdef CYTLUS_IO_FORMAT_PUT
    cytlus_io_fmt_put(NULL, NULL, 0);
    check_append(put_bytes, 0);
#endif
#ifdef CYTLUS_IO_FORMAT_PAD
    cytlus_io_fmt_pad(NULL, 0, 0);
    check_append(pad_bytes, 1);
#endif
#ifdef CYTLUS_IO_FORMAT_STREAM
    sink.drain = cytlus_io_fmt_drain;
    mock.calls = mock.total = 0;
#if defined(CYTLUS_IO_FORMAT_PUT) && defined(CYTLUS_IO_FORMAT_PAD)
    mock.fail_at = 0;
    put_bytes(&sink, 511);
    pad_bytes(&sink, 2);
    put_bytes(&sink, 3);
    CHECK(sink.drain(&sink) == 0 && mock.calls == 2);
    CHECK(mock.sizes[0] == 512 && mock.sizes[1] == 4);
    CHECK(mock.bytes[510] == 8 && mock.bytes[511] == 0xa5 && mock.bytes[512] == 0xa5);
    CHECK(mock.bytes[513] == 0 && mock.bytes[514] == 1 && mock.bytes[515] == 2);
    mock.calls = mock.total = 0;
#endif
    mock.fail_at = 1;
    mock.error = 3;
    CHECK(sink.drain(&sink) == 3 && sink.status == 3);
    CHECK(sink.drain(&sink) == 3 && mock.calls == 1 && mock.sizes[0] == 0);
#endif
    return 0;
}
