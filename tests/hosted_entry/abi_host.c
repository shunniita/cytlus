#include <stdint.h>
#if LIBRARY_MODE
int32_t call_entry(void);
int main(void) { return call_entry() == 29 ? 0 : 1; }
#else
#if FIXED_ABI
int32_t LONG_WIDTH(void) { return 29; }
#endif
int32_t call_entry(void);
int cytlus_observed_startup(void);
int main(void) {
    return cytlus_observed_startup() == EXPECTED_STARTUP && call_entry() == EXPECTED_DIRECT ? 0 : 1;
}
#endif
