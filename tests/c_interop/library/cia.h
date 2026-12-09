#ifndef CIA_H
#define CIA_H
#include <stddef.h>

unsigned int cia_checksum(const unsigned char *data, size_t len);
size_t cia_fill_letters(char *out, size_t len);

typedef struct cia_counter cia_counter;
cia_counter *cia_counter_new(int initial);
int cia_counter_add(cia_counter *counter, int delta);
int cia_counter_get(const cia_counter *counter);
void cia_counter_free(cia_counter *counter);
int cia_counter_live(void);

int cia_divide(int numerator, int denominator, int *quotient);

double cia_scale(double value, double factor);

typedef int (*cia_visit_fn)(int value, void *user_data);
int cia_count_up(int from, int to, cia_visit_fn visit, void *user_data);

typedef int (*cia_handler_fn)(int event);
void cia_set_handler(cia_handler_fn handler);
int cia_dispatch(int event);

#endif
