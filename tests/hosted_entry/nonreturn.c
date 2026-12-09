#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

int cytlus_observed_startup(void);
void mark(int32_t value) { printf("MARK:%ld\n", (long)value); fflush(stdout); }
int32_t zero(void) { return 0; }
void block(void) { puts("BLOCK_STARTED"); fflush(stdout); for (;;) {} }
void quit(void) { puts("EXIT_STARTED"); fflush(stdout); exit(23); }
int main(void) {
    puts("HOST_STARTED"); fflush(stdout);
    const int result = cytlus_observed_startup();
    printf("UNEXPECTED_RETURN:%d\n", result); fflush(stdout);
    return 77;
}
