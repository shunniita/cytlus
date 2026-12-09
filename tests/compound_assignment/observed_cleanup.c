#include <stdio.h>
#include <stdlib.h>

static Values observed;
static i32 scenario;
static char trace[32];
static size_t trace_length;

void record(i32 event) {
    if (trace_length + 1 >= sizeof trace) {
        exit(97);
    }
    trace[trace_length++] = (char)('0' + event);
    trace[trace_length] = '\0';
}

i32 index_value(void) {
    record(1);
    return scenario == 1 ? 2 : 0;
}

i32 right_value(void) {
    record(2);
    if (scenario == 2 || scenario == 3) {
        return 0;
    }
    if (scenario == 4) {
        return INT32_MAX;
    }
    return scenario == 5 ? 32 : 2;
}

static void snapshot(void) {
    printf("%s|%ld,%ld\n", trace,
           (long)read_first(&observed), (long)read_second(&observed));
}

/* 同期hookなので、trap時点のstorageを通常のC呼出しで観測できる */
void cytlus_trap_handler(void) {
    snapshot();
    exit(43);
}

int main(int argc, char **argv) {
    if (argc != 2) {
        return 98;
    }
    scenario = (i32)strtol(argv[1], NULL, 10);
    initialize(&observed);
    update(&observed, scenario);
    snapshot();
    return 0;
}
