/* Check a real comma numeric locale before public CLI-generated float output. */
#ifdef _MSC_VER
#define _CRT_SECURE_NO_WARNINGS
#endif
#include <locale.h>
#include <stdio.h>
#include <string.h>
#define main public_float_main
#include "test_public_float.c"
#undef main

int main(int argc, char **argv) {
    char decimal[16];
    if (argc != 6) return 90;
    if (setlocale(LC_NUMERIC, argv[5]) == NULL) return 96;
    if (strcmp(localeconv()->decimal_point, ",") != 0) return 97;
    if (snprintf(decimal, sizeof decimal, "%.1f", 1.5) != 3
        || strcmp(decimal, "1,5") != 0) return 98;
    if (strcmp(argv[1], "probe") == 0) {
        return fputs("decimal_point=,", stdout) < 0 ? 99 : 0;
    }
    return public_float_main(5, argv);
}
