#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <sys/mman.h>
#include <unistd.h>
#include <fcntl.h>
#endif

// Only the middle page is accessible. Check each record at both ends of it.
static unsigned char *guarded_page(size_t *size) {
#ifdef _WIN32
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    *size = info.dwPageSize;
    unsigned char *base = VirtualAlloc(NULL, 3 * *size, MEM_RESERVE, PAGE_NOACCESS);
    if (!base) return NULL;
    return VirtualAlloc(base + *size, *size, MEM_COMMIT, PAGE_READWRITE);
#else
    long n = sysconf(_SC_PAGESIZE);
    if (n <= 0) return NULL;
    *size = (size_t)n;
    int fd = open("/dev/zero", O_RDWR);
    if (fd < 0) return NULL;
    unsigned char *base = mmap(NULL, 3 * *size, PROT_NONE, MAP_PRIVATE, fd, 0);
    close(fd);
    if (base == MAP_FAILED || mprotect(base + *size, *size, PROT_READ | PROT_WRITE)) return NULL;
    return base + *size;
#endif
}

static int check(unsigned char *data, const unsigned char *row) {
    size_t len = row[0];
    memcpy(data, row + 2, len);
    return cytlus_io_validate_utf8(data, len) == row[1] && !memcmp(data, row + 2, len);
}

int main(int argc, char **argv) {
    size_t size;
    unsigned char *page = guarded_page(&size);
    if (!page || argc != 2) return 2;
    FILE *input = fopen(argv[1], "rb");
    if (!input) return 3;
    unsigned char row[10];
    unsigned count = 0;
    while (fread(row, 1, sizeof row, input) == sizeof row) {
        size_t len = row[0];
        if (len > sizeof row - 2) return 4;
        page[len] = 0xff;
        page[size - len - 1] = 0xff;
        if (!check(page, row) || !check(page + size - len, row)) {
            fprintf(stderr, "record %u, length %u, expected %u\n", count, (unsigned)len, (unsigned)row[1]);
            return 5;
        }
        ++count;
    }
    if (ferror(input)) return 6;
    fclose(input);
    printf("%u\n", count);
    return 0;
}
