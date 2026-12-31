#include <string.h>

void note(int64_t value);
int run_case(const char *name);

/* `c_char` は、この試験の対象の環境ではどれも符号付きである。 */
#define ELEMENTS(X) \
    X(i8, int8_t) \
    X(i16, int16_t) \
    X(i32, int32_t) \
    X(i64, int64_t) \
    X(u8, uint8_t) \
    X(u16, uint16_t) \
    X(u32, uint32_t) \
    X(u64, uint64_t) \
    X(c_char, char)
#define INTEGERS(X) \
    X(i8, int8_t) \
    X(i16, int16_t) \
    X(i32, int32_t) \
    X(i64, int64_t) \
    X(u8, uint8_t) \
    X(u16, uint16_t) \
    X(u32, uint32_t) \
    X(u64, uint64_t) \
    X(c_char, char) \
    X(c_schar, signed char) \
    X(c_uchar, unsigned char) \
    X(c_short, short) \
    X(c_ushort, unsigned short) \
    X(c_int, int) \
    X(c_uint, unsigned int) \
    X(c_long, long) \
    X(c_ulong, unsigned long) \
    X(c_longlong, long long) \
    X(c_ulonglong, unsigned long long) \
    X(size_t, size_t)
#define SIGNED(X) \
    X(i8, int8_t) \
    X(i16, int16_t) \
    X(i32, int32_t) \
    X(i64, int64_t) \
    X(c_char, char) \
    X(c_schar, signed char) \
    X(c_short, short) \
    X(c_int, int) \
    X(c_long, long) \
    X(c_longlong, long long)
#define WIDE(X) \
    X(u64, uint64_t) \
    X(c_ulong, unsigned long) \
    X(c_ulonglong, unsigned long long) \
    X(size_t, size_t)

static const int32_t values[4] = {1, 2, 3, 4};

#define ELEMENT(name, type) \
    { \
        type xs[3] = {1, 2, 120}; \
        note(read_##name(xs, 3)); \
        write_##name(3, xs); \
        note(read_##name(xs, 3)); \
    }
#define LENGTH(name, type) \
    note(len_##name(values, (type)3)); \
    note(len_##name(values + 4, (type)0)); \
    note(len_##name(0, (type)0));
/* 書き込む変数は初期化せずに渡す。 */
#define REFERENT(name, type) \
    { \
        type x; \
        set_##name(&x, 9); \
        note((int64_t)x); \
        x = 8; \
        note(get_##name(&x)); \
    }
#define NEGATIVE(type_name, type) \
    if (strcmp(name, "negative-" #type_name) == 0) { note(len_##type_name(values, (type)-1)); return 93; }
#define NULL_POINTER(type_name, type) \
    if (strcmp(name, "null-" #type_name) == 0) { note(len_##type_name(0, (type)1)); return 93; }
/* `unsigned long` が32ビットの環境では i64 を超えないので、NULL で止める。 */
#define HUGE_LENGTH(type_name, type) \
    if (strcmp(name, "huge-" #type_name) == 0) { \
        note(len_##type_name((uintmax_t)(type)-1 > (uintmax_t)INT64_MAX ? values : 0, (type)-1)); \
        return 93; \
    }

int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) {
        ELEMENTS(ELEMENT)
        INTEGERS(LENGTH)
        INTEGERS(REFERENT)
        return 0;
    }
    note(7);
    if (strcmp(name, "bounds") == 0) { note(read_i32(0, 1)); return 93; }
    SIGNED(NEGATIVE)
    INTEGERS(NULL_POINTER)
    WIDE(HUGE_LENGTH)
    return 97;
}
