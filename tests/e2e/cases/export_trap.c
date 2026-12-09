#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>

int32_t export_trap(void);
/* Zero makes any incorrectly reached continuation fail expect: trap. */
int32_t c_later(void) { exit(0); }
int32_t c_pair(int32_t a, int32_t b) { (void)a; (void)b; exit(0); }
void c_after(void) { exit(0); }
int main(void) { export_trap(); return 0; }
