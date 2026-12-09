#ifndef CYTLUS_CBS_DECLARATIONS_H
#define CYTLUS_CBS_DECLARATIONS_H

#include <stddef.h>
#include <stdint.h>

int cbs_read(const unsigned char *data, size_t length, int first, int expected_length);
int cbs_write(int64_t length, unsigned char *data, int first, int expected_length);
int cbs_pair(int left_length, const unsigned char *left,
             const unsigned char *right, uint8_t right_length);
int cbs_empty(const unsigned char *base, size_t length,
              const unsigned char *empty, int64_t empty_length, int offset);
int cbs_text(const char *text, int example);
int cbs_fill_chars(char *out, size_t length);
int cbs_read_char(const char *value, int expected);
void cbs_write_char(char *value);
int32_t cbs_mark(int32_t value);
int32_t cbs_watch_len(int32_t first, const unsigned char *data, int8_t length, int32_t last);
int32_t cbs_watch_text(int32_t first, const char *text, int32_t last);
int64_t cbs_next_index(void);
int32_t cbs_index_calls(void);
void cbs_report_text(const char *text, int example);

struct cbs_handle;
struct cbs_handle *cbs_find(const unsigned char *data, size_t length);
int32_t cbs_handle_value(const struct cbs_handle *handle);
void cbs_dispose(struct cbs_handle *handle);

#endif
