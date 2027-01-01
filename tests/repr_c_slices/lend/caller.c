#include <stdbool.h>
#include <stddef.h>
#include <string.h>

/* 構造体は外部 C 関数の宣言だけで使うので、ヘッダーには出ない。利用者が同じ定義を書く。 */
typedef struct Item { bool ok; int64_t big; uint8_t seq; } Item;

void note(int64_t value);
int64_t look(const Item *items, size_t n);
void change(uint16_t n, Item *items);
void remember(const Item *first);
int64_t offset(const Item *items, int n);
int64_t pick(const Item *items, uint32_t n, int64_t last);
void short_length(uint8_t n, const Item *items, int64_t last);
int run_case(const char *name);

static const Item *remembered;

int64_t look(const Item *items, size_t n) {
    int64_t sum = 0;
    size_t i;
    note((int64_t)n);
    note(items != 0);
    for (i = 0; i < n; i++) { sum += items[i].big; }
    return sum;
}

void change(uint16_t n, Item *items) {
    uint16_t i;
    note(n);
    for (i = 0; i < n; i++) {
        items[i].ok = !items[i].ok;
        items[i].big += 100;
        items[i].seq = (uint8_t)i;
    }
}

void remember(const Item *first) { remembered = first; }

int64_t offset(const Item *items, int n) {
    (void)n;
    return items - remembered;
}

int64_t pick(const Item *items, uint32_t n, int64_t last) {
    note(n);
    return items[0].big + items[n - 1].big + last;
}

void short_length(uint8_t n, const Item *items, int64_t last) {
    note(n);
    note(items[n - 1].big + last);
}

int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) {
        fixed();
        note(owned());
        return 0;
    }
    if (strcmp(name, "bounds") == 0) { overflow(); return 93; }
    return 97;
}
