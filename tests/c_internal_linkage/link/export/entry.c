#include <stdint.h>

/* The generated main is compiled with -Dmain=cytlus_main_entry, so this link only resolves when it has external linkage. */
int32_t cytlus_main_entry(void);

int main(void) { return cytlus_main_entry() == 18 ? 0 : 1; }
