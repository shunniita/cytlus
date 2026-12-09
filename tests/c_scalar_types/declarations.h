#ifndef CYTLUS_CST_DECLARATIONS_H
#define CYTLUS_CST_DECLARATIONS_H

/*
 * Independently written C declarations force-included into generated C so
 * that signature mismatches (e.g. int vs long even on LLP64) fail compilation.
 */
#include <stddef.h>
#include <stdint.h>

int32_t cst_run(void);

char vendor_char_min(void);
char vendor_char_max(void);
int32_t vendor_char_is_min(char value);
int32_t vendor_char_is_max(char value);
char vendor_char_read(const char *ptr);
void vendor_char_write_min(char *out);
void vendor_char_write_max(char *out);
void vendor_char_keep(char *out);
int32_t vendor_char_call_export(void);
char cst_export_char(char value);

signed char vendor_schar_min(void);
signed char vendor_schar_max(void);
int32_t vendor_schar_is_min(signed char value);
int32_t vendor_schar_is_max(signed char value);
signed char vendor_schar_read(const signed char *ptr);
void vendor_schar_write_min(signed char *out);
void vendor_schar_write_max(signed char *out);
void vendor_schar_keep(signed char *out);
int32_t vendor_schar_call_export(void);
signed char cst_export_schar(signed char value);

unsigned char vendor_uchar_min(void);
unsigned char vendor_uchar_max(void);
int32_t vendor_uchar_is_min(unsigned char value);
int32_t vendor_uchar_is_max(unsigned char value);
unsigned char vendor_uchar_read(const unsigned char *ptr);
void vendor_uchar_write_min(unsigned char *out);
void vendor_uchar_write_max(unsigned char *out);
void vendor_uchar_keep(unsigned char *out);
int32_t vendor_uchar_call_export(void);
unsigned char cst_export_uchar(unsigned char value);

short vendor_short_min(void);
short vendor_short_max(void);
int32_t vendor_short_is_min(short value);
int32_t vendor_short_is_max(short value);
short vendor_short_read(const short *ptr);
void vendor_short_write_min(short *out);
void vendor_short_write_max(short *out);
void vendor_short_keep(short *out);
int32_t vendor_short_call_export(void);
short cst_export_short(short value);

unsigned short vendor_ushort_min(void);
unsigned short vendor_ushort_max(void);
int32_t vendor_ushort_is_min(unsigned short value);
int32_t vendor_ushort_is_max(unsigned short value);
unsigned short vendor_ushort_read(const unsigned short *ptr);
void vendor_ushort_write_min(unsigned short *out);
void vendor_ushort_write_max(unsigned short *out);
void vendor_ushort_keep(unsigned short *out);
int32_t vendor_ushort_call_export(void);
unsigned short cst_export_ushort(unsigned short value);

int vendor_int_min(void);
int vendor_int_max(void);
int32_t vendor_int_is_min(int value);
int32_t vendor_int_is_max(int value);
int vendor_int_read(const int *ptr);
void vendor_int_write_min(int *out);
void vendor_int_write_max(int *out);
void vendor_int_keep(int *out);
int32_t vendor_int_call_export(void);
int cst_export_int(int value);

unsigned int vendor_uint_min(void);
unsigned int vendor_uint_max(void);
int32_t vendor_uint_is_min(unsigned int value);
int32_t vendor_uint_is_max(unsigned int value);
unsigned int vendor_uint_read(const unsigned int *ptr);
void vendor_uint_write_min(unsigned int *out);
void vendor_uint_write_max(unsigned int *out);
void vendor_uint_keep(unsigned int *out);
int32_t vendor_uint_call_export(void);
unsigned int cst_export_uint(unsigned int value);

long vendor_long_min(void);
long vendor_long_max(void);
int32_t vendor_long_is_min(long value);
int32_t vendor_long_is_max(long value);
long vendor_long_read(const long *ptr);
void vendor_long_write_min(long *out);
void vendor_long_write_max(long *out);
void vendor_long_keep(long *out);
int32_t vendor_long_call_export(void);
long cst_export_long(long value);

unsigned long vendor_ulong_min(void);
unsigned long vendor_ulong_max(void);
int32_t vendor_ulong_is_min(unsigned long value);
int32_t vendor_ulong_is_max(unsigned long value);
unsigned long vendor_ulong_read(const unsigned long *ptr);
void vendor_ulong_write_min(unsigned long *out);
void vendor_ulong_write_max(unsigned long *out);
void vendor_ulong_keep(unsigned long *out);
int32_t vendor_ulong_call_export(void);
unsigned long cst_export_ulong(unsigned long value);

long long vendor_longlong_min(void);
long long vendor_longlong_max(void);
int32_t vendor_longlong_is_min(long long value);
int32_t vendor_longlong_is_max(long long value);
long long vendor_longlong_read(const long long *ptr);
void vendor_longlong_write_min(long long *out);
void vendor_longlong_write_max(long long *out);
void vendor_longlong_keep(long long *out);
int32_t vendor_longlong_call_export(void);
long long cst_export_longlong(long long value);

unsigned long long vendor_ulonglong_min(void);
unsigned long long vendor_ulonglong_max(void);
int32_t vendor_ulonglong_is_min(unsigned long long value);
int32_t vendor_ulonglong_is_max(unsigned long long value);
unsigned long long vendor_ulonglong_read(const unsigned long long *ptr);
void vendor_ulonglong_write_min(unsigned long long *out);
void vendor_ulonglong_write_max(unsigned long long *out);
void vendor_ulonglong_keep(unsigned long long *out);
int32_t vendor_ulonglong_call_export(void);
unsigned long long cst_export_ulonglong(unsigned long long value);

size_t vendor_size_t_min(void);
size_t vendor_size_t_max(void);
int32_t vendor_size_t_is_min(size_t value);
int32_t vendor_size_t_is_max(size_t value);
size_t vendor_size_t_read(const size_t *ptr);
void vendor_size_t_write_min(size_t *out);
void vendor_size_t_write_max(size_t *out);
void vendor_size_t_keep(size_t *out);
int32_t vendor_size_t_call_export(void);
size_t cst_export_size_t(size_t value);

int get_value(int *out);

#endif
