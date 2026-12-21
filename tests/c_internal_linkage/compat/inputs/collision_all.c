// 6.6 after dead is removed the new header must expose CHAR_BIT.
#include "collision_all.h"
int main(void) { return CHAR_BIT() == 7 ? 0 : 1; }
