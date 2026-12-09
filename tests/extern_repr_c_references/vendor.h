#ifndef EXTERN_REPR_C_REFERENCES_VENDOR_H
#define EXTERN_REPR_C_REFERENCES_VENDOR_H

#include <stdbool.h>
#include <stdint.h>

typedef struct Point {
    int32_t x;
    bool ready;
    int16_t y;
} Point;

typedef struct Segment {
    uint8_t kind;
    Point start;
    Point end;
    int32_t tail;
} Segment;

void record(int32_t n);
void read_pair(const Point *a, const Point *b);
void read_segment(const Segment *segment);
void nudge(Point *point);
void adjust(int32_t first, Point *point, int32_t last, const Point *anchor);
int32_t read_index(void);
void set_index(int32_t index);
int32_t run_case(int32_t mode);

#endif
