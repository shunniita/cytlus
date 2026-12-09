# Module matrix

`pwsh -NoProfile -File tests/modules/run_matrix.ps1` でgcc/clang × C99/C11/C17/C23 × O0/O2の16構成を実行する。
実行前に各コンパイラの定義済みマクロを調べる。`gcc` がClangを起動する場合など、名前とフロントエンドが異なるときは、その組み合わせを診断して終了する。
各caseの `main.cyt` と `flat.cyt` には、同じ期待値の `// expect: N` または `// expect: trap` を1行ずつ置く。
`N` は非負の32-bit整数の終了コード、`trap` は非0終了を表す。欠落、不正、重複、両ファイル間の期待値不一致は失敗になる。
両側が期待値を満たし、終了コードと標準出力も一致することを要求する。標準出力はCRLFをLFへ揃え、大小文字を区別して比較する。

- `-BaselineCompiler <path>` は同じ `main.cyt` を現compilerと基準compilerで処理し、両側にmainの期待値を適用する。flatのmetadataも整合を検査する。
- `-NegativeControl` は `same_named_decls` の生成flatを改変し、不一致の検出を要求する。対象caseや置換箇所がなければ失敗する。改変したflatだけ期待値を免除し、mainと他caseは通常どおり検査する。
- `export_called_from_c_only` の期待終了コードは0。C sidecarが返値42を確認してから終了する。

入力のSHA256は、収集直後（metadata検査前）に各runの `input-hashes.json` へ保存し、生成Cを保存するたびに実ファイルのSHA256を追記する。
transpile失敗や負対照の置換失敗でも、元入力とそこまでに保存した生成Cの記録を残す。失敗したtranspileの出力はcommand/stdout/stderrログで確認できる。
hash記録は一時ファイルから置換し、保存失敗は非0終了と失敗summaryにする。入力収集前のsetup失敗や、想定外のI/O例外では完全な記録・summaryを保証しない。

軽量なrunner契約検査は `pwsh -NoProfile -File tests/modules/test_matrix.ps1`。
gcc/clangがPATH上で見つかる環境で、実runnerを隔離したfixture repoへコピーして起動する。
外部コマンドの結果だけを模擬し、Rust/Cのbuildは行わない。通常、trap、metadata不正、baseline、負対照、起動失敗、timeout、stdout比較を検査する。
さらにtranspile中断時の全入力・生成済みCのhashと内容、command/stdout/stderrログ、hash保存失敗、生成C保存時の例外を検査する。
fixture repo、実runnerの終了コード・stdout/stderr・summaryは `target/test-logs/modules-contract/` に保存する（`-RecordDirectory <path>` で変更可）。
これは実compilerのmatrixを代替しない。CIではcontractの成功後に実matrixを実行する。
