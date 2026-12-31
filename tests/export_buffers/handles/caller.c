#include <string.h>

/* 利用者のライブラリのヘッダーを、生成ヘッダーの後に取り込んだ場合にあたる。 */
typedef struct Counter Counter;
struct Counter { int32_t total; };

void note(int64_t value);
void counter_add(Counter *counter, int32_t step);
int32_t counter_value(const Counter *counter);
int run_case(const char *name);

void counter_add(Counter *counter, int32_t step) { counter->total += step; }
int32_t counter_value(const Counter *counter) { return counter->total; }

int run_case(const char *name) {
    Counter counter = {10};
    const int32_t step = 5;
    const uint8_t extra[2] = {0, 0};
    if (strcmp(name, "normal") == 0) {
        note(bump(&counter, &step));
        note(current_total(&counter, extra, 2));
        return 0;
    }
    if (strcmp(name, "bounds") == 0) {
        note(current_total(0, extra, 2));
        return 93;
    }
    return 97;
}
