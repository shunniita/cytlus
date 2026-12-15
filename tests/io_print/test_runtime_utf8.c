/* verify_runtime.py supplies the runtime section and the fixture calls. */
#include <stdio.h>
#include <string.h>

static int calls;
static int write_status;
static const unsigned char *sent;
static size_t sent_len;

static int cytlus_io_write_bytes(int stream, const unsigned char *ptr, size_t len) {
    ++calls;
    sent = ptr;
    sent_len = len;
    return stream == 0 ? write_status : -1;
}

#include "validate_utf8.h"

static int check(const unsigned char *ptr, size_t len, int valid) {
    static const int statuses[] = {0, 2, 3};
    for (size_t i = 0; i < sizeof statuses / sizeof statuses[0]; ++i) {
        calls = 0;
        write_status = statuses[i];
        int status = cytlus_io_validate_utf8(ptr, len);
        if (status == 0) {
            status = cytlus_io_write_bytes(0, ptr, len);
        }
        if (status != (valid ? write_status : 1) || calls != valid) {
            return 1;
        }
        if (valid && (sent_len != len || (len && memcmp(sent, ptr, len) != 0))) {
            return 1;
        }
    }
    return 0;
}

int main(void) {
    if (check(NULL, 0, 1)) {
        return 1;
    }
#include "utf8_cases.h"
    return 0;
}
