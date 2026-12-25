/* Test the size_t representability check with the allocator harness's 32-bit limit. */
#include <stdint.h>
#if CYTLUS_TEST_HOSTED
#include <stddef.h>
#include <stdlib.h>
#undef SIZE_MAX
#define SIZE_MAX UINT32_MAX
void *owned_malloc(size_t size);
#define malloc owned_malloc
#endif
