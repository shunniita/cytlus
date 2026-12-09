#ifndef CYTLUS_CST_VENDOR_H
#define CYTLUS_CST_VENDOR_H

#include <stddef.h>
#include <stdint.h>

#define CST_DECLARE_TYPE_OPS(T, suffix) \
    T vendor_##suffix##_min(void); \
    T vendor_##suffix##_max(void); \
    int32_t vendor_##suffix##_is_min(T value); \
    int32_t vendor_##suffix##_is_max(T value); \
    T vendor_##suffix##_read(const T *ptr); \
    void vendor_##suffix##_write_min(T *out); \
    void vendor_##suffix##_write_max(T *out); \
    void vendor_##suffix##_keep(T *out); \
    int32_t vendor_##suffix##_call_export(void);

CST_DECLARE_TYPE_OPS(char, char)
CST_DECLARE_TYPE_OPS(signed char, schar)
CST_DECLARE_TYPE_OPS(unsigned char, uchar)
CST_DECLARE_TYPE_OPS(short, short)
CST_DECLARE_TYPE_OPS(unsigned short, ushort)
CST_DECLARE_TYPE_OPS(int, int)
CST_DECLARE_TYPE_OPS(unsigned int, uint)
CST_DECLARE_TYPE_OPS(long, long)
CST_DECLARE_TYPE_OPS(unsigned long, ulong)
CST_DECLARE_TYPE_OPS(long long, longlong)
CST_DECLARE_TYPE_OPS(unsigned long long, ulonglong)
CST_DECLARE_TYPE_OPS(size_t, size_t)

#undef CST_DECLARE_TYPE_OPS

int get_value(int *out);

extern int32_t cst_run(void);
void cytlus_trap_handler(void);

#endif
