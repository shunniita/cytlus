#include <string.h>

/* 生成ヘッダーはタグだけを宣言するので、定義はここに置ける。 */
struct Counter { int32_t total; };

void note(int64_t value);
void add_ten(int32_t *value);
void widen(Range *range);
void counter_add(struct Counter *counter, int32_t step);
int32_t counter_value(const struct Counter *counter);
int run_case(const char *name);

void add_ten(int32_t *value) { *value += 10; }
void widen(Range *range) { range->low -= 1; range->high += 1; }
void counter_add(struct Counter *counter, int32_t step) { counter->total += step; }
int32_t counter_value(const struct Counter *counter) { return counter->total; }

static void normal(void) {
    const int32_t samples[3] = {3, 9, 4}, steps[2] = {1, 2}, by = 7;
    int32_t value = 5;
    Range range = {1, 2};
    struct Counter counter = {100};
    /* 次の変数は、どれも初期化せずに渡す。 */
    Summary summary, untouched_summary;
    Range fields, read;

    note(summarize(samples, 3, &summary));
    note(summary.count);
    note(summary.highest);
    note(summarize(0, 0, &untouched_summary));

    note(update(&value, &by));
    note(value);

    move_range(&range, 10);
    note(range.low);
    note(range.high);
    note(width(&range));

    set_fields(&fields);
    note(fields.low);
    note(fields.high);
    note(try_read(0, &read));
    note(try_read(1, &read));
    note(read.low);
    note(read.high);

    note(count_up(&counter, 5));
    note(counter.total);
    note(count_of(&counter));
    note(count_total(&counter, &range, steps, 2));
    note(from_cytlus());
}

int run_case(const char *name) {
    const int32_t samples[3] = {3, 9, 4};
    int32_t value = 5;
    Range range = {1, 2};
    Summary summary;
    struct Counter counter = {100};
    if (strcmp(name, "normal") == 0) { normal(); return 0; }
    note(6);
    if (strcmp(name, "bounds") == 0) { note(summarize(samples, 3, 0)); return 93; }
    if (strcmp(name, "slice-before-reference") == 0) { note(summarize(0, 3, &summary)); return 93; }
    if (strcmp(name, "first-integer") == 0) { note(update(0, &value)); return 93; }
    if (strcmp(name, "second-integer") == 0) { note(update(&value, 0)); return 93; }
    if (strcmp(name, "struct") == 0) { note(width(0)); return 93; }
    if (strcmp(name, "mutable-handle") == 0) { note(count_up(0, 1)); return 93; }
    if (strcmp(name, "shared-handle") == 0) { note(count_of(0)); return 93; }
    if (strcmp(name, "reference-after-handle") == 0) { note(count_total(&counter, 0, samples, 3)); return 93; }
    if (strcmp(name, "length-after-references") == 0) { note(count_total(&counter, &range, samples, -1)); return 93; }
    return 97;
}
