#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <signal.h>

int32_t run_case(int32_t mode);
void record(int32_t n) { printf("%d ", (int)n); fflush(stdout); }
int32_t stop_value(void) { record(99); _Exit(44); }
void cytlus_trap_handler(void) { _Exit(42); }
static void on_abort(int sig) { (void)sig; _Exit(43); }

int main(int argc, char **argv) {
    signal(SIGABRT, on_abort);
    if (argc != 2) { return 98; }
    int32_t value = run_case((int32_t)atoi(argv[1]));
    printf("=> %d\n", (int)value);
    return 0;
}
