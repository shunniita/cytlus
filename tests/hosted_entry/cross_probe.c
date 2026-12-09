#include <stdint.h>
#include <limits.h>
const unsigned short cytlus_int_bits = sizeof(int) * __CHAR_BIT__;
const unsigned short cytlus_i32_bits = sizeof(int32_t) * __CHAR_BIT__;
const unsigned short cytlus_i32_signed = (int32_t)-1 < 0;
const int32_t cytlus_i32_min = INT32_MIN;
const int32_t cytlus_i32_max = INT32_MAX;
const int cytlus_int_min = INT_MIN;
const int cytlus_int_max = INT_MAX;
