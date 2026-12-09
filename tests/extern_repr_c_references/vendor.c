#include "vendor.h"

#include <signal.h>
#include <stdio.h>
#include <stdlib.h>

void record(int32_t n) {
    printf("%d ", (int)n);
    fflush(stdout);
}

static void read_point(const Point *point) {
    record(point->x);
    record(point->ready);
    record(point->y);
}

void read_pair(const Point *a, const Point *b) {
    record(a == b);
    read_point(a);
    read_point(b);
}

void read_segment(const Segment *segment) {
    record(segment->kind);
    read_point(&segment->start);
    read_point(&segment->end);
    record(segment->tail);
}

void nudge(Point *point) {
    point->x += 100;
    point->ready = !point->ready;
    point->y -= 10;
}

void adjust(int32_t first, Point *point, int32_t last, const Point *anchor) {
    record(40);
    point->x += first + last + anchor->x;
}

static int32_t selected_index = 1;

int32_t read_index(void) { return selected_index; }
void set_index(int32_t index) { selected_index = index; }

void cytlus_trap_handler(void) { _Exit(42); }

static void on_abort(int sig) {
    (void)sig;
    _Exit(43);
}

int main(int argc, char **argv) {
    if (argc != 2 || signal(SIGABRT, on_abort) == SIG_ERR) {
        return 98;
    }
    int32_t result = run_case((int32_t)atoi(argv[1]));
    printf("=> %d\n", (int)result);
    return 0;
}
