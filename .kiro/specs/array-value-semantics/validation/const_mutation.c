#include "probe_types.h"

#ifndef NEGATIVE
#define NEGATIVE 0
#endif

int main(void)
{
    cyan_array_i32_2 source = { { 1, 2 } };
    const cyan_array_i32_2 immutable = source;
    const Leaf leaf = { .values = source };
    const cyan_array_Leaf_2 leaves = { { leaf, leaf } };
#if NEGATIVE == 1
    immutable.cyan_items[0] = 9;
#elif NEGATIVE == 2
    leaf.values.cyan_items[0] = 9;
#elif NEGATIVE == 3
    leaves.cyan_items[0].values.cyan_items[0] = 9;
#endif
    return immutable.cyan_items[0] + leaf.values.cyan_items[0]
        + leaves.cyan_items[0].values.cyan_items[0] - 3;
}
