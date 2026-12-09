
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <float.h>
#include <limits.h>
#include <fenv.h>
#include <math.h>
#include <inttypes.h>
static int observed_rounding(void) {
 int (*volatile observe)(void) = fegetround;
 return observe();
}
static int format_ok(void) {
 return CHAR_BIT==8 && sizeof(float)==4 && sizeof(double)==8 && FLT_RADIX==2 && FLT_MANT_DIG==24 && DBL_MANT_DIG==53 && FLT_MIN_EXP==-125 && FLT_MAX_EXP==128 && DBL_MIN_EXP==-1021 && DBL_MAX_EXP==1024 && FLT_EVAL_METHOD==0 && observed_rounding()==FE_TONEAREST;
}
static uint64_t input_bits(const char *s, int width) {
 char *end; uint64_t n;
 if(strlen(s)!=(size_t)(width/4) || strspn(s,"0123456789abcdefABCDEF")!=strlen(s)){fprintf(stderr,"invalid input bits\n");exit(2);}
 errno=0; n=strtoull(s,&end,16);
 if(errno || *end || (width==32 && n>UINT32_MAX)){fprintf(stderr,"invalid input bits\n");exit(2);} return n;
}
static const char *class_name(int c) {
 switch(c){case FP_NAN:return "nan";case FP_INFINITE:return "inf";case FP_ZERO:return "zero";case FP_SUBNORMAL:return "subnormal";case FP_NORMAL:return "normal";} return "unknown";
}
static void observe32(float x) {
 uint32_t n; if(isnan(x)){puts("class=nan");return;} memcpy(&n,&x,4);
 printf("bits=%08" PRIx32 ";class=%s;sign=%d\n",n,class_name(fpclassify(x)),!!signbit(x));
}
static void observe64(double x) {
 uint64_t n; if(isnan(x)){puts("class=nan");return;} memcpy(&n,&x,8);
 printf("bits=%016" PRIx64 ";class=%s;sign=%d\n",n,class_name(fpclassify(x)),!!signbit(x));
}
#ifndef CYTLUS_NUMERIC_LIBRARY_ONLY
int main(int argc,char **argv) {
 if(argc==2 && !strcmp(argv[1],"format")) {
  printf("CHAR_BIT=%d\nfloat_size=%zu\ndouble_size=%zu\nFLT_RADIX=%d\nFLT_MANT_DIG=%d\nDBL_MANT_DIG=%d\nFLT_MIN_EXP=%d\nFLT_MAX_EXP=%d\nDBL_MIN_EXP=%d\nDBL_MAX_EXP=%d\nFLT_EVAL_METHOD=%d\nround_nearest=%d\n",CHAR_BIT,sizeof(float),sizeof(double),FLT_RADIX,FLT_MANT_DIG,DBL_MANT_DIG,FLT_MIN_EXP,FLT_MAX_EXP,DBL_MIN_EXP,DBL_MAX_EXP,FLT_EVAL_METHOD,observed_rounding()==FE_TONEAREST);
  printf("fegetround=%d\nFE_TONEAREST=%d\n",observed_rounding(),FE_TONEAREST);
  return 0;
 }
 if(!format_ok()){fprintf(stderr,"Q-FORMAT failed before input memcpy\n");return 2;}
 if(argc!=6 || (strcmp(argv[1],"32") && strcmp(argv[1],"64"))){fprintf(stderr,"usage: numeric width op lhs rhs extra\n");return 2;}
 if(!strcmp(argv[1],"32")) {
  uint32_t na=(uint32_t)input_bits(argv[3],32), nb=(uint32_t)input_bits(argv[4],32), nc=(uint32_t)input_bits(argv[5],32);
  float a,b,c; memcpy(&a,&na,4);memcpy(&b,&nb,4);memcpy(&c,&nc,4);
  if(!strcmp(argv[2],"add")) {observe32(numeric_add32(a,b)); return 0;}
  if(!strcmp(argv[2],"sub")) {observe32(numeric_sub32(a,b)); return 0;}
  if(!strcmp(argv[2],"mul")) {observe32(numeric_mul32(a,b)); return 0;}
  if(!strcmp(argv[2],"div")) {observe32(numeric_div32(a,b)); return 0;}
  if(!strcmp(argv[2],"neg")) {observe32(numeric_neg32(a)); return 0;}
  if(!strcmp(argv[2],"contract")) {observe32(numeric_contract32(a,b,c)); return 0;}
  if(!strcmp(argv[2],"constant")) {observe32(numeric_constant32()); return 0;}
  if(!strcmp(argv[2],"nested")) {observe32(numeric_nested32(a,b,c)); return 0;}
  if(!strcmp(argv[2],"eq")) {printf("bool=%d\n",!!numeric_eq32(a,b)); return 0;}
  if(!strcmp(argv[2],"ne")) {printf("bool=%d\n",!!numeric_ne32(a,b)); return 0;}
  if(!strcmp(argv[2],"lt")) {printf("bool=%d\n",!!numeric_lt32(a,b)); return 0;}
  if(!strcmp(argv[2],"le")) {printf("bool=%d\n",!!numeric_le32(a,b)); return 0;}
  if(!strcmp(argv[2],"gt")) {printf("bool=%d\n",!!numeric_gt32(a,b)); return 0;}
  if(!strcmp(argv[2],"ge")) {printf("bool=%d\n",!!numeric_ge32(a,b)); return 0;}
 }
 if(!strcmp(argv[1],"64")) {
  uint64_t na=(uint64_t)input_bits(argv[3],64), nb=(uint64_t)input_bits(argv[4],64), nc=(uint64_t)input_bits(argv[5],64);
  double a,b,c; memcpy(&a,&na,8);memcpy(&b,&nb,8);memcpy(&c,&nc,8);
  if(!strcmp(argv[2],"add")) {observe64(numeric_add64(a,b)); return 0;}
  if(!strcmp(argv[2],"sub")) {observe64(numeric_sub64(a,b)); return 0;}
  if(!strcmp(argv[2],"mul")) {observe64(numeric_mul64(a,b)); return 0;}
  if(!strcmp(argv[2],"div")) {observe64(numeric_div64(a,b)); return 0;}
  if(!strcmp(argv[2],"neg")) {observe64(numeric_neg64(a)); return 0;}
  if(!strcmp(argv[2],"contract")) {observe64(numeric_contract64(a,b,c)); return 0;}
  if(!strcmp(argv[2],"constant")) {observe64(numeric_constant64()); return 0;}
  if(!strcmp(argv[2],"nested")) {observe64(numeric_nested64(a,b,c)); return 0;}
  if(!strcmp(argv[2],"eq")) {printf("bool=%d\n",!!numeric_eq64(a,b)); return 0;}
  if(!strcmp(argv[2],"ne")) {printf("bool=%d\n",!!numeric_ne64(a,b)); return 0;}
  if(!strcmp(argv[2],"lt")) {printf("bool=%d\n",!!numeric_lt64(a,b)); return 0;}
  if(!strcmp(argv[2],"le")) {printf("bool=%d\n",!!numeric_le64(a,b)); return 0;}
  if(!strcmp(argv[2],"gt")) {printf("bool=%d\n",!!numeric_gt64(a,b)); return 0;}
  if(!strcmp(argv[2],"ge")) {printf("bool=%d\n",!!numeric_ge64(a,b)); return 0;}
 }
 fprintf(stderr,"unknown operation\n");return 2;
}

#endif
