# Task 2.1 実行の検証を追加するの完了検証

- STATUS: VERIFIED
- CLAIM: `tests/references/`に、root（`references.cyt`、`main`なしで`#[export]`の関数の中で参照を使う）、module（`library.cyt`、参照の仮引数を持つ`pub fn`）、`harness.c`、`record.c`、case表`cases.csv`（42件: 通常34、停止8）、`run_matrix.ps1`を、`tests/defer/`と同じ形（case数の定数、各profileの観測数の照合、stderrが空、hostedの`SIGABRT`の印）で置いた。scalar・struct・field・配列全体・要素の更新、読み出しの時点、値へのコピー、実行時の添字の評価順序と停止（後の実引数と呼び出しが動かない）、参照先の配列の境界検査、権限を弱める再受け渡し、再帰、`defer`の中の参照、module越しの呼び出しを、hostedとfreestandingの16構成で確かめる。
- EVIDENCE: `pwsh -NoProfile -File tests/references/run_matrix.ps1` exit 0。`PASS references matrix: hosted 672, freestanding 672`（`target/test-logs/references/20261108T215841531Z-62136/`、revision `646b676`に未追跡の`tests/references/`を加えた作業ツリー）。担当agentが`ordered_mut`（`store(&mut a[index(v)], later())`: 範囲内は`index`→`later`→`store`、範囲外の`-1`と`3`は`index`の`10`だけで止まる）と`nested_inner`の期待値を確かめた。
- NOTES（担当agent）: 作成はCodex（pwshの無い環境で、変換とgcc C11 O2の抜き取り8件まで確認）。16構成の実行は担当agent。負対照（参照の更新を消した生成Cでの失敗）はまだ取っていない。

## 2026-11-10の追加検証

- 独立レビューで不足していたunsigned添字、u8添字より長い配列（長さ300）、短絡評価を16ケース追加し、Geminiの指摘を受けて`str`参照の更新とコピーを2ケース追加した。CSVには添字の型・配列長・アクセス種別も残した。現在は60ケース（通常46、停止14）。既存42ケースの期待値は変更していない。
- HEAD `e18c83a4b8b45dc7beb121fe4b423ee95cca1797`上の変更を`target/references-validation-20261110-r2/tested.diff`に保存し、`pwsh -NoProfile -File tests/references/run_matrix.ps1`を実行した。hosted 960・freestanding 960すべて成功、exit 0。ログは`target/test-logs/references/20261109T153956817Z-50916/`。
- ツールチェーンはgcc 16.2.0、clang 23.1.3、PowerShell 7.6.6。各compilerのversion出力、完全command、入力hash、stdout/stderr、各構成の終了コードは上記ログに保存した。
- `C:/msys64/ucrt64/bin/python.exe target/references-validation-20261110-r2/negative.py` exit 0。生成Cの`add`だけをno-opにした負対照をgcc C11 O2で実行し、CSVの期待出力`5\n5\n`に対して`0\n0\n`となることを検出した。元の実行物は同じ期待値に一致した。これは同一CSV oracleの負対照であり、改変したCでmatrix全体を再実行したという主張ではない。
- 新規`str`ケースの初回はexport名`string_replace`がC予約名の規則で拒否され、変換段で停止した（`20261109T153817047Z-20552`）。fixture・harness・CSVを`text_replace`へ揃えて再実行し、成功した。compiler本体は変更していない。
- Codexの独立差分レビューは技術的PASS。60 IDの一意性、27関数のexport/dispatch対応、期待値、timeout・終了コード・完全出力照合を確認した。ccccはharnessの1 file／2 functions／parse errors 0、`main`のcognitive 13・cyclomatic 15。PowerShellとCytlusは対象外。
