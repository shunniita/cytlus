#include "vendor.h"

#include <limits.h>
#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

/*
 * vendor.o is compiled once per variant and linked with every case, including
 * cases that only define cst_run. Weak fallbacks let those cases link while
 * failing loudly if a boundary export test ever hits the fallback.
 */
#if defined(_MSC_VER)
#define CST_DEFINE_EXPORT_HOOK(T, suffix) \
    extern T cst_export_##suffix(T value); \
    T cst_export_##suffix##_fallback(T value) { (void)value; _Exit(99); } \
    __pragma(comment(linker, "/alternatename:cst_export_" #suffix "=cst_export_" #suffix "_fallback"))
#else
#define CST_DEFINE_EXPORT_HOOK(T, suffix) \
    __attribute__((weak)) T cst_export_##suffix(T value) { (void)value; _Exit(99); }
#endif

#define CST_DEFINE_TYPE_OPS(T, suffix, min_val, max_val) \
    CST_DEFINE_EXPORT_HOOK(T, suffix) \
    T vendor_##suffix##_min(void) { return (T)(min_val); } \
    T vendor_##suffix##_max(void) { return (T)(max_val); } \
    int32_t vendor_##suffix##_is_min(T value) { return value == (T)(min_val) ? 1 : 0; } \
    int32_t vendor_##suffix##_is_max(T value) { return value == (T)(max_val) ? 1 : 0; } \
    T vendor_##suffix##_read(const T *ptr) { return *ptr; } \
    void vendor_##suffix##_write_min(T *out) { *out = (T)(min_val); } \
    void vendor_##suffix##_write_max(T *out) { *out = (T)(max_val); } \
    void vendor_##suffix##_keep(T *out) { (void)out; } \
    int32_t vendor_##suffix##_call_export(void) { \
        T got_min = cst_export_##suffix((T)(min_val)); \
        T got_max = cst_export_##suffix((T)(max_val)); \
        return (got_min == (T)(min_val) && got_max == (T)(max_val)) ? 1 : 0; \
    }

CST_DEFINE_TYPE_OPS(char, char, CHAR_MIN, CHAR_MAX)
CST_DEFINE_TYPE_OPS(signed char, schar, SCHAR_MIN, SCHAR_MAX)
CST_DEFINE_TYPE_OPS(unsigned char, uchar, 0, UCHAR_MAX)
CST_DEFINE_TYPE_OPS(short, short, SHRT_MIN, SHRT_MAX)
CST_DEFINE_TYPE_OPS(unsigned short, ushort, 0, USHRT_MAX)
CST_DEFINE_TYPE_OPS(int, int, INT_MIN, INT_MAX)
CST_DEFINE_TYPE_OPS(unsigned int, uint, 0, UINT_MAX)
CST_DEFINE_TYPE_OPS(long, long, LONG_MIN, LONG_MAX)
CST_DEFINE_TYPE_OPS(unsigned long, ulong, 0, ULONG_MAX)
CST_DEFINE_TYPE_OPS(long long, longlong, LLONG_MIN, LLONG_MAX)
CST_DEFINE_TYPE_OPS(unsigned long long, ulonglong, 0, ULLONG_MAX)
CST_DEFINE_TYPE_OPS(size_t, size_t, 0, SIZE_MAX)

#undef CST_DEFINE_TYPE_OPS
#undef CST_DEFINE_EXPORT_HOOK

int get_value(int *out) {
    *out = 42;
    return 0;
}

void cytlus_trap_handler(void) {
    fputs("CYTLUS_TRAP_HANDLER\n", stdout);
    fflush(stdout);
    _Exit(42);
}

#if defined(_WIN32)
/*
 * Windows UCRT abort() terminates via __fastfail (0xC0000409) by default.
 * Catching SIGABRT turns abort() into the documented exit code 3 without
 * masking other fatal exceptions (e.g. access violations).
 */
static void cst_on_abort(int sig) {
    (void)sig;
    _Exit(3);
}
#endif

int main(void) {
#if defined(_WIN32)
    if (signal(SIGABRT, cst_on_abort) == SIG_ERR) {
        return 98;
    }
#endif
    return (int)cst_run();
}
