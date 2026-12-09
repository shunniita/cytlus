/* Resource probe only: compile to an object, do not link or execute.
   The external producer prevents inlining its implementation into this TU. */
typedef struct BigArray {
    int cyan_items[4096];
} BigArray;

typedef struct Big {
    BigArray values;
    int scalar;
} Big;

extern Big produce_big(int tag);

int read_one_scalar(void)
{
    Big temp0;
    return (temp0 = produce_big(1), temp0.scalar);
}

int read_two_scalars(void)
{
    Big temp0;
    Big temp1;
    return (temp0 = produce_big(1), temp0.scalar)
        ^ (temp1 = produce_big(2), temp1.scalar);
}
