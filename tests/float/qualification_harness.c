#include <stdio.h>
#include <limits.h>
#include <fenv.h>
int main(void) {
#ifdef __clang__
    puts("__clang__=1");
#else
    puts("__clang__=0");
#endif
#ifdef __GNUC__
    puts("__GNUC__=1");
#else
    puts("__GNUC__=0");
#endif
    printf("pointer_bytes=%zu\nlong_bytes=%zu\nint_bytes=%zu\nCHAR_BIT=%d\n",
           sizeof(void *), sizeof(long), sizeof(int), CHAR_BIT);
#ifdef _WIN32
    puts("_WIN32=1");
#else
    puts("_WIN32=0");
#endif
#ifdef _WIN64
    puts("_WIN64=1");
#else
    puts("_WIN64=0");
#endif
#ifdef __LP64__
    puts("__LP64__=1");
#else
    puts("__LP64__=0");
#endif
    printf("fegetround=%d\nFE_TONEAREST=%d\n", fegetround(), FE_TONEAREST);
    return 0;
}
