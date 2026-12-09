/* L/R: generated operand entry; B/S: nested trap/spin entry;
   G/Q: guard reached/quotient finished; P/C: generated poststatement/caller; T: test trap.
   Instrumentation is added only at exact matched sites; operand and arithmetic lines stay intact. */
#include <setjmp.h>
static jmp_buf stop_jump;
static void stop_trace(char c) {
 /* Durable before-stop evidence; never rely on stdout buffering. */
 if(fputc(c,stderr)==EOF || fflush(stderr)) abort();
}
static void stop_test_trap(void) { stop_trace('T'); longjmp(stop_jump,1); }

/* CYTLUS_STOP_MAIN */
#define CYTLUS_NUMERIC_LIBRARY_ONLY
#include "numeric_harness.c"
int main(int argc,char **argv) {
 if(argc!=6 || (strcmp(argv[1],"32") && strcmp(argv[1],"64")) || !format_ok()) return 2;
 /* No changed automatic locals are read after longjmp; traces are durable flushed stderr. */
 if(setjmp(stop_jump)) { puts("trap"); return 0; }
#define RUN(W,T,N) do { N na=(N)input_bits(argv[3],W),nb=(N)input_bits(argv[4],W); T a,b,r; memcpy(&a,&na,sizeof a);memcpy(&b,&nb,sizeof b); \
 if(!strcmp(argv[2],"ok"))r=stop_ok##W(a,b); \
 else if(!strcmp(argv[2],"lefttrap"))r=stop_lefttrap##W(a,b); \
 else if(!strcmp(argv[2],"righttrap"))r=stop_righttrap##W(a,b); \
 else if(!strcmp(argv[2],"short")){printf("bool=%d\n",!!stop_short##W(a,b));stop_trace('C');return 0;} \
 else if(!strcmp(argv[2],"loop"))r=stop_loop##W(a,b); \
 else if(!strcmp(argv[2],"plus"))r=stop_plus##W(a); \
 else if(!strcmp(argv[2],"minus"))r=stop_minus##W(a); \
 else if(!strcmp(argv[2],"rounded"))r=stop_rounded##W(a); \
 else return 2; stop_trace('C'); observe##W(r); }while(0)
 if(!strcmp(argv[1],"32")) RUN(32,float,uint32_t); else RUN(64,double,uint64_t);
 return 0;
}
