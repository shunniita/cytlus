# 無名関数と制御構文を組み合わせた検証

`074c6ed` は、起動関数・読み取り専用スライス・無名関数の統合版 `a7f2591` と、パターン束縛・ループ制御・複合代入・`let-else`・`errdefer` を含む `1c09420` を組み合わせたローカル版。コンパイラはこのコミットのソースで検証した。下記の最終試験では、名前衝突の入力に `MB_LEN_MAX` を使用した。

| 検証 | 結果 |
|---|---|
| 標準15段（Windows x64） | 初回の `tests/run_compact.ps1` は終了値1。Rust 2,267件、snapshot 124件、整数演算9,564件を含む14段は終了値0。残る hosted-entry 段では、新規入力の `INT_MAX` が従来の変数名規則で拒否されて2件失敗した。入力を `MB_LEN_MAX` に直し、同じ `tests/hosted_entry/run.ps1 -Compact` を再実行。58件すべて成功（終了値0）。|
| 起動と通常呼び出し | `CHAR_BIT` を分解する仮引数と `MB_LEN_MAX` を取り出す `let-else` を入れ子の無名関数で使用。GCC・Clang、C99/11/17/23、O0/O2の16構成で、通常呼び出し22・起動23を実測。|
| Resultと後始末 | `tests/result_errdefer/run_integration.py target/debug/cytlusc.exe --boundaries` が210件成功。うち28件は7つの新規ケースを両Cコンパイラ・両プロファイルで実行。内側のみがErrなら外側のエラー処理は動かず、両方がErrのときはそれぞれの処理が逆順に動いた。|
| 捕捉する時点 | 外側の変数を1→2→3と更新。内側の成功値10を記録し、後始末内で作った無名関数は3、前もって作った無名関数は2・1・1を読み、外側の戻り値はErr(-1)。|
| ループ・モジュール境界 | 無名関数内の `continue`・`break` と早期returnで、脱出するブロックの後始末を実行。別モジュールの汎用関数をエラー処理からだけ呼ぶケースで、Errのときだけ42を観測。未使用関数の外部シンボルを定義せずリンクできた。|
| 利用文書 | `result-errdefer/verification/task-5.1-docs.py` が掲載例を抽出し、実行・拒否16件すべて成功。|
| 片方の親との比較 | `a7f2591` の保存済み比較結果636条件で、終了値、標準出力、標準エラーが全件バイト一致。|
| もう片方の親との比較 | `1c09420` 側で照合済みのCLIと凍結入力245本×2プロファイルを比較。299件は全バイト一致。残りはhostedの起動部に限られ、i32が185件、Unitが6件。Unitは従来の定義・宣言の改名および5行の起動関数の追加を全出力に対して照合した。|

独立レビューは関数ごとの戻り型、ループと後始末の範囲、捕捉元の束縛、生成Cに必要な関数の保持を確認し、修正必須の指摘はなかった。`cargo fmt --all -- --check` は終了値0。ccccは変更に関わる21ファイル・2,065関数を計測し、解析エラー0件。統合時の空白検査に出た10行は、入力元とバイト一致する既存の設計書2件（compound-assignment と loop-control）に含まれている。

実行ログはこの作業ツリーの `target/combine/`、標準初回は `target/test-logs/20261128T071844087Z-35e0492643264a49b93d636b769229ed/`、再試験は `target/hosted-entry-task6/20261128T073503537221Z/` に保存した。各機能の正式承認は保留中。

## 個別機能の最終試験の取り込み

続いてループ制御の検証版 `9c2449a`、letパターンの検証版 `2bdd196`、複合代入の試験版 `090b858` と検証記録 `5f49e0a` を取り込んだ。コンパイラ、Cargo設定、標準試験の起動スクリプトは `074c6ed` と同じ内容である。試験コードを取り込んだ `846bbf8` では `cargo test --locked --offline --all-targets --no-fail-fast` が2,272件すべて成功。追加で実行した専用3群も、複合代入42件・letパターン49件・ループ制御28件が通った。記録は `target/combine/integrated-all-rust.log` と `target/combine/integrated-control-suites.log` にある。

- [ループ制御の26基準](../../loop-control/implementation-validation.md)
- [letパターンの23基準](../../let-patterns/implementation-validation.md)
- [複合代入の36基準](../../compound-assignment/implementation-validation.md)
