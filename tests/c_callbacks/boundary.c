#include "boundary.h"
#include <inttypes.h>
#include <limits.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CBC_INTEGER(T, name, low, high) \
    int32_t cbc_##name(T (*callback)(T)) { \
        return callback((T)0) == (T)1 && callback((T)(low)) == (T)(low) && \
               callback((T)(high)) == (T)(high); \
    }
CBC_INTEGER(int8_t, i8, INT8_MIN, INT8_MAX)
CBC_INTEGER(int16_t, i16, INT16_MIN, INT16_MAX)
CBC_INTEGER(int32_t, i32, INT32_MIN, INT32_MAX)
CBC_INTEGER(int64_t, i64, INT64_MIN, INT64_MAX)
CBC_INTEGER(uint8_t, u8, 1, UINT8_MAX)
CBC_INTEGER(uint16_t, u16, 1, UINT16_MAX)
CBC_INTEGER(uint32_t, u32, 1, UINT32_MAX)
CBC_INTEGER(uint64_t, u64, 1, UINT64_MAX)
CBC_INTEGER(char, char, CHAR_MIN == 0 ? 1 : CHAR_MIN, CHAR_MAX)
CBC_INTEGER(signed char, schar, SCHAR_MIN, SCHAR_MAX)
CBC_INTEGER(unsigned char, uchar, 1, UCHAR_MAX)
CBC_INTEGER(short, short, SHRT_MIN, SHRT_MAX)
CBC_INTEGER(unsigned short, ushort, 1, USHRT_MAX)
CBC_INTEGER(int, int, INT_MIN, INT_MAX)
CBC_INTEGER(unsigned int, uint, 1, UINT_MAX)
CBC_INTEGER(long, long, LONG_MIN, LONG_MAX)
CBC_INTEGER(unsigned long, ulong, 1, ULONG_MAX)
CBC_INTEGER(long long, longlong, LLONG_MIN, LLONG_MAX)
CBC_INTEGER(unsigned long long, ulonglong, 1, ULLONG_MAX)
CBC_INTEGER(size_t, size, 1, SIZE_MAX)
#undef CBC_INTEGER

int32_t cbc_bool(bool (*callback)(bool)) { return callback(false) && !callback(true); }
int32_t cbc_f32(float (*callback)(float)) { return callback(1.25f) == -2.5f && callback(-3.5f) == 7.0f; }
int32_t cbc_f64(double (*callback)(double)) { return callback(1.25) == -2.5 && callback(-3.5) == 7.0; }

struct CbcInner { uint8_t tag; int32_t value; };
struct CbcPacket { bool flag; struct CbcInner inner; int64_t tail; double ratio; };
int32_t cbc_packet(struct CbcPacket (*callback)(struct CbcPacket)) {
    struct CbcPacket input = {false, {231, -17}, INT64_C(4294967303), 1.25};
    struct CbcPacket result = callback(input);
    return result.flag && result.inner.tag == 232 && result.inner.value == -51 &&
           result.tail == INT64_C(4294967312) && result.ratio == -2.5 &&
           !input.flag && input.inner.tag == 231 && input.inner.value == -17 &&
           input.tail == INT64_C(4294967303) && input.ratio == 1.25;
}

static int32_t unit_calls;
void cbc_unit(void (*callback)(void)) { callback(); callback(); }
void cbc_unit_mark(void) { ++unit_calls; }
int32_t cbc_unit_calls(void) { return unit_calls; }
int32_t cbc_identity(int32_t (*callback)(int32_t)) {
    static int32_t (*saved)(int32_t);
    if (saved != NULL && saved != callback) { return 0; }
    saved = callback;
    return saved(7) == 24 && saved(-4) == -9;
}

int32_t cbc_mark(int32_t value) {
    printf("mark %" PRId32 "\n", value);
    fflush(stdout);
    return value;
}

static void cbc_visit(int32_t first, int32_t (*callback)(int32_t, void *, bool),
                      void *data, const unsigned char *bytes, size_t length,
                      const char *text, int32_t last) {
    puts("C call");
    fflush(stdout);
    if (first != 1 || last != 4 || data == NULL || bytes == NULL || length != 3 ||
        bytes[0] != 12 || bytes[1] != 13 || bytes[2] != 14 || strcmp(text, "Cytlus") != 0) { exit(91); }
    if (callback(2, data, false) != 12 || callback(3, data, true) != 123) { exit(92); }
}

void cbc_state(int32_t first, int32_t (*callback)(int32_t, void *, bool),
               void *data, const unsigned char *bytes, size_t length,
               const char *text, int32_t last) {
    cbc_visit(first, callback, data, bytes, length, text, last);
}

struct cbc_handle { int32_t value; };
struct cbc_handle *cbc_find(int32_t first, int32_t (*callback)(int32_t, void *, bool),
                            void *data, const unsigned char *bytes, size_t length,
                            const char *text, int32_t last) {
    static struct cbc_handle result = {73};
    cbc_visit(first, callback, data, bytes, length, text, last);
    return first == 1 && last == 4 && unit_calls == 0 ? &result : NULL;
}
int32_t cbc_handle_value(const struct cbc_handle *handle) { return handle->value; }
void cbc_dispose(struct cbc_handle *handle) { (void)handle; }

void cbc_watch(int32_t first, void (*callback)(void), const unsigned char *bytes,
               int8_t length, const char *text, int32_t last) {
    (void)first; (void)callback; (void)bytes; (void)length; (void)text; (void)last;
    puts("FORBIDDEN C call");
    fflush(stdout);
    exit(93);
}

#if defined(_WIN32)
static void cbc_abort(int number) { (void)number; _Exit(3); }
#endif
void cbc_prepare_abort(void) {
#if defined(_WIN32)
    /* UCRTのfast-failを避け、実際のabortを終了3として観測する */
    if (signal(SIGABRT, cbc_abort) == SIG_ERR) { exit(98); }
#endif
}
