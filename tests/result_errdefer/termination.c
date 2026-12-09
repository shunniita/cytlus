#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <signal.h>
int32_t check_mode(int32_t mode);
void rec(int32_t v) { printf("%d ",(int)v); fflush(stdout); }
void stop_now(void) { _Exit(44); }
void cytlus_trap_handler(void) { _Exit(42); }
static void on_abort(int sig) { (void)sig; _Exit(43); }
int main(int argc,char **argv) {
    signal(SIGABRT,on_abort);
    if(argc!=2) return 98;
    int32_t v=check_mode(atoi(argv[1]));
    printf("R=%d",(int)v);
    return 0;
}
