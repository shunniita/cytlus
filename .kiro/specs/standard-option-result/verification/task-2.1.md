# 2.1 生成Cの固定oracle検証

開始版 `c834c11` に専用の5ファイルを加え、PowerShell 7.7、MSYS2 UCRTで `pwsh -NoProfile -File tests/standard_option_result/run_matrix.ps1` を実行した。gcc/clang、C99/C11/C17/C23、O0/O2、hosted/freestandingの全32構成で、5ケースずつ160観測が成功した。終了0。部分実行なし。

Some/None/Ok/Errの4経路、copy後の再利用と観察、2つのmodule間の入れ子、move値の観察後にdeferで所有matchを行う順序を固定値とtraceで照合した。実行原本は `target/test-logs/standard-option-result/matrix-20261120T152003095Z-8ecbfcc05b00418ba42a635d5b1a4616/`。 `summary.json` のSHA-256は `53603216bcd0d4bf790c9b55025acf4dd9cf3738b1c7a438f7d84983213cbb18`。

独立CodexレビューはAPPROVED。命令215件と入力・実行物のハッシュ113件を照合した。Cドライバーは既存ドライバーのmacro wrapperで、cccc対象1ファイル・関数0・解析エラー0。PowerShellとCytlusの複雑度は未計測。製品コードの変更はなく、REDは対象外。
