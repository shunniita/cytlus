#include <setjmp.h>
void *record_malloc(size_t size);
void *record_realloc(void *data, size_t size);
void record_free(void *data);
void record_abort(void);
#define malloc record_malloc
#define realloc record_realloc
#define free record_free
#define abort record_abort
#ifdef NARROW
#undef SIZE_MAX
#define SIZE_MAX UINT32_MAX
#endif
