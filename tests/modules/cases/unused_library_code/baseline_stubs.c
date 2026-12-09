#include <stdint.h>
#include <stdlib.h>

/* 基準の生成Cにだけ残る参照を解決し、誤って実行されたら比較を失敗させる。 */
int32_t unavailable(int32_t value) {
    (void)value;
    abort();
}
