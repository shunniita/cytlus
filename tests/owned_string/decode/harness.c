#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <signal.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <sys/mman.h>
#include <unistd.h>
#include <fcntl.h>
#endif

static void expected_trap(int code) { (void)code; _Exit(86); }
void cytlus_trap_handler(void) { _Exit(87); }

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    if (signal(SIGABRT, expected_trap) == SIG_ERR) return 3;
#ifdef _WIN32
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    size_t page_size = info.dwPageSize;
    unsigned char *page = VirtualAlloc(NULL, 2 * page_size, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    DWORD old;
    if (!page || !VirtualProtect(page + page_size, page_size, PAGE_NOACCESS, &old)) return 4;
#else
    long size = sysconf(_SC_PAGESIZE);
    if (size <= 0) return 4;
    size_t page_size = (size_t)size;
    int fd = open("/dev/zero", O_RDWR);
    if (fd < 0) return 4;
    unsigned char *page = mmap(NULL, 2 * page_size, PROT_READ | PROT_WRITE, MAP_PRIVATE, fd, 0);
    close(fd);
    if (page == MAP_FAILED || mprotect(page + page_size, page_size, PROT_NONE)) return 4;
#endif
    FILE *f = fopen(argv[1], "rb");
    if (!f) return 5;
    int selected = atoi(argv[2]);
    if (selected < 0 && run_case() != 7) return 6;
    unsigned char record[10];
    int row = 0;
    unsigned checked = 0;
    while (fread(record, 1, 10, f) == 10) {
        if (selected < 0 ? record[1] != 0 : row == selected) {
            i64 len = record[0] + 1;
            unsigned char *data = page + page_size - (size_t)len;
            data[0] = 'A';
            memcpy(data + 1, record + 2, record[0]);
            u32 expected = (u32)record[6] | ((u32)record[7] << 8) | ((u32)record[8] << 16) | ((u32)record[9] << 24);
            cytlus_str value = { data, len };
            i64 index = 0;
            if (cytlus_str_next_char(value, &index) != 'A' || index != 1) return 7;
            u32 scalar = cytlus_str_next_char(value, &index);
            if (!record[1]) return 8;
            if (scalar != expected || index != len) return 9;
            ++checked;
        }
        ++row;
    }
    if (ferror(f) || selected >= 0 || checked != 10) return 10;
    fclose(f);
#ifdef _WIN32
    VirtualFree(page, 0, MEM_RELEASE);
#else
    munmap(page, 2 * page_size);
#endif
    return 0;
}
