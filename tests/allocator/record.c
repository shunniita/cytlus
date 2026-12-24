/* 生成 C の前に置き、メモリ管理関数と hosted の停止を記録用へ差し替える。 */
#include <setjmp.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef __MINGW32__
/* 停止の入口の無限ループを Windows の巻き戻しが関数の終わりと誤認して落ちるので、巻き戻さずに戻る。 */
#undef setjmp
#define setjmp(environment) _setjmp((environment), NULL)
#endif

#define CHECK(condition) \
    do { \
        if (!(condition)) { fprintf(stderr, "line %d: %s\n", __LINE__, #condition); exit(1); } \
    } while (0)

int mallocs, reallocs, frees;

/* 17バイト以上は、容量16の固定領域と同じく失敗させる。 */
void *record_malloc(size_t size) { mallocs++; return size > 16 ? NULL : malloc(size); }
void *record_realloc(void *data, size_t size) { reallocs++; return size > 16 ? NULL : realloc(data, size); }
void record_free(void *data) { frees++; free(data); }
void trapped(void);

#define malloc record_malloc
#define realloc record_realloc
#define free record_free
#ifndef REAL
#define abort trapped
#endif
