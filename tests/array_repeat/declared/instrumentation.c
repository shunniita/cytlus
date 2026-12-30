#include <math.h>
int64_t letters(const char *data, int64_t count) { int64_t total = 0; while (count > 0) { total += data[--count]; } return total; }
int64_t negative_f32(float value) { return signbit(value) != 0; }
int64_t negative(double value) { return signbit(value) != 0; }

#include <string.h>
int run_case(const char *name);
int run_case(const char *name) {
    if (strcmp(name, "normal") == 0) { normal_case(); return 0; }
    if (strcmp(name, "bounds") == 0) { stop_case(); return 93; }
    return 97;
}
