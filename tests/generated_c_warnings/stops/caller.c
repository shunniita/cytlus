#include <limits.h>
#include <string.h>

void note(int64_t value);
int64_t mark(int64_t value);
char pass(char value);
int run_case(const char *name);

/* 変換する式が評価されるたびに印を残す。 */
char pass(char value) {
    note((unsigned char)value);
    return value;
}

int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) {
        note(from_signed(-128));
        note(from_unsigned(127));
        note(char_to_u8('A'));
        note(char_to_i8('A'));
        return 0;
    }
    if (strcmp(name, "bounds") == 0) { note(from_signed(128)); return 93; }
    if (strcmp(name, "below") == 0) { note(from_signed(-129)); return 93; }
    if (strcmp(name, "unsigned") == 0) { note(from_unsigned(128)); return 93; }
    /* 200 のビット列は、`char` が符号ありなら負で、符号なしなら i8 より大きい。 */
    if (strcmp(name, "character") == 0) {
        note(CHAR_MIN < 0 ? char_to_u8((char)-56) : char_to_i8((char)200));
        return 93;
    }
    return 97;
}
