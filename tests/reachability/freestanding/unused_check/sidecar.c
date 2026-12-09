#include <stdint.h>
#include <stdio.h>

int32_t cytlus_entry(void);

int main(void) {
    int32_t result = cytlus_entry();
    printf("%d\n", (int)result);
    return result == 7 ? 0 : 1;
}
