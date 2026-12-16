/* Windows CRT coexistence probe. Run one stream and mode per process. */
#include <fcntl.h>
#include <io.h>
#include <stdio.h>
#include <string.h>

static int close_count;
static int injected;

static int close_duplicate(int fd) {
    ++close_count;
    return _close(fd);
}

static int write_chunk(int fd, const char *data, unsigned int size, int fail) {
    if (fail) {
        injected = 1;
        return -1;
    }
    return _write(fd, data, size);
}

static int write_middle(int fd, int fail) {
    static const char bytes[] = "mid\n";
    unsigned int offset = 0;
    const unsigned int length = (unsigned int)(sizeof bytes - 1);
    while (offset < length) {
        int n = write_chunk(fd, bytes + offset, length - offset, fail);
        if (n <= 0) {
            return -1;
        }
        offset += (unsigned int)n;
    }
    return 0;
}

static int send_bytes(FILE *stream, int fail) {
    if (fflush(stream) != 0) {
        return -1;
    }
    int original = _fileno(stream);
    if (original < 0) {
        return -1;
    }
    int copy = _dup(original);
    if (copy < 0) {
        return -1;
    }
    int result = -1;
    if (_setmode(copy, _O_BINARY) != -1) {
        result = write_middle(copy, fail);
    }
    if (close_duplicate(copy) != 0) {
        return -2;
    }
    return result;
}

int main(int argc, char **argv) {
    static char buffer[BUFSIZ];
    if (argc != 4 ||
        (strcmp(argv[1], "stdout") && strcmp(argv[1], "stderr")) ||
        (strcmp(argv[2], "text") && strcmp(argv[2], "binary")) ||
        (strcmp(argv[3], "ok") && strcmp(argv[3], "fail"))) {
        return 2;
    }
    FILE *stream = strcmp(argv[1], "stdout") == 0 ? stdout : stderr;
    int mode = strcmp(argv[2], "text") == 0 ? _O_TEXT : _O_BINARY;
    int fail = strcmp(argv[3], "fail") == 0;

    /* External C chooses the initial mode and leaves pre buffered. */
    if (setvbuf(stream, buffer, _IOFBF, sizeof buffer) != 0 ||
        _setmode(_fileno(stream), mode) == -1 || fprintf(stream, "pre\n") < 0) {
        return 3;
    }
    int result = send_bytes(stream, fail);
    if (fprintf(stream, "post\n") < 0 || fflush(stream) != 0) {
        return 4;
    }
    if (close_count != 1 || injected != fail || result != (fail ? -1 : 0)) {
        return 5;
    }
    /* Only a verified injected write error may exit with 1. */
    return result == 0 ? 0 : 1;
}
