#include <stdint.h>
#include <stdlib.h>

int32_t from_export(int32_t index);

void cytlus_trap_handler(void) {
    abort();
}

int32_t kept_external(int32_t index) {
    if (index != 0) {
        abort();
    }
    return 17;
}

void observe_packet(int32_t value) {
    if (value != 23 || from_export(0) != 17) {
        abort();
    }
}
