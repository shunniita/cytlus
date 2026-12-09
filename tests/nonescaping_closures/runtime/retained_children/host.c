#include <stdint.h>
#include <stdlib.h>
#include <stdio.h>
void cytlus_trap_handler(void) { abort(); }
int32_t kept_probe(int32_t n) { printf("%d ", (int)n); return 3*n+1; }
