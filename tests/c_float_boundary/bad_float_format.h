#include <float.h>

#if defined(CYTLUS_BAD_F32) || defined(CYTLUS_BAD_BOTH)
#undef FLT_MANT_DIG
#define FLT_MANT_DIG 1
#endif

#if defined(CYTLUS_BAD_F64) || defined(CYTLUS_BAD_BOTH)
#undef DBL_MANT_DIG
#define DBL_MANT_DIG 1
#endif
