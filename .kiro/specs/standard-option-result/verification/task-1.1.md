# 1.1 同梱ソースを通常のmoduleへ接続する

実装開始版は `428d93b`。比較用コンパイラは `5c81a51` のdebug成果物で、SHA-256は `e18b5b8a161a727720c19c63c114368a283d16f01423a182d7da366b60a0dc5f`。`target/standard-option-result/baseline/manifest.json` に保存した。非genericの636観測は `target/generic-named-types/task-1/baseline.json` を3.3で再利用する。

- RED。 `cargo test --locked --test standard_option_result` は終了101。ローカルの優先と読込失敗の2件は成功し、同梱を必要とする2件は ``module file `std.cyt` was not found`` で失敗した。原本は `target/standard-option-result/task-1.1/red/`。
- 実装後。MSYS2 UCRTをPATHの先頭に置き、WindowsのPowerShell 7.7で `cargo test --locked --test standard_option_result --test modules` を実行した。新規6件と既存81件が成功し、終了0。先に制限付き環境で実行した際は既存6件のgcc起動後の検査が失敗した。同じコードを上記環境で再実行して解消した。両方のログを `task-1.1/green/` と `task-1.1/verified/` に保存した。
- CLI。ローカル `std.cyt` がないディレクトリの `probe.cyt` を変換した。gccとclangのC99 `-O0 -Wall -Wextra -Werror` で生成Cのビルドが成功し、両実行ファイルが固定の終了値33を返した。原本は `task-1.1/cli/`。
- `cargo fmt --check` と `cargo clippy --locked --all-targets -- -D warnings` は終了0。`cccc 1.8.0 --no-cache` は `src/modules.rs` の解析エラー0で、`load_file` の認知20→19、循環14→16。新設した `load_import` は認知3、循環6。対象Rust 2ファイルの最終計測は44関数、解析エラー0。原本は `target/standard-option-result/complexity/` と `task-1.1/verified/`。

独立CodexレビューはAPPROVED。差分、対象ファイルのハッシュ、REDと成功ログを確認した。探索の契約と標準宣言について1.1を完了とし、全構成の実行と非generic比較は後続タスクで検証する。
