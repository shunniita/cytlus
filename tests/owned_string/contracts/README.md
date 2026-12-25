# 確保元と契約違反の実行試験（5.2）

`actual_bundled_owned_string_contracts` は通常の同梱ソースに観測関数 `watch` だけを足し、既存の試験専用モジュール入口と `runtime.py` を使う。通常の同梱読み込みの公開は変更しない。

## 独立した期待値

`expectations.json` の期待値は生成Cを実行する前に、次の操作列から決めた。SHA-256を共有runnerに固定する。

- 初期内容は `A\0BC`（65, 0, 66, 67）、長さ4。容量10で8バイト追加なら要求20、余裕あり・空追加・増分0・負数・加算超過なら同長10で照合する。容量4への1文字追加なら要求8となる。
- 別固定領域、固定からヒープ、ヒープから固定の各方向で、文字列の追加3種（不足・余裕あり・空）、予約3種（増分0・負数・加算超過）、解放2種（通常・容量0）、文字の追加2種（不足・余裕あり）の計10ケースを確認する。照合で停止するため、操作後の印 `999` は出力されない。
- ラッパーは `resize` の201と要求容量、`free` の202と容量を、実allocatorへの転送前に出す。`watch` が記憶した実際の長さ参照・容量全体のバイト列・全固定領域管理状態と、hostedではmalloc/realloc/freeの呼出数も、停止時に再比較する。`state 1` はすべて不変を表す。長さ・初期容量・有効バイト列もその時点で出力する。負数と加算超過でこの記録が出ることが、先行照合の証拠になる。
- `normal` は同じ固定領域を最初のRecorderから取り出し、別のRecorderで余裕あり追加・空追加・増分0・伸長・解放を成功させる。`heap-same-value` は別のheap値で同じ操作を行う。両方とも容量0を解放する。
- Poisonのresizeは実際のBlock末尾を書き換える。`valid-tail` は `A` と `F4 8F BF BF`（U+10FFFF）を完走する。他の14ケースは、不正先頭FF、単独継続80、継続位置1/2/3のASCII、2/3/4バイト途中切れ、2/3/4バイト過長形式、サロゲート、U+10FFFF超過、F5先頭である。文字列の長さと容量を一致させ、`for c in s` は先頭Aのみ出した後に停止する。`bounds` は不正先頭と同じ入口で、共有runnerの負対照用に残す。

48ケースで hosted 48件・freestanding 27件の計75件を観測する。共通の試験プログラムは終了値・stdout・stderrを完全照合し、欠落・余分・重複・プロファイル欠落、期待終了値/出力/診断/固定ハッシュの破損、偽の停止・任意の失敗・起動失敗・時間切れを検出する。生成Cと各コマンド・結果・負対照は実行別出力先へ保存する。

## 既存試験から再利用する契約違反と回復

| Task 5.2の条件 | suite / case |
|---|---|
| 要求より短い作成 | lifecycle / bounds |
| 同長で既存長未満へ縮小しOk/Err | reserve / same-ok-short, same-err-short |
| 伸長1回目で既存長未満へ縮小しOk/Err | reserve / bounds, first-err-short |
| 再試行で既存長未満へ縮小しOk/Err | reserve / retry-ok-short, retry-err-short |
| 成功だが必要量未満 | reserve / first-ok-insufficient, retry-ok-insufficient, same-ok-under-need |
| 失敗後の内容・長さ・容量維持、再使用・解放 | reserve / oom, exact-oom, sum-overflow; append / fallback |
| 短縮後の停止と先行照合 | reserve / overflow-ok-short, overflow-err-short, wrong-negative, wrong-overflow |

固定領域だけを使うケースは両プロファイル、ヒープを使うケースは hosted で実行する。ASan・UBSan と複数の C コンパイラで再検証するには、保存した `hosted.c`・`freestanding.c` と試験用ファイルを `runtime.py --suite contracts --generated <run> --output <new-dir> --cc ... --self-test` へ渡す。
