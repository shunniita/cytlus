#include <stdint.h>
#include <stdio.h>

int32_t cytlus_c_only(int32_t value);

int main(void) {
    int32_t result = cytlus_c_only(41);
    printf("%d\n", (int)result);
    return result == 42 ? 0 : 1;
}
