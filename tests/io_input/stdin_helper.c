#include <stdio.h>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

static int copy_hex(void) {
#ifdef _WIN32
    int fd = _dup(_fileno(stdin));
    unsigned char byte;
    int n;
    if (fd < 0) return 2;
    if (_setmode(fd, _O_BINARY) == -1) {
        _close(fd);
        return 2;
    }
    while ((n = _read(fd, &byte, 1)) == 1) {
        printf("%02x", (unsigned)byte);
    }
    _close(fd);
    return n < 0;
#else
    int byte;
    while ((byte = getc(stdin)) != EOF) {
        printf("%02x", (unsigned)byte);
    }
    return ferror(stdin) != 0;
#endif
}

int main(int argc, char **argv) {
    if (argc > 1) {
        fputs(argv[1], stdout);
        fflush(stdout);
    }
    int status = copy_hex();
    if (status == 1) fputs("read failed", stderr);
    return status;
}
