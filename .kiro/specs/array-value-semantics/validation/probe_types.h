#ifndef ARRAY_VALUE_DESIGN_PROBE_TYPES_H
#define ARRAY_VALUE_DESIGN_PROBE_TYPES_H

/* Handwritten candidate output. These typedefs do not test NameRegistry. */
typedef int i32;
typedef struct cyan_array_i32_2 {
    i32 cyan_items[2];
} cyan_array_i32_2;
typedef struct cyan_array_i32_2x2 {
    cyan_array_i32_2 cyan_items[2];
} cyan_array_i32_2x2;
typedef struct cyan_array_i32_2x2x2 {
    cyan_array_i32_2x2 cyan_items[2];
} cyan_array_i32_2x2x2;

typedef struct Leaf {
    cyan_array_i32_2 values;
} Leaf;
typedef struct cyan_array_Leaf_2 {
    Leaf cyan_items[2];
} cyan_array_Leaf_2;
typedef struct Box {
    cyan_array_i32_2x2 grid;
    cyan_array_Leaf_2 leaves;
    i32 index;
} Box;

/* A user name occupies a generated-name candidate; the chosen suffix is
   handwritten. This checks C namespace legality, not registry allocation. */
typedef struct cyan_array_Box_2 {
    i32 cyan_items;
} cyan_array_Box_2;
typedef struct cyan_array_Box_2_1 {
    Box cyan_items[2];
} cyan_array_Box_2_1;

#endif
