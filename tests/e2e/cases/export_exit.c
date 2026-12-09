#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>

void export_exit(void);
void c_exit_seven(void) { exit(7); }
void c_after(void) { exit(0); }
int main(void) { export_exit(); return 0; }
