#include "cia.h"
#include <limits.h>
#include <stdlib.h>

struct cia_counter {
    int value;
};

static int live_counters;
static cia_handler_fn stored_handler;

unsigned int cia_checksum(const unsigned char *data, size_t len)
{
    unsigned int sum = 0;
    for (size_t i = 0; i < len; ++i) {
        sum += data[i];
    }
    return sum;
}

size_t cia_fill_letters(char *out, size_t len)
{
    const char letters[] = "abcdefghijklmnopqrstuvwxyz";
    for (size_t i = 0; i < len; ++i) {
        out[i] = letters[i % (sizeof letters - 1)];
    }
    return len;
}

cia_counter *cia_counter_new(int initial)
{
    if (initial < 0) {
        return NULL;
    }
    cia_counter *counter = malloc(sizeof *counter);
    if (counter == NULL) {
        return NULL;
    }
    counter->value = initial;
    ++live_counters;
    return counter;
}

int cia_counter_add(cia_counter *counter, int delta)
{
    counter->value += delta;
    return counter->value;
}

int cia_counter_get(const cia_counter *counter)
{
    return counter->value;
}

void cia_counter_free(cia_counter *counter)
{
    if (counter != NULL) {
        --live_counters;
        free(counter);
    }
}

int cia_counter_live(void)
{
    return live_counters;
}

int cia_divide(int numerator, int denominator, int *quotient)
{
    if (denominator == 0) {
        return 1;
    }
    if (numerator == INT_MIN && denominator == -1) {
        return 2;
    }
    *quotient = numerator / denominator;
    return 0;
}

double cia_scale(double value, double factor)
{
    return value * factor;
}

int cia_count_up(int from, int to, cia_visit_fn visit, void *user_data)
{
    int count = 0;
    for (int i = from; i < to; ++i) {
        ++count;
        if (visit(i, user_data) != 0) {
            break;
        }
    }
    return count;
}

void cia_set_handler(cia_handler_fn handler)
{
    stored_handler = handler;
}

int cia_dispatch(int event)
{
    if (stored_handler == NULL) {
        return -1;
    }
    return stored_handler(event);
}
