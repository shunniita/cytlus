#include <locale.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "generated.c"

static FILE *captured;

f32 decode32(u32 bits) {
    f32 value;
    memcpy(&value, &bits, sizeof value);
    return value;
}

f64 decode64(u64 bits) {
    f64 value;
    memcpy(&value, &bits, sizeof value);
    return value;
}

void capture(const u8 *data, i64 length) {
    if (fwrite(data, 1, (size_t)length, captured) != (size_t)length) exit(81);
}

int main(int argc, char **argv) {
    if (argc == 2 && (!setlocale(LC_ALL, argv[1]) || strcmp(localeconv()->decimal_point, ",")))
        return 82;
    captured = fopen("buffer.bin", "wb");
    if (captured == NULL) return 83;
    int status = exercise();
    if (fclose(captured)) return 84;
    return status;
}
