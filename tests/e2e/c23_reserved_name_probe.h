#include <stddef.h>

/* Keep the C23 name-safety lane discriminating on libc versions that predate this API. */
size_t memalignment(const void *pointer);
