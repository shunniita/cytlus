#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
void record(int32_t value) { printf("%d ", (int)value); }
void cytlus_trap_handler(void) { abort(); }
void stop(void) { record(99); exit(0); }
int32_t stop_value(void) { stop(); return 0; }
int32_t run_case(int32_t);
int main(int argc, char **argv) {
    int32_t value = run_case(argc > 1 ? (int32_t)atoi(argv[1]) : 0);
    printf("=> %d\n", (int)value);
    return 0;
}
