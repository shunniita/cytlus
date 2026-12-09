#include "vendor.h"

void transfer(
    const int8_t *read_i8, int8_t *write_i8,
    const uint8_t *read_u8, uint8_t *write_u8,
    const int16_t *read_i16, int16_t *write_i16,
    const uint16_t *read_u16, uint16_t *write_u16,
    const int32_t *read_i32, int32_t *write_i32,
    const uint32_t *read_u32, uint32_t *write_u32,
    const int64_t *read_i64, int64_t *write_i64,
    const uint64_t *read_u64, uint64_t *write_u64
) {
    *write_i8 = *read_i8;
    *write_u8 = *read_u8;
    *write_i16 = *read_i16;
    *write_u16 = *read_u16;
    *write_i32 = *read_i32;
    *write_u32 = *read_u32;
    *write_i64 = *read_i64;
    *write_u64 = *read_u64;
}
