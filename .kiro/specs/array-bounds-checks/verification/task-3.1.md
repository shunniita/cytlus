# Task 3.1 境界値・評価順序・freestandingの実行の検証を追加するの完了検証

- STATUS: VERIFIED
- CLAIM: `tests/array_bounds/`に、case表（`cases.csv`、134件）、export関数だけのCytlusソース（`bounds.cyt`）、argvで関数と値を選ぶC側のmain（`harness.c`）、hosted用の`record.c`、16構成のrunner（`run_matrix.ps1`）を置いた。添字はすべてexport関数の仮引数を通して渡し、compile時の診断にしない。hosted・freestanding（`tests/freestanding/handler.c`）の各134件と、戻るhandler（`returning_handler.c`）の3件を、gcc/clang × C99/C11/C17/C23 × O0/O2で`-Wall -Wextra -Werror -pedantic-errors`を付けて実行する。
- 判定: 正常のcaseはexit 0、stdoutが追跡値の行と戻り値の行に一致。停止のcaseは、hostedではharnessが`SIGABRT`を受けて`CYTLUS_ABORT`を出しexit 43（abortの終了状態は環境依存なので、印と固定の値に変える。SEGVや引数の誤りのexit 2と区別できる）、freestandingではexit 42と印`CYTLUS_TRAP_HANDLER`がちょうど1行、戻るhandlerでは2000msのtimeoutと印1行で、いずれもstdoutは追跡値の行と印だけ。全件でstderrが空。case数はrunnerの定数（134）と照合し、各profileの観測数が「case数×16」と一致しなければ失敗にする。
- 要件の対応:
  - 5.4: 8型 × {符号付きだけ-1、0、長さ-1、長さ、型の最大値} × {読み出し、書き込み}（A、72件）。範囲内の読み出しは要素ごとに異なる値（`10*k+1`）、書き込みは全要素の和で格納先を確かめる。
  - 5.5: 長さ300に`i8`（0と127は正常、-1は停止）と`u8`（0と255は正常）、長さ3に`u64`の2^63と最大値（B、12件とAの`u64`）。
  - 5.6: `a[i] = b`（要素が配列）、`a[i][j]`（外と内で長さを変え、内の段の2が停止）、`a[i].f`と`s.items[i]`（読み出しと書き込みを別の関数にし、それぞれ-1と長さで停止）、`make()[i]`、`make().items[i]`、for文の初期化・条件・更新・本体（条件・更新・本体はn回目に初めて範囲外へ到達する）。形のcaseには、到達するものすべてに負の添字の停止も置いた（C）。
  - 5.7–5.9: `m[f(i)][g(1)]`、`m[f(0)][g(j)]`、`a[f(i)] = rhs()`、`a[f(i)] = [rhs()]`、`m[f(i)][g(j)] = rhs()`、`make_arr()[f(i)]`（配列の式`5`→添字`1`）の追跡値で回数と順序、外の段の停止で`g`・右辺が出ないこと。`Box { items: [mark(7), mark(8), mark(9)] }.items[i]`はrootの構築が検査より先。短絡と分岐の未到達のaccessは停止しない（D）。範囲外の後の`record(99)`が出ない（E）。
  - 5.10: 上の全件を16構成で実行。
  - 5.11–5.12: freestandingの停止は終了コード42かつ印がちょうど1行、戻るhandlerでは2000msでtimeoutし、印の後に後続の`record`が出ない。
- EVIDENCE:
  - `pwsh -NoProfile -File tests/array_bounds/run_matrix.ps1` exit 0、3分20秒。`PASS array bounds matrix: hosted 2144, freestanding 2144, returning 48`（`target/test-logs/array-bounds/20261108T163002735Z-43564/`、revision `c432a17`に未追跡の`tests/array_bounds/`を加えた作業ツリー。各ファイルのSHA256は`input-hashes.json`）。gcc 16.2.0（MSYS2 Rev6）、clangの版は同じdirectoryの`clang-version.stdout.log`。修正前の120件版も16構成で全件成功していた（`20261108T161450765Z-24344`）。
  - 負対照: 生成Cの`cytlus_index_i64`・`cytlus_index_u64`から比較と停止を消した版をgcc C11 O0でbuildすると、`read_i8_3 3`は`748680208`、`write_i8_3 -1`は`33`、`nested_read_outer 3`は`1|2|0`、`for_body 4`は`1|11|21|2|7`、`write_point -1`は`4|69`をexit 0で出す。検査ありでは同じ入力がexit 43で、追跡値の後に`CYTLUS_ABORT`を出す。harnessへの不正な値（`x`）はexit 2。runnerはどれも停止の期待と照合して失敗にするので、検査の欠落を検出できる（`target/abc-task31/mutation2/run.log`）。
  - cccc（`--no-cache --table`）exit 0: `harness.c`の`main`が認知的複雑度21・循環的複雑度62。40件の関数を平たく並べた`switch`の分岐数で、表と`switch`の順序がずれればcaseの期待値と合わず失敗する。`record.c`は0/1。`bounds.cyt`とPowerShellは対応言語外で未計測。
- REVIEW: Gemini（`review-mw81ajlc-a06fd548`）の読み取りレビューが5件を指摘し、すべて直した。hostedの停止の判定が「exit 0以外」だけで引数の誤りやSEGVでも通る、`a[i].f`・`s.items[i]`で書き込みの負の添字と読み出しの上限超過が実行されない、件数の検査がcase表の行数に依存する、形のcaseに負の添字がない、配列の式と添字の両方に副作用があるaccessがない。期待値と追跡値の134件の手計算照合と、harnessの値の解析は問題なしとされた。
- NOTES（担当agent）: 実装と修正はCodex（`task-mw80end3-i864xx`、`task-mw81mpow-u9nw60`。pwshの無い環境でgcc C11 O2の手動実行まで確認）。16構成の実行、負対照、ccccは担当agent。
