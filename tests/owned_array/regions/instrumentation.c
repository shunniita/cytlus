
#include <string.h>
void reenter(int32_t depth) { reentry_case(depth); }
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { normal_case(); return 0; }
    if (strcmp(name, "calls") == 0) {
        /* 成功と失敗のどちらの後でも、毎回4要素まで使える。 */
        for (int32_t i = 0; i < 6; i++) { note(call_case(i % 2 == 0 ? 4 : 5)); }
        reentry_case(0);
        reentry_case(0);
        return 0;
    }
    if (strcmp(name, "bounds") == 0) { loop_case(); return 93; }
    if (strcmp(name, "recursion") == 0) { recursion_case(); return 93; }
    if (strcmp(name, "shared") == 0) { shared_case(); return 93; }
    if (strcmp(name, "reentry") == 0) { reentry_case(1); return 93; }
    if (strcmp(name, "forgotten") == 0) { forgotten_case(); forgotten_case(); return 93; }
    if (strcmp(name, "empty") == 0) { empty_case(); return 93; }
    return 97;
}
