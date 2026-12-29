#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <time.h>
#include <inttypes.h>
int probe(void);
int prepare(void);
int cycle_once(void);
int end_cycle(void);
uint64_t result(int);
void cytlus_trap_handler(void) { exit(97); }
static int run(long n) {
    int rc = prepare();
    if (rc) return rc;
    int64_t acc = 0;
    clock_t a = clock();
    for (long i = 0; i < n; ++i) acc += cycle_once();
    clock_t b = clock();
    if (a == (clock_t)-1 || b == (clock_t)-1 || b < a) return 95;
    printf("cycles %ld %" PRId64 " %" PRIu64 " %.8f\n",
           n, acc, result(4), (double)(b-a)/CLOCKS_PER_SEC);
    return end_cycle();
}
int main(int argc, char **argv) {
    int rc = probe();
    if (rc) { fprintf(stderr, "failed probe line %d\n", rc); return 1; }
    printf("layout");
    for (int j = 0; j < 7; ++j) printf(" %" PRIu64, result(j));
    putchar('\n');
    long n = argc == 2 ? atol(argv[1]) : 1;
    for (int i = 0; i < (n > 1 ? 5 : 1); ++i) {
        rc = run(n);
        if (rc) { fprintf(stderr, "failed cycle line %d\n", rc); return 2; }
    }
    return 0;
}
