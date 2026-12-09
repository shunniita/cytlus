# Task 7 汎用関数の診断と公開コンパイル入口

開始版は `3ee844abd2df1b743dec3a96049887e47b1b4898`。検証対象は、この記録と同じコミットの実装とテスト。要件・設計・タスク計画のSHA-256を承認記録と照合した。タスク計画はチェック欄を未完了に正規化して照合した。

## 要件との照合

- 7.1。宣言時は原因Spanと発行規則、具体化時は具体化キー・原因Span・発行規則、再入時は拒否された具体化キーと再入呼び出しのSpanで重複を排除する。型の共有時も失敗した型の要求元をたどる。具体型は型引数の順に表示し、別モジュールの同名型はモジュール名で区別する。
- 7.1。拒否例は診断件数、主位置、メッセージの全文を固定した。同じ具体化を二度要求しても一件となり、同じ原因で失敗する別の具体化はそれぞれ報告する。別ファイルからの要求で始まる間接再入では、通常関数を経由する順と各呼び出しの位置を照合した。相互importはモジュール読込時の循環診断になるため、再入例はルートからモジュールを呼び、そのモジュール内で再入する構成とした。
- 7.2。`compile_with_profile` と `compile_program` で汎用関数の診断とC生成を接続した。汎用関数を宣言したまま呼ばないプログラムを両入口とCLIで受理し、汎用関数のC定義が出力されないことを確かめた。AST単体の検証では元のSpanを使う。ファイル・行・列の表示はソース情報を持つ両入口で照合した。
- `rg -n 'not yet supported' src` の7件はタグ付き共用体の既存テストの否定アサーション。汎用関数の暫定診断を発行する箇所は0件。

## 検証

Windows x86_64、rustc 1.100.0、GCC 16.2.0、Clang 23.1.3。検証時は `C:\msys64\ucrt64\bin` をPATHの先頭に置いた。ログと生成Cは作業ツリー内の `target/task-7/` にある。

| コマンド・対象 | 結果 |
|---|---|
| `cargo test --locked --target-dir target/task-7/cargo` | 終了0。1,632件成功。ログは `test-final.log`。 |
| `cargo clippy --locked --target-dir target/task-7/cargo --all-targets --all-features -- -D warnings` | 終了0。Clippy警告0。Cargoのユーザーディレクトリのパス解決警告は開始版にも出る。ログは `clippy.log`。 |
| `cargo fmt --check`、`git diff --check` | 終了0。 |
| `unused.cyt` とモジュール使用例 `modules/main.cyt` | hostedとfreestandingそれぞれで、GCC・Clang × C99 `-O0`・C17 `-O2` を実行。16構成でCのビルドと実行は終了0。コマンドと終了状態は `examples.log`。 |
| 公開API・CLIの拒否例 | 単独ソースの独立した誤り、複数要求、別具体化、間接再入を固定期待値に照合。CLIの拒否は両プロファイルで終了1、標準出力0バイト。 |
| 既存スナップショットの直接比較 | CLI出力と既存期待値の改行・末尾空白を正規化し、122件すべて一致。既存のスナップショットとE2E期待出力は差分0。ログは `snapshots.log`。 |

## 複雑度

`cccc 1.8.0 --no-cache` で変更前後の既存Rust 20ファイルを比較した。認知的複雑度の合計は2,204から2,236、循環的複雑度の合計は3,620から3,653、関数・クロージャは1,752から1,777。追加のRust 2ファイルは認知的33、循環的41、関数・クロージャ20。全計測が終了0、解析エラー0。データは `cccc-final-before.json`、`cccc-final-after.json`、`cccc-final-added.json`。

| 主な処理 | 認知的 / 循環的 |
|---|---|
| `check_instances` | 8 / 8 → 14 / 10 |
| `check_sizes` | 14 / 10 → 12 / 9 |
| `validate_for_compilation` | 4 / 3 → 3 / 3 |
| `TypeProvenance::report` | 追加 18 / 10 |

## Verification Result

- STATUS: VERIFIED
- CLAIM_TYPE: TASK
- CLAIM: Task 7.1〜7.2
- EVIDENCE: 承認済み仕様、上記の固定期待値、生成Cのビルドと実行、Rust全テスト、既存スナップショット、複雑度の比較。
- GAPS: `tests/run_compact.ps1` と `compare_baseline.ps1` は依頼どおり親作業で実行する。32構成の全体検証はTask 9の範囲。

- 本体リポジトリで `ca723d1` を単独検証した。`tests/run_compact.ps1` は終了0で全14段成功（Rust 1,632件）。`compare_baseline.ps1` は開始版 `d28c18c` との比較で両方とも終了0、210入力・1,260観測で差分0。

## PR #81のレビュー指摘に対する回帰確認

開始版は `15c51af`。Windows x86_64、rustc 1.100.0で `cargo build` 後に `target/debug/cytlusc` を実行し、以下を再現した。

| 入力 | 修正前 | 修正後 |
|---|---|---|
| 文字列を構造体のフィールドだけに含み、未使用の汎用関数を宣言する | 文字列型のC名がなくpanic、終了101 | 通常の型定義と具体化で追加された型定義の格納型を確認する。終了0で、汎用関数を加える前と生成Cがバイト単位で一致。具体化で初めて作られる構造体のフィールドにも文字列型を出力した。 |
| 予約名 `int` または `wrapping_in_generic` を宣言し、呼び出す | 拒否済みの呼び出しに評価計画の候補がなくpanic、終了101 | 宣言と各本体の診断を集約し、診断が0件の場合に評価計画を作る。通常経路と同じ宣言名の診断1件を1行4列に出し、終了1、標準出力0バイト。 |
| 汎用関数内の `g::<Owned>()` が返す `[U; 1]` がmove型を含む | 型引数位置と戻り値型の定義位置で同じ違反を報告 | 宣言時に確定する違反は、違反を生じさせる型引数の3行25列に既存の診断を1件出す。重複判定は同じ具体化・署名中の配列型の元の位置・診断規則で行う。別の具体化で初めて判明した違反は、要件9.2と設計の診断規則どおり、配列型の定義位置と要求元を報告する。終了1、標準出力0バイト。 |

`cargo test --test generic_function_diagnostics` で追加したCLI回帰をhostedとfreestandingの両方で確認した。`python tests/probe_unused_generic.py` は既存の全222入力を一時ディレクトリに複製し、各ファイルをルートとして未使用の汎用関数を足す前後の終了コードをhostedで比較する。開始版と修正版の両方で受理211件、拒否11件、終了コードの変化と追加のpanicは0件だった。

`cccc 1.8.0 --no-cache` で既存Rust 9ファイルを比較した。認知的複雑度の合計は768から783、循環的複雑度の合計は1,380から1,406、関数・クロージャは793から804。主な変化は `check_instances` の認知的14から21、循環的10から14。追加Python 1ファイルは認知的11、循環的11、関数2。全計測は終了0、解析エラー0。

`cargo test` は終了0で1,635件成功した。ログは作業ツリー内の `target/gf-test.log` にある。`cargo clippy --all-targets --all-features -- -D warnings`、`cargo fmt --check`、`git diff --check` は終了0。Cargoがユーザーディレクトリのパス解決について出す警告は開始版にも出た。`tests/run_compact.ps1` と `compare_baseline.ps1` は親作業での検証対象。

- 本体リポジトリで `53e32e8` を単独検証した。`tests/run_compact.ps1` は終了0で全14段成功（Rust 1,635件）。`compare_baseline.ps1` は開始版 `d28c18c` との比較で両方とも終了0、210入力・1,260観測で差分0。
