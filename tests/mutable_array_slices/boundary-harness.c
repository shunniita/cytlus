#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <signal.h>

int32_t probe(int32_t op, int32_t edge);
int32_t constant_probe(int32_t length);
int32_t window_probe(int32_t edge);

int32_t mark(int32_t n) {
    putchar('0' + (int)n);
    fflush(stdout);
    return 0;
}

void cytlus_trap_handler(void) { _Exit(42); }
static void stopped(int sig) { (void)sig; _Exit(43); }

int main(int argc, char **argv) {
    int32_t result;
    if (argc != 3) return 5;
    signal(SIGABRT, stopped);
    if (atoi(argv[1]) == 4) result = constant_probe((int32_t)atoi(argv[2]));
    else if (atoi(argv[1]) == 5) result = window_probe((int32_t)atoi(argv[2]));
    else result = probe((int32_t)atoi(argv[1]), (int32_t)atoi(argv[2]));
    printf("=%d", (int)result);
    return 0;
}
