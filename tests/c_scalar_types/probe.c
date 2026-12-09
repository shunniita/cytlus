#include <limits.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

int main(void) {
    printf("CHAR_MIN=%lld\n", (long long)CHAR_MIN);
    printf("CHAR_MAX=%lld\n", (long long)CHAR_MAX);
#if CHAR_MIN < 0
    puts("CHAR_SIGNED=1");
#else
    puts("CHAR_SIGNED=0");
#endif
    printf("SCHAR_MIN=%lld\n", (long long)SCHAR_MIN);
    printf("SCHAR_MAX=%lld\n", (long long)SCHAR_MAX);
    printf("UCHAR_MAX=%llu\n", (unsigned long long)UCHAR_MAX);
    printf("SHRT_MIN=%lld\n", (long long)SHRT_MIN);
    printf("SHRT_MAX=%lld\n", (long long)SHRT_MAX);
    printf("USHRT_MAX=%llu\n", (unsigned long long)USHRT_MAX);
    printf("INT_MIN=%lld\n", (long long)INT_MIN);
    printf("INT_MAX=%lld\n", (long long)INT_MAX);
    printf("UINT_MAX=%llu\n", (unsigned long long)UINT_MAX);
    printf("LONG_MIN=%lld\n", (long long)LONG_MIN);
    printf("LONG_MAX=%lld\n", (long long)LONG_MAX);
    printf("ULONG_MAX=%llu\n", (unsigned long long)ULONG_MAX);
    printf("LLONG_MIN=%lld\n", (long long)LLONG_MIN);
    printf("LLONG_MAX=%lld\n", (long long)LLONG_MAX);
    printf("ULLONG_MAX=%llu\n", (unsigned long long)ULLONG_MAX);
    printf("SIZE_MAX=%llu\n", (unsigned long long)SIZE_MAX);
    return 0;
}
