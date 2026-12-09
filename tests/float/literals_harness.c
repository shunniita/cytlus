#include <math.h>
#include <string.h>

int main(void) {
    uint32_t bits32;
    uint64_t bits64;
    float value32 = witness_bits();
    memcpy(&bits32, &value32, sizeof bits32);
    if (bits32 != UINT32_C(0x3f800001)) return 1;
    if (!signbit(negative_zero32()) || !signbit(negative_zero64())) return 2;
    if (signbit(positive_zero32()) || signbit(positive_zero64())) return 3;
    if (negative_zero32() != positive_zero32() || negative_zero64() != positive_zero64()) return 4;
    value32 = subnormal32();
    memcpy(&bits32, &value32, sizeof bits32);
    if (bits32 != UINT32_C(1)) return 5;
    double value64 = exact64();
    memcpy(&bits64, &value64, sizeof bits64);
    if (bits64 != UINT64_C(0x4004cccccccccccd)) return 6;
    return 0;
}
