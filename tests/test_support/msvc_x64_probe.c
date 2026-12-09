/* MSVC の e2e レーンは x64 の結果だけを実績にする。標準ヘッダが読めない環境もここで落とす */
#include <stdint.h>
#include <stdlib.h>
#if !defined(_M_X64) || defined(_M_ARM64EC)
#error MSVC e2e requires the x64 compiler
#endif
int main(void) { return 0; }
