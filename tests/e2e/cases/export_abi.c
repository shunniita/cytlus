#include <stdint.h>
#include <stdbool.h>

int8_t export_i8(int8_t value);
int16_t export_i16(int16_t value);
int32_t export_i32(int32_t value);
int64_t export_i64(int64_t value);
uint8_t export_u8(uint8_t value);
uint16_t export_u16(uint16_t value);
uint32_t export_u32(uint32_t value);
uint64_t export_u64(uint64_t value);
bool export_bool(bool value);
void export_explicit_unit(void);
void export_omitted_unit(void);
int32_t export_zero(void);

static int32_t marks;
void c_unit_mark(int32_t value) { marks = marks * 10 + value; }

int main(void) {
    if (export_i8(INT8_MIN) != INT8_MIN || export_i8(INT8_MAX) != INT8_MAX) return 1;
    if (export_i16(INT16_MIN) != INT16_MIN || export_i16(INT16_MAX) != INT16_MAX) return 2;
    if (export_i32(INT32_MIN) != INT32_MIN || export_i32(INT32_MAX) != INT32_MAX) return 3;
    if (export_i64(INT64_MIN) != INT64_MIN || export_i64(INT64_MAX) != INT64_MAX) return 4;
    if (export_u8(0) != 0 || export_u8(UINT8_MAX) != UINT8_MAX) return 5;
    if (export_u16(0) != 0 || export_u16(UINT16_MAX) != UINT16_MAX) return 6;
    if (export_u32(0) != 0 || export_u32(UINT32_MAX) != UINT32_MAX) return 7;
    if (export_u64(0) != 0 || export_u64(UINT64_MAX) != UINT64_MAX) return 8;
    if (!export_bool(false) || export_bool(true)) return 9;
    export_explicit_unit();
    export_omitted_unit();
    if (marks != 12 || export_zero() != 42) return 10;
    return 0;
}
