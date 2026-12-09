#include <stdint.h>
#include <stdbool.h>

int32_t abcdefghijklmnopqrstuvwxyzabcde(void);
int32_t api(void);
int32_t api_more(void);
int32_t cytlus_checked_add_i32(int32_t value);
int32_t cytlus_abs(int32_t value);
int32_t cytlus_temp0(void);
int32_t cytlus___abcdefghijklmnopqrst_0(void);
int32_t ordinary_visible(int32_t value);
int32_t export_names(void);

int32_t c_roundtrip(int32_t value) { return value * 2; }
int main(void) {
    if (export_names() != 63) return 1;
    if (ordinary_visible(2) != 11) return 2;
    if (abcdefghijklmnopqrstuvwxyzabcde() != 31 || api() != 2 || api_more() != 3) return 3;
    if (cytlus_checked_add_i32(8) != 8 || cytlus_abs(9) != 9 || cytlus_temp0() != 5) return 4;
    if (cytlus___abcdefghijklmnopqrst_0() != 7) return 5;
    return 0;
}
