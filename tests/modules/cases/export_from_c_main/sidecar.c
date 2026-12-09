#include <stdint.h>

int32_t cytlus_lib_add(int32_t a, int32_t b);
int32_t cytlus_root_compute(int32_t x);

int main(void) {
    if (cytlus_lib_add(10, 20) != 30) {
        return 1;
    }
    if (cytlus_root_compute(8) != 50) {
        return 2;
    }
    return 0;
}
