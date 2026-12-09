# 1.1 内蔵加算を通常の呼び出しとして実行する

開始版は `473577d`。同梱 `std` の出所をloaderで記録し、そのmoduleを直接importするファイルに2引数の対象呼び出しがある場合に、通常のCytlus関数として内部moduleを追加した。結果は同じ `std.Option<T>` 宣言から得る。生成Cと評価順は通常の関数呼び出しの経路で処理する。

- RED。`cargo test --locked --test checked_addition` は新規2件が ``undefined function `checked_add` `` で失敗し、終了101。原本は `target/checked-addition/task-1.1/red/`。
- WindowsのPowerShell 7.7でMSYS2 UCRTをPATHの先頭に置き、`cargo test --locked --test checked_addition --test standard_option_result --test arithmetic_checks --test generic_types_contract` を実行した。新規2件と既存56件が成功し、終了0。`cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo build --locked` も終了0。原本は `task-1.1/verified/`。
- CLIで `task-1.1/cli/main.cyt` を変換した。`i8` の正常な和と上限・下限超過を確認し、gccとclangのC99/O0でhostedとfreestandingをビルドした。全4実行は終了42。両方の生成Cに停止入口はない。入力とcompilerのSHA-256、コマンド、終了コード、生成Cは `task-1.1/cli/`。
- `cccc 1.8.0 --no-cache` の共通5ファイルは994→1,008関数、解析エラー0。`resolve_callee` は認知10→14、循環12→15。新設 `type_checked_add` は認知10、循環10。新規ファイルを含む対象7ファイルは1,021関数、解析エラー0。原本は `task-1.1/verified/cccc-*.json`。

## Review Verdict

- VERDICT: APPROVED
- 独立Codexレビューで7ファイルの差分と原本を確認した。同梱moduleの識別、内部moduleの分離、通常呼び出しと評価計画への接続、公開APIのシグネチャ維持を確認し、修正必須の指摘はなかった。
- `tech.md` の未実装表記は3.1で同期する。型と診断の追加検査、全8型と32構成の実行は後続タスクで扱う。
