#include <stdint.h>
#if CYTLUS_TEST_HOSTED
#include <stddef.h>
#include <stdlib.h>
#undef SIZE_MAX
#define SIZE_MAX UINT32_MAX
void *owned_malloc(size_t size);
void *owned_realloc(void *pointer, size_t size);
#define malloc owned_malloc
#define realloc owned_realloc
#endif
