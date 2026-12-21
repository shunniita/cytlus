#include <stdint.h>
#include <stdio.h>

int32_t big(void) {
    puts("before");
    fflush(stdout);
    return INT32_MAX;
}
