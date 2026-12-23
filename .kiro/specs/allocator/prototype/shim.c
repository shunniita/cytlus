#include <stdint.h>
#include <stdlib.h>
#include <string.h>
static int live;
uint64_t sh_alloc(int64_t n){ if(n>1000) return 0; void*p=malloc((size_t)n); if(p) live++; return (uint64_t)(uintptr_t)p; }
uint64_t sh_resize(uint64_t a,int64_t n){ if(n>1000) return 0; return (uint64_t)(uintptr_t)realloc((void*)(uintptr_t)a,(size_t)n); }
void sh_free(uint64_t a){ free((void*)(uintptr_t)a); live--; }
int32_t sh_live(void){ return live; }
void sh_set(uint64_t a,int64_t i,uint8_t v){ ((uint8_t*)(uintptr_t)a)[i]=v; }
uint8_t sh_get(uint64_t a,int64_t i){ return ((uint8_t*)(uintptr_t)a)[i]; }
