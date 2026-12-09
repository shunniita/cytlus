#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>

/* Success exposes an incorrectly executed later argument or outer call. */
int32_t c_later(void) { exit(0); }
int32_t c_pair(int32_t a, int32_t b) { (void)a; (void)b; exit(0); }
