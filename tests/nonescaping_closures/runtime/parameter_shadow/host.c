#include <stdint.h>
#include <stdlib.h>
static int32_t log_n;
void note(int32_t n){log_n=10*log_n+n;}
int32_t history(void){return log_n;}
void cytlus_trap_handler(void){abort();}
