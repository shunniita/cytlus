#if CYTLUS_TEST_HOSTED
#include <stddef.h>
#include <stdlib.h>
void *contract_malloc(size_t n);
void *contract_realloc(void *p, size_t n);
void contract_free(void *p);
#define malloc contract_malloc
#define realloc contract_realloc
#define free contract_free
#endif
