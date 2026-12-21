#include "collision_partial.h"

int main(void) {
    if (CHAR_BIT() != 7) return 1;
    return (offsetof)(42) == 42 ? 0 : 2;
}
