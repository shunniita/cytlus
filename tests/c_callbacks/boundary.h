#ifndef CYTLUS_CALLBACK_BOUNDARY_H
#define CYTLUS_CALLBACK_BOUNDARY_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define CBC_SCALAR(T, name) int32_t cbc_##name(T (*callback)(T));
CBC_SCALAR(int8_t, i8)
CBC_SCALAR(int16_t, i16)
CBC_SCALAR(int32_t, i32)
CBC_SCALAR(int64_t, i64)
CBC_SCALAR(uint8_t, u8)
CBC_SCALAR(uint16_t, u16)
CBC_SCALAR(uint32_t, u32)
CBC_SCALAR(uint64_t, u64)
CBC_SCALAR(char, char)
CBC_SCALAR(signed char, schar)
CBC_SCALAR(unsigned char, uchar)
CBC_SCALAR(short, short)
CBC_SCALAR(unsigned short, ushort)
CBC_SCALAR(int, int)
CBC_SCALAR(unsigned int, uint)
CBC_SCALAR(long, long)
CBC_SCALAR(unsigned long, ulong)
CBC_SCALAR(long long, longlong)
CBC_SCALAR(unsigned long long, ulonglong)
CBC_SCALAR(size_t, size)
CBC_SCALAR(bool, bool)
CBC_SCALAR(float, f32)
CBC_SCALAR(double, f64)
#undef CBC_SCALAR

struct CbcPacket;
int32_t cbc_packet(struct CbcPacket (*callback)(struct CbcPacket));
void cbc_unit(void (*callback)(void));
int32_t cbc_identity(int32_t (*callback)(int32_t));
int32_t cbc_unit_calls(void);
int32_t cbc_mark(int32_t value);
void cbc_unit_mark(void);
void cbc_state(int32_t first, int32_t (*callback)(int32_t, void *, bool),
               void *data, const unsigned char *bytes, size_t length,
               const char *text, int32_t last);
struct cbc_handle;
struct cbc_handle *cbc_find(int32_t first, int32_t (*callback)(int32_t, void *, bool),
                            void *data, const unsigned char *bytes, size_t length,
                            const char *text, int32_t last);
int32_t cbc_handle_value(const struct cbc_handle *handle);
void cbc_dispose(struct cbc_handle *handle);
void cbc_watch(int32_t first, void (*callback)(void), const unsigned char *bytes,
               int8_t length, const char *text, int32_t last);
void cbc_prepare_abort(void);
#endif
