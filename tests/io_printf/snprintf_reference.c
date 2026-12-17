/* Read one trusted format, tab and value per line from int_text_reference.py.
   Values may contain NUL, but the corpus contains no line feeds. */
#include <inttypes.h>
#include <stdio.h>
#include <string.h>

#ifndef __GLIBC__
#error This comparison requires glibc
#endif

static int render(char *output, size_t size, char *fmt, const char *value) {
    size_t index = 1 + strspn(fmt + 1, "-+ #.0123456789");
    char conversion = fmt[index];
    if (fmt[0] != '%' || !conversion || fmt[index + 1] != '\0') {
        return -1;
    }
    if (conversion == 's') {
        return snprintf(output, size, fmt, value);
    }
    /* Match the variadic argument even at the signed and unsigned 64-bit limits. */
    fmt[index] = 'j';
    fmt[index + 1] = conversion;
    fmt[index + 2] = '\0';
    if (conversion == 'd' || conversion == 'i') {
        return snprintf(output, size, fmt, strtoimax(value, NULL, 10));
    }
    if (strchr("uxXo", conversion)) {
        return snprintf(output, size, fmt, strtoumax(value, NULL, 10));
    }
    return -1;
}

int main(void) {
    char line[128], output[128], fmt[sizeof line + 1];
    while (fgets(line, sizeof line, stdin)) {
        char *tab = strchr(line, '\t');
        if (!tab || tab == line) {
            return 1;
        }
        *tab = '\0';
        char *value = tab + 1;
        value[strcspn(value, "\n")] = '\0';
        strcpy(fmt, line);
        int n = render(output, sizeof output, fmt, value);
        if (n < 0 || (size_t)n >= sizeof output || puts(output) == EOF) {
            return 1;
        }
    }
    return ferror(stdin) || fflush(stdout) == EOF;
}
