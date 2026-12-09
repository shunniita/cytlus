#ifndef CYTLUS_FLOAT_BOUNDARY_VENDOR_H
#define CYTLUS_FLOAT_BOUNDARY_VENDOR_H

#include <stdint.h>

typedef struct Sample {
    float narrow;
    double wide;
    int8_t tag;
} Sample;

float boundary_f32(float value);
double boundary_f64(double value);
Sample boundary_value(Sample value);
Sample boundary_reference(Sample value);

float vendor_f32(float value);
double vendor_f64(double value);
Sample vendor_value(Sample value);
Sample vendor_reference(const Sample *value, float narrow, double wide, int8_t tag);

#endif
