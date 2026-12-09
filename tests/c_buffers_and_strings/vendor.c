#include "vendor.h"
#include <inttypes.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int cbs_read(const unsigned char *data, size_t length, int first, int expected_length) {
    if (data == NULL || length != (size_t)expected_length) {
        return 0;
    }
    for (size_t i = 0; i < length; ++i) {
        if (data[i] != (unsigned char)(first + (int)i)) {
            return 0;
        }
    }
    return 1;
}

int cbs_write(int64_t length, unsigned char *data, int first, int expected_length) {
    if (data == NULL || length != expected_length) {
        return 0;
    }
    for (int64_t i = 0; i < length; ++i) {
        data[i] = (unsigned char)(first + (int)i);
    }
    return 1;
}

int cbs_pair(int left_length, const unsigned char *left,
             const unsigned char *right, uint8_t right_length) {
    return left_length == 4 && right_length == 2 &&
           cbs_read(left, (size_t)left_length, 10, 4) &&
           cbs_read(right, right_length, 12, 2);
}

int cbs_empty(const unsigned char *base, size_t length,
              const unsigned char *empty, int64_t empty_length, int offset) {
    return base != NULL && empty != NULL && empty_length == 0 &&
           offset >= 0 && (size_t)offset <= length && empty == base + offset;
}

int32_t cbs_mark(int32_t value) {
    printf("arg %" PRId32 "\n", value);
    fflush(stdout);
    return value;
}

int cbs_text(const char *text, int example) {
    static const char *const expected[] = {"Cytlus", "", "field", "element"};
    static const size_t lengths[] = {6, 0, 5, 7};
    if (text == NULL || example < 0 || (size_t)example >= sizeof(expected) / sizeof(expected[0])) {
        return 0;
    }
    return strlen(text) == lengths[example] && strcmp(text, expected[example]) == 0;
}

int cbs_fill_chars(char *out, size_t length) {
    if (out == NULL || length != 4) {
        return 0;
    }
    out[0] = 'a';
    out[1] = 'b';
    out[2] = 'c';
    out[3] = 'd';
    return 1;
}

int cbs_read_char(const char *value, int expected) {
    return value != NULL && *value == expected;
}

void cbs_write_char(char *value) {
    *value = 127;
}

int32_t cbs_watch_len(int32_t first, const unsigned char *data, int8_t length, int32_t last) {
    printf("length %d\n", (int)length);
    fflush(stdout);
    return first == 1 && last == 2 && data != NULL && length == 127 ? 0 : 9;
}

int32_t cbs_watch_text(int32_t first, const char *text, int32_t last) {
    puts("called text");
    fflush(stdout);
    return first == 1 && last == 2 && text != NULL ? 0 : 9;
}

static int32_t index_calls;

int64_t cbs_next_index(void) {
    ++index_calls;
    return 1;
}

int32_t cbs_index_calls(void) {
    return index_calls;
}

void cbs_report_text(const char *text, int example) {
    printf("text %d\n", example);
    fflush(stdout);
    if (!cbs_text(text, example)) {
        exit(9);
    }
}

struct cbs_handle {
    int32_t value;
};

struct cbs_handle *cbs_find(const unsigned char *data, size_t length) {
    static struct cbs_handle match = {73};
    return length == 1 && data != NULL && data[0] == 17 ? &match : NULL;
}

int32_t cbs_handle_value(const struct cbs_handle *handle) {
    return handle->value;
}

void cbs_dispose(struct cbs_handle *handle) {
    (void)handle;
}

void cytlus_trap_handler(void) {
    puts("CYTLUS_TRAP_HANDLER");
    fflush(stdout);
    exit(42);
}

#if defined(_WIN32)
/* SIGABRTだけを捕え、Windows UCRTのfast-failを終了3で観測する。 */
static void cbs_abort(int signal_number) {
    (void)signal_number;
    _Exit(3);
}
#endif

int main(void) {
#if defined(_WIN32)
    if (signal(SIGABRT, cbs_abort) == SIG_ERR) {
        return 98;
    }
#endif
    int32_t result = cbs_run();
    if (result != 0) {
        fprintf(stderr, "CBS case failed at step %" PRId32 "\n", result);
        return 1;
    }
    puts("CBS_OK");
    return 0;
}
