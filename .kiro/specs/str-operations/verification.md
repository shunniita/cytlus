# str-operations 検証記録

## Task 1.1 — 環境と基準版の固定

2026-12-22 実測。対象 checkout は `7519e8c069cadc5a4e0a7194a73dfa6679229372`。
基準は統合版 `ffe4857075591a0a278b90d4c71b0c2bab48be9c` を `git archive` で独立展開したソースであり、checkout の `src/`・`Cargo.toml`・`Cargo.lock` との差分は空だった。
仕様承認や後続タスクの完了判定とは別の、挙動を変えない直接検証である。

証拠ルート（後続タスクでも保持）:
`%USERPROFILE%/AI-Temp/work/str-operations-1.1-20261222-173740/`

| 保存物 | SHA256 |
|---|---|
| `baseline/windows/cytlusc.exe` | `E4D77EC0D10BABFE7F2A7CF403400832B28CF3514C219D537FCE954EAC1EBD30` |
| `baseline/linux/cytlusc` | `7FB06B926A1351DD487AC5ADA70BD9AF210BE3EF8198583E241720CD4821B6F6` |
| `source.tar` | `28CA18D27BD333E58C6533A0213C359192DDC1BBBB169DF8B7E6BD9E6A3EF45A` |

両バイナリは `cargo build --release`（各終了値0）で別々に生成した。ビルド用 `source/target/` と上記保存コピーを区別し、比較では保存コピーを使う。完全ログは `windows-build.log`・`linux-build.log`、終了値は同名 `.exit` に保存した。WSL ではログインシェルで既存の Cargo PATH を取得する。

### 環境

| ツール | Windows | WSL Ubuntu 26.04.1 LTS / x86_64 |
|---|---|---|
| Rust / Cargo | 1.100.1 / 1.100.1、x86_64-pc-windows-msvc | 1.100.1 / 1.100.1、x86_64-unknown-linux-gnu |
| Python | `%USERPROFILE%/.local/bin/python3.exe` 3.14.7 | python3 3.14.4 |
| PowerShell | 7.7.1 | 7.7.0 |
| GCC | MSYS2 ucrt64 16.2.0 Rev7 | 15.2.0 |
| Clang | ucrt64 / clang64 とも23.1.6 | 未導入（command not found） |
| MSVC | cl 19.44.35230、ツールセット14.44.35207 | 対象外 |

詳細は `windows-tools.log`・`linux-tools.log`・`msvc-version.log`。Windows の検証PATHは `C:/msys64/ucrt64/bin;C:/msys64/clang64/bin` を先頭に追加した。Python の一般名は環境により実体が異なるため、Windowsケース実行は上記実体を明示する。

空の `int main(void) { return 0; }` を各サニタイザーでビルドし、成功時だけ実行した。

| 構成 | ASan build/run | UBSan build/run |
|---|---|---|
| Windows ucrt64 GCC | 1 / 未実行（libasan欠落） | 1 / 未実行（libubsan欠落） |
| Windows ucrt64 Clang | 1 / 未実行（runtime thunk欠落） | 0 / 0 |
| Windows clang64 Clang | 0 / 0 | 0 / 0 |
| Windows MSVC | 2 / 未実行（ASan runtime thunk lib欠落） | このツールでは試行対象外 |
| Linux GCC | 0 / 0 | 0 / 0 |
| Linux Clang | 127 / 未実行（コンパイラ未導入） | 127 / 未実行 |

完全ログは `*-address-build.log`・`*-undefined-build.log` と成功構成の `*-run.log`、Windows集計は `windows-sanitizers.json`。MSVCの実行試行は成果物がなく9009であり、サニタイザー実行成功には数えない。これは環境可用性の確認であり、文字列操作の境界検証や検出能力の検証は後続タスクで行う。

### 名前付き定数と移動検査

`cases.py` は基準CLIへ渡す入力、生成C、標準エラー、終了値を保存する。`const K: i32 = 1` を読む本体と、`let mut x: i32 = 0; x = K;` を行う本体について、通常関数・実体化した汎用関数・呼び出される無名関数の3種類を実行した。

各組合せで move 型 `Handle` を `eat(h); eat(h);` と二重消費する入力は終了値1かつ `use of moved value`、生成Cなし。2回目の消費だけを取り除いた正例は終了値0かつ生成Cあり。Windows・Linuxとも12/12成功した（各6拒否・6受理）。完全な入力は `regular-*.cyt`・`generic-*.cyt`・`closure-*.cyt`、診断とSHA256は `windows-cases.json`・`linux-cases.json`、生成結果は各プラットフォーム接頭辞の `.c`・`.stderr`。

既存の `tests/move_types.rs::named_constants_do_not_disable_ownership_checks` も Windows全試験およびLinux対象実行で成功した。同試験は定数の読み取り・直接代入を含む8本体×3種類について正例と拒否例を検査し、拒否診断の件数1と正確なspanを照合する。

### 品質ゲートと適用範囲

| コマンド | 対象 | 終了値 / 証拠 |
|---|---|---|
| `cargo fmt --check` | checkout 7519e8c / Windows | 0 / `windows-fmt.log`・`.exit` |
| `cargo clippy --all-targets -- -D warnings` | 同上 | 0 / `windows-clippy.log`・`.exit` |
| `cargo test` | 同上 | 0 / `windows-test.log`・`.exit` |
| `cargo test --test move_types named_constants_do_not_disable_ownership_checks -- --exact` | ffe4857 archive / Linux | 0、1 passed / `linux-targeted.log`・`.exit` |

Windowsの3ゲートは直列実行。Linux対象試験はWindows完了後に直列で再確認した。Linux全標準検証と1,191入力×2環境の固定比較は本タスクでは実施せず、Task 1.2以降に残す。初回のPython呼出しとWSL非ログインシェル呼出しは環境PATHで失敗し、実体指定・ログインシェルで修正して上記成功を得た。

対応する契約は要件1.6・4.1・8.2、設計 Testing Strategy 1–2。本タスクは借用文字列の保護処理を実装せず、前提となる既存move検査と環境を固定する。変更はこの検証記録のみで、REDおよびコード複雑度測定は非挙動変更・コード変更なしのため対象外。

## Task 1.2 — 既存入力と段階別期待の固定（2026-12-22）

Task Brief: 内部リンケージ変更後の埋込入力・依存を復元して終了値・診断・生成C・ヘッダーの全バイトを照合し、Task 2.2 / 2.4 の許容変更と独立した新規受理の期待を先に固定する。対象は要件6.1・7.4・8.1・8.2・8.3、設計 Testing Strategy 1。

`tests/str_operations/compat.py` と同ディレクトリの README を追加した。基準 `tests/c_internal_linkage/compat/after.json.gz` の SHA256 は `b79831b797c478938c3eb132f3c8f286a4cf254e778cbde21176df1cdfdc6981`。1,196ファイル、1,191入力×hosted/freestandingの2,382観測、受理1,680件、ヘッダー319件を固定する。旧Runnerと同じ344観測でヘッダーを要求し、拒否25件でヘッダーが出ないことも比較する。復元は既存Runner、読み込みは `load_inventory(path=...)` を再利用し、実行結果は標準出力・診断・ヘッダーとも生バイトで取得する。既存scratchの古いヘッダーを実行前に除去する。

Task 1.2は全件不変。Task 2.2では `tests/char_type/compat/docs/blocks/STD/007.cyt` の両profileだけをOrd拒否から受理へ切り替え、残り2,380件を不変とする。Task 2.4は追加0件で同じ期待を維持する。基準の for-each 拒否は `Box<i32>` の走査のみで、設計が示す `range_foreach.rs` の文字列拒否はRust内部試験のため基準外。基準のファイルに `strview` の綴りはない。新規受理時のC内容制約と、元入力の終了値0および `selected == first` で「先」の選択を観測する追加プローブを実装した。文字列の新規受理そのものはTask 2.2以降の検証対象であり、今回の基準では拒否を維持する。

証拠フォルダーは `%USERPROFILE%/AI-Temp/work/str-operations-1.2-20261222-compat/`。保存コンパイラは Task 1.1 の `baseline/windows/cytlusc.exe` と `baseline/linux/cytlusc` を使用。WindowsはPython実体とUCRT64/Clang64のPATH、Linuxは `wsl -d Ubuntu bash -lc` を使い、全比較を直列実行した。

| 検証 | 結果とログ |
|---|---|
| `python3 tests/str_operations/compat.py <saved-compiler> --through 1.2 --scratch <evidence>/windows` | exit 0、2,382件、差分0。`windows.log`、`windows.exit`、`windows/{summary,observations}.json` |
| WSLの同じ比較（`run-linux.sh`） | exit 0、2,382件、差分0。`linux.log`、`linux.exit`、`linux/{summary,observations}.json` |
| `python3 tests/str_operations/compat.py --self-test --scratch <evidence>/self-test` | exit 0、正常2,382件受理、1バイト変更・観測欠落・終了値変更など9,847負例検出。`self-test.log`、`.exit` |
| `python3 -O ... --self-test ...` | 意図したexit 1。assert無効化による偽成功を明示的に拒否。`optimized-python.log`、`.exit` |
| `check_integer_oracle.py`（証拠フォルダー内） | exit 0。整数minの同形入力を両profileで生成し、C内容4tokenの実在と削除8件の検出、元入力と選択値プローブのC実行4件exit 0を確認。`integer-oracle.log`、`.exit`、`integer-oracle/*.run.json` |
| `cccc --no-cache --table tests/str_operations/compat.py` とJSON出力 | exit 0。file_count=1、function_count=10、parse_error_count=0。self_testは認知17/循環10、mainは認知14/循環12。`cccc-table.log`、`cccc.json`、各`.exit` |
| `git diff --check`、追加2ファイルのLF・末尾改行 | 成功 |

Rustソースの変更はなく、Task 1.1の同一Rustに対するWindows `cargo fmt --check`・`cargo clippy --all-targets -- -D warnings`・`cargo test` の完全ログを再利用する。言語動作を変えない比較ハーネスの追加のためコンパイラ挙動のREDは対象外。比較器の失敗側は上記の破損・欠落負例で確認した。基準版と内部リンケージ変更後記録との差は両OSで0件であり、PR #15に起因する追加差分はなかった。

ヘッダー要求条件を既存Runnerと一致させた後に全比較を再実行した。WSLの初回ラッパーでは終了値ファイルが空になる引用問題があったため、実ファイルの `run-linux.sh` で最終再実行し、明示的なexit 0を保存した。基準の再生成・tasks.mdの変更・コミット・承認状態の変更は行っていない。

## Task 1.3: ループ更新式の後始末 frame 復元（2026-12-22）

対象版は `5a86aee` に今回の差分を加えたもの。Task 1.3 の全項目、要件4.1・4.3・4.5、設計の `for` 更新式（138行）と Testing Strategy 2 のうち、この段階で必要な既存deferの前提修正を対象にした。借用文字列そのものの実装・公開は含まない。

`MoveFlow::check_loop` の通常終了経路と各continue経路で、経路固有の所有状態を設定した直後、更新式の検査前に入口の `frames` だけを復元する。所有状態は復元しない。回帰試験はcontinueと別経路return、通常終了と別経路return、両更新経路が共存する本体を使い、更新式で外側deferの保護対象を消費すると `cannot move a value protected by defer` が正しい位置に1件だけ出ることを確認する。正常な再初期化は通り、本体で移動した値は更新式と次周回本体で引き続き拒否する（更新式、本体の順に2件、文言・spanも照合）。

証拠は `%USERPROFILE%/AI-Temp/work/str-task13-20261222-loop/`。`cargo test --test move_types loop_update_` の実装修正前REDはexit 101（`red.log`）。主たる保護試験は誤受理ではなく、期待した保護診断1件に対し `use of moved value` 2件（span 721..722、743..744）が出た失敗だった。別の所有状態試験の初版は次周回本体の診断を数え忘れて1件を期待していたため、独立に更新式と次周回本体の2件へ訂正した。この期待値訂正と、defer保護の挙動修正は区別する。

WindowsのUCRT64/Clang64をPATHへ指定した `cargo test --test move_types` は77件成功、exit 0（`green.log`）。初回はPATH不足によるCコンパイラ実行失敗1件があり、環境を指定した再実行で解消した。`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` はexit 0（`fmt.log`、`clippy.log`）。

`cccc` 1.8.0で同じ2ファイルを変更前後に `--no-cache --table` とJSONで測定した。両方exit 0、file_count=2、function_count=300→302、parse_error_count=0。`check_loop` 自体は認知0/循環1、内部closureは38/14で前後不変。新規試験 `loop_update_restores_outer_defer_frames_after_return` は1/2、`loop_update_preserves_path_ownership_and_allows_valid_updates` は3/3。全体の認知680→684、循環796→801（`cccc-before.json`、`cccc-after.json`、`cccc-after-table.txt`）。制御分岐は増やしていない。
### Task 1.3 統合検証の結果

| 検証 | 実測結果・証拠 |
|---|---|
| Windows `pwsh -NoProfile -File tests/run_compact.ps1` | exit 1。Rust群は3,509成功・2失敗、他の全群は成功。完全ログは `target/test-logs/20261222T090540651Z-839383bab8f7416e809db2c460f96074/`、外側ログは証拠フォルダーの `compact.log` |
| 必要範囲の再試験 `cargo test --test unit_type_arguments unit_chain_` | exit 0、2成功。`unit-rerun.log`、`unit-rerun.exit` |
| 現在のWindows compilerとの固定比較 `compat.py <current compiler> --through 1.2 --scratch <evidence>/windows` | exit 0、2,382観測、差分0。`build-windows.log`、`compat-windows.log`、`windows/summary.json`、各exitファイル |
| 同じ差分をWSL Ubuntuでビルドし固定比較 | exit 0、2,382観測、差分0。`build-linux.log`、`compat-linux-rerun.log`、`linux-rerun.exit`、`linux/summary.json` |

compactのRust失敗は既存 `tests/unit_type_arguments.rs:1958` の `record_chain_depth` における `depth.txt` 書き込みのPermissionDenied（OS code 5）だった。既存の出力を削除・変更せず、`CYTLUS_UNIT_TEST_OUTPUT` を証拠フォルダーの新規 `unit-output` に設定し、失敗した `unit_chain_depth_and_order` と `unit_chain_propagation_and_trap` の2件だけを再試験して成功した。成功済みの全範囲は再利用する。compact自体のexit 1を全体exit 0と読み替えない。Rust検証にはcompact内の `cargo test --all-targets --no-fail-fast` を使用した。

固定比較はWindows→WSLの順に直列実行した。WSLの `CARGO_TARGET_DIR` は証拠フォルダー内 `linux-target` に分離。初回WSLラッパーは変数参照の引用処理で実行パスが `/debug/cytlusc` となりFileNotFoundでexit 1になったため、ビルド済みcompilerの絶対パスを使って比較だけを再実行した。最終結果は両環境とも差分0。基準・期待値は再生成していない。

`git diff --check` と変更3ファイルのLFを確認。tasks.md、spec.json、承認状態を変更せず、コミットも作成していない。設計138行はcontinue経路のみを説明しているが、承認済みTask 1.3の指定に従い、同じ問題を持つ通常終了経路にも入口frameの復元を適用した。

## Task 2.1 等値と順序の比較処理の分離

基点 `d33136c`。要件7.2、7.3、8.2、設計の補助関数表 `compare`、比較と `Ord`、既存出力の維持、Testing Strategy 1を確認した。`src/codegen/strings.rs::order_helper` は `unsigned char` の先頭から最初の相違まで比較し、一致した接頭部分だけなら長さで負・0・正を返す。`memcmp`、ロケール、正規化、大文字小文字変換は使わない。既存 `string_support` の本文・順序・名前割り当ては変更していない。

Task 2.1の範囲では新helperを `#[cfg(test)]` に限定した。公開CLI・ライブラリの順序比較や `Ord` は有効化しない。Task 2.2で名前・到達性・型検査・生成を接続する際にこの制限を外す。左右の式の評価順序はその統合タスクの対象であり、本試験は値として受け取った左右のバイト比較を検証する。

`src/codegen/strings_order_tests.rs::order_helper_compiles_and_runs` は生成helper実体を独立したCハーネスに挿入し、12組の固定期待符号を左右入れ替えも含め24回検証する。空・同値・接頭部分・NUL後・0x7F/0x80・0x7F/有効UTF-8先頭・複数バイト文字・合成済みと結合文字・大小文字を含む。WindowsでGCCとClangの両方に `-std=c99 -pedantic-errors -Wall -Wextra -Werror` を指定し、hostedとヘッダーなしのfreestanding（`-ffreestanding`）でコンパイル・実行成功。通常のテスト実行では利用可能なGCC/Clangを使用し、どちらもなければ失敗する。ここでのfreestanding検証はCハーネスであり、公開Cytlus入力による統合試験はTask 2.2で行う。

証拠フォルダー名は `str-order-21-20261222`（外部の一時作業領域）。以下はすべてWindowsの実測。

| 検証 | 結果とログ |
|---|---|
| RED `cargo test order_helper_compiles_and_runs` | exit 101。未実装 `order_helper` のE0425、`red.log` |
| GREEN 同試験 | exit 0、`green.log`。最終ケースは全体の `test.log` でも成功 |
| `cargo fmt --all --check` | exit 0、`fmt.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0、`clippy.log` |
| `cargo test` | exit 0、`test.log`。`CYTLUS_UNIT_TEST_OUTPUT` を新規 `unit` に指定 |
| `cargo build` | exit 0、`build.log` |
| `python3 tests/str_operations/compat.py <current compiler> --through 1.2 --scratch <evidence>/compat` | exit 0、2,382観測・差分0。`compat.log`、`compat/summary.json`。等値専用・順序比較拒否を含め全観測バイト一致。期待値の再生成なし |
| `cccc --no-cache --table` とJSON | 両形式exit 0、`cccc-before.*`、`cccc-after.*` |

`cccc` 1.8.0、解析エラー0。既存 `strings.rs` はfunction_count 14→15、認知合計7→7、循環合計27→28。追加 `order_helper` は認知0/循環1（C本文はRustの文字列なのでこの値はRust emitterの計測）。新規試験は認知15/循環10、内部closure込み循環14。変更後はfile_count=2、function_count=20、parse_error_count=0。既存 `string_support` は認知4/循環5のまま。変更前には新規試験ファイルが存在しないため、既存ファイルの前後と新規ファイルの値を区別した。

索引世代 `2026-12-22T03:46:05Z` はreadyだが `strings.rs` のcoverage freshnessはmetadata_changedだったため、該当ソース全体を直接読んで補った。`git diff --check` と変更ファイルのLFを確認。tasks.md・spec.json・承認記録は変更せず、コミットも作成していない。今回のコードと設計の食い違いはない。compact・WSLの再実行はこのタスクでは行っていない。

## Task 2.2 — 順序比較と Ord の公開接続（2026-12-22）

対象は `fe2474b2826895fd984de1413f95be1d39261443` に対する作業差分。要件7.1〜7.4・8.2、設計「C補助関数」「5. 比較と Ord」「6. 既存出力の維持」、Testing Strategy 1 に照合した。借用文字列と文字走査は後続タスクの範囲。

`StringComparison::{Equality, Ordering}` を位置とともに記録し、型判定、補助関数の名前割当、保持する本体の需要、C生成で共有する。順序演算は既存の左右評価計画で退避し、既存の符号なしバイト比較を呼んで0と比較する。等値だけの出力と既存補助関数の本文・順序を維持する。

`src/codegen/string_comparison_tests.rs` は以下を検証する。

- 空、接頭部分、NUL後、0x7Fと多バイト、合成済みと結合文字の順序。
- 利用者の `T: Ord` と `std.min`・`max`・`clamp` の明示・推論。標準関数の各戻り値を上下両方向の比較で期待値に限定する。
- 左右の副作用を1回ずつ順番に実行し、左辺の `?` が返却した場合は右辺を呼ばない。
- 利用者の `cytlus_str_compare` と補助関数の名前衝突、順序だけの入力に等値補助関数を出さないこと、未使用順序比較を保持しないこと。
- hosted/freestanding の双方を利用可能なGCC・Clangで `-std=c11 -pedantic-errors -Wall -Wextra -Werror`（freestandingはさらに `-ffreestanding`）でコンパイルし終了値0。今回は両コンパイラの4構成すべて成功。

`tests/string_literals.rs` は従来の順序比較拒否を切り替え、異なる型との順序比較を診断1件・メッセージ・演算子位置で拒否する。`docs/LANGUAGE_SPEC.md` の Ord 一覧・文字列の演算表と禁止記述、`docs/GENERIC_FUNCTIONS.md` の Ord 一覧・比較規則、`docs/STD.md` の str 拒否例を更新した。STDのstr例は実行結果を検査する受理例に変更し、Ordの拒否例には引き続きboolを使う。boolの診断位置・件数・順序も文書検査で照合した。

証拠は外部作業フォルダー `str-task22-20261222` 以下。公開文書には個人の絶対パスを含めない。

| 検証 | 結果・証拠 |
|---|---|
| RED `cargo test --lib string_ordering_public_runtime_and_demand` | 基準版のソースに正式ロード・解析経路の受け入れ試験を当ててexit 101。strの順序比較・Ord拒否。`red-final.log`。測定後に作業差分を復元 |
| GREEN `cargo test --lib string_comparison_tests` | exit 0、2試験成功。`green-final.log` |
| `cargo fmt --all --check` | exit 0、`fmt.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0、`clippy.log` |
| `cargo test` | 最終版exit 0、`test-verified.log`。`CYTLUS_UNIT_TEST_OUTPUT` は新規 `verified-unit` |
| `cargo build` | exit 0、`build.log` |
| `python3 tests/run_docs.py` | exit 0、20/20チェッカー成功、`docs.log`。Python 3.14.7の実体で実行 |
| `python3 tests/str_operations/compat.py <current compiler> --through 2.2 --scratch <evidence>/compat` | exit 0、2,382観測・想定外差分0、`compat.log` と `compat/summary.json`。事前列挙した2観測のみ新規受理。期待値の再生成なし |
| `cccc --no-cache --table` とJSON | exit 0、`cccc-before.*`・`cccc-after.*`・`cccc-final.*`。型・既存試験の基準ソースは `baseline-sources` と `cccc-baseline-remaining.*` |
| LF・BOMと `git diff --check` | exit 0、`lf.json`。変更内容はLF、BOMなし |

`cccc` 1.8.0、最終Rust対象9ファイル・1,471関数・解析エラー0。主要5ファイルは1,359→1,369関数。変更した主要関数の認知/循環は `finish_infix` 31/30→34/31、`render_infix` 7/7→9/10、`string_support` 4/5→5/6。`build_with_entry_plan` 36/24、`generate` 18/26、`order_helper` 0/1は不変。比較記録の取得・判定は0/1。新規試験は `string_ordering_public_runtime_and_demand` 6/4、`string_comparison_helpers_follow_only_kept_kinds` 3/3。C本文はRust文字列なのでRust側指標からCの複雑度は評価しない。

初回の全Rust試験では既存move試験のログ書込みがOSのアクセス拒否で失敗したが、同じ公開checkoutでの最終実行は全件成功。追加拒否試験の位置指定が戻り型の矢印にも一致したため、比較式を目印に限定し、期待する演算子位置を保持したまま最終実行で成功した。

索引世代は `2026-12-22T03:46:05Z`。対象の変更済み・未追跡範囲は直接ソースを読んで補完した。今回の実測はWindowsのみ。WSL、標準compact、feature全体の承認はこのタスクの判定に含めない。タスクのチェックボックス・承認記録・固定比較の期待値は変更していない。

## Task 2.3 — 文字を順に復号する（2026-12-22）

対象は `e30bf19` に対する作業差分。要件6.1・6.2・8.1、設計の補助関数表 `next_char(value, index)`、既存出力の維持、Testing Strategy 4 に照合した。`next_char_helper` は妥当なUTF-8の文字位置を前提に `u32` を返し、添字を文字幅だけ進める。長さによる呼び出し判定は呼び出し側の契約とし、検証・ヒープ確保・標準入出力・ロケールへの依存を補助関数へ追加していない。Task 2.4 まで `cfg(test)` 内だけに置き、公開経路へは接続していない。

`strings_next_tests.rs` は Rust の `char::from_u32` と `char::encode_utf8` から全1,112,064スカラー値の独立した入力・期待値を作る。各文字の前にASCIIを置き、先頭と次の位置の復号値、各呼び出し後の添字、末尾到達を照合する。NUL・結合文字・4バイト文字を含む。各入力は保護ページの直前に配置し、末尾の次はアクセス不能とした。補助関数へ独立に1バイトの読み越しを注入したnegative controlは、WindowsでACCESS_VIOLATION（-1073741819）、WSLでSIGSEGV（-11）になることを確認する。POSIX試験ではcore dumpを無効化する。利用可能なGCC/Clangで試験し、どちらもなければ失敗する。

証拠は外部作業フォルダー `str-task23-20261222` 以下に保存した。

| 検証 | 結果・証拠 |
|---|---|
| RED `cargo test --lib next_char_all_scalars_and_guard_page` | exit 101。実装前の `next_char_helper` 未定義。`red.log` |
| GREEN 同上 | exit 0。Windows GCC/Clang × hosted/freestandingの4構成。`green.log`、最終強化版 `green-final.log` |
| `cargo fmt --all --check` | 最終版exit 0。`fmt-final.log` |
| `cargo clippy --all-targets -- -D warnings` | 最終版exit 0。`clippy-final.log` |
| `cargo test` | exit 0。`test.log`。補助関数の最終版に対応。試験のOS移植・negative control終了値の強化後は上記focused試験を再実行 |
| `cargo build` | exit 0。`build.log` |
| 固定比較 `compat.py <current compiler> --through 2.2 --scratch <evidence>/compat-final` | exit 0。2,382観測・想定外差分0。`compat-final.log` と `compat-final/summary.json`。MSYS UCRT Python3実体で実行。初回shim経由の引数処理失敗は `compat.log` に分離 |
| WSL Ubuntu GCC、hosted/freestanding | exit 0。同一生成C・全スカラーoracle、negative control両方SIGSEGV。`wsl.log`、`wsl-check.sh`。Rust全試験や標準compactのWSL実行は今回の対象外 |
| `cccc --no-cache --table` とJSON | 両方exit 0。`cccc-before.*` と `cccc-after.*` |
| LF・BOMと `git diff --check` | 変更内容はLF、BOMなし。diff check成功 |

`cccc` 1.8.0。既存 `strings.rs` は16→17関数、認知合計8→8・循環合計30→31。新規 `next_char_helper` は認知0・循環1（生成するC本文はRust文字列なので、これはRust emitterの指標）。追加試験関数は認知11・循環6、closure込み循環9。変更後の2ファイル全体はfile_count=2、function_count=21、parse_error_count=0。新規試験ファイルは変更前に存在しないため、その変更前計測値はない。

索引世代 `2026-12-22T03:46:05Z` はreadyだが、対象 `strings.rs` はmetadata_changedだったため全体を直接読んで補完した。未使用時の出力は固定比較で維持を確認。今回のコードと設計の食い違いはない。tasks.md・spec.json・承認記録・固定期待値を変更せず、コミットを作成していない。標準compactはこの段階では実行していない。

## Task 2.4 — str の for 走査（2026-12-22）

基準はクリーンな `a4bfedf778e7b42396788c075f52d14bbe25e90a`。要件6.1・6.2・6.3・8.1・8.2、設計「4. 走査」「6. 既存出力の維持」、Testing Strategy に照合した。`ForEachSourcePlan::Text` に str の記述子と符号付き i64 添字の一時値を持たせ、入力式を1回評価して退避する。`while (index < len)` で既存の復号補助関数を呼び、char を束縛する。配列と同じ `enter_loop`・`emit_block_body`・`finish_loop_body`・break target の経路で後始末を行う。補助関数の名前割当てと出力は、文字列の走査がある本体と、実際に残す本体をそれぞれ調べる。

`string_iteration_tests.rs` は公開ライブラリの読込・検証・到達性・生成を通す。入力はリテラル・変数・関数結果、空、NUL、1〜4バイト文字、結合文字、変数の再代入後も同じ入力を走査すること、汎用関数、入れ子、早期 return、反復元の `?` による早期脱出を含む。continue・途中の break・return では defer の順序と回数を C 側の独立したカウンターで照合し、期待違反は exit 78 にする。復号補助関数との利用者名の衝突、未使用関数の走査から補助関数を出さないことも検査する。言語仕様の for・文字列・未対応機能を更新し、新しい実行例の本文を文書から直接抜き出して同じ試験で実行する。既存の for 見出しはリンクを維持するため変えていない。

証拠は外部作業フォルダー `str-task24-20261222` 以下に保存した。

| 検証 | 結果・証拠 |
|---|---|
| RED `cargo test --lib string_iteration_public_runtime_and_demand` | exit 101。実装前の6か所の str 走査を `for-each requires a fixed-length array or an integer range` で拒否。`red.log` |
| GREEN `cargo test --lib string_iteration` | exit 0、2試験。GCC・Clang × hosted・freestanding を C11・pedantic-errors・Wall・Wextra・Werror で実行。`green-final.log` |
| `cargo test --lib range_foreach` | exit 0、20試験。`range-lib.log` |
| `cargo test --test range_foreach_codegen --test iterator_for --test loop_control` | exit 0、対象3群すべて成功。`focused.log` |
| `cargo fmt --all --check` | exit 0。`fmt.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0。`clippy.log` |
| `cargo build` | exit 0。`build.log` |
| 固定比較 `compat.py <current compiler> --through 2.4 --scratch <evidence>/compat` | exit 0、2,382観測・想定外差分0。`compat.log`・`compat/summary.json`。期待値の再生成なし |
| `python3 tests/run_docs.py` | exit 0、20/20 checker 成功。`docs.log` |
| 公開 CLI の文書例・生成 C の sanitizer 実行 | exit 0、18コマンド。文書例は GCC・clang64 Clang の厳格な警告設定で両出力を実行。文書例と上記ライブラリの生成 C を clang64 Clang の ASan+UBSan・fno-sanitize-recover=all で両出力実行。`public_checks.py`・`public-checks.log`・`public-checks/commands.json` |
| `cccc --no-cache --table` と JSON | exit 0。`cccc-before.*`・`cccc-baseline.*`・`cccc-after.*`。基準ソースは `baseline/` に保存 |
| LF・BOM・`git diff --check` | exit 0、変更11ファイルはLF・BOMなし。`source-state.json` |

`cccc` 1.8.0、既存変更対象9ファイルは1,166関数・解析エラー0、追加試験込み10ファイルは1,175関数・解析エラー0。変更関数の認知/循環は `generate_range_foreach` 7/7→8/8、`string_support` 5/6→6/7、`foreach_plan` 1/3→1/4、`foreach_requests` 1/3→1/4、`check_header` 6/8→6/9、`array_type` 5/4→5/5。新規試験は各6/4。補助関数本体は既存のままで、Rust指標は生成C本文の複雑度を表さない。

索引世代 `2026-12-22T03:46:05Z` は ready だが対象は metadata_changed または not_tracked のため、実ソースで補完した。無効な走査元の既存診断 `for-each requires a fixed-length array or an integer range` は str と既存イテレータを列挙しない表現だが、固定比較で既存の拒否入力の診断を維持するため変更していない。これは許可される走査元の網羅的な一覧としては読めない。

Windows 標準 `pwsh -NoProfile -File tests/run_compact.ps1` は20:10 JSTに開始。新規の `compact-unit` を `CYTLUS_UNIT_TEST_OUTPUT` に指定し、他の検証と競合させず実行している。結果は下に追記する。WSL実行、feature全体の判定、PR作成・承認・タスクのチェックは今回の実装担当の判定に含めない。

標準 compact の最終結果は exit 0、全32群成功、失敗・スキップ0。Rust は3,518試験成功・ignored 0。snapshot 136件、算術9,564件、GCC・Clang の通常/O2 E2E各136件、C23各2件、MSVC E2E136件・算術4,782件を含む。Cバッファ・文字列はGCC/Clang 112件とMSVC 28件が成功した。標準出力・書式付き出力・入力も各18件成功。`compact.log`・`compact.exit` と、リポジトリ内 `target/test-logs/20261222T111023073Z-2f5131c3339f4f4c8323c4cd5af3b92d/` に全ログを保存した。最終確認でも実装と文書例の11ファイルの内容ハッシュは対象試験・固定比較・文書検査の時点から変わっていない。


## Task 3.1 — 借用型の宣言位置と公開前の共通検査（2026-12-22）

対象版は `feat/strview` の `53d7103f19d40ffa71fe8b20250d02aea337ad85`。要件5.1・5.2・5.3・5.6・5.7・5.8、設計「1. 型 strview と使える位置」とタスク冒頭の公開前制限に照合した。`ResolvedType::StrView` を追加し、`primitive_type("strview")` で解決する。通常の型解決と汎用宣言の型解決が共通の `TypePosition::allows_strview` を呼び、通常関数・汎用関数・メソッドの値渡し仮引数だけを許す。`mut` は既存の不変仮引数の検査で拒否する。予約名判定とモジュール名判定へ追加し、大きさの下限は str と同じ9とした。型表示とC型の分岐も新しい型を明示して扱う。借用値の式としての扱い、転送、貸出の検査、公開有効化は後続タスクに残る。

共通の構文解決完了時に、読み込んだ全ソースを対象に `if let`、組み込みの `strview`、`std.SubstrError` を検出し、`borrowed string features are not yet available` で拒否する。専用診断があれば、未実装構文による構文診断に代えて返す。候補語のないファイルは走査せず、候補のあるファイルは既存の字句解析器で3トークンだけ先読みする。文字列・コメントは名前として扱わず、フィールド名と `obj.std.SubstrError` のようなフィールド列も除外する。内部試験は Parser と validated の意味解析へ直接進むので、この公開制限を通らず実際の StrView の型位置を検査する。

内部試験は通常・汎用・メソッドの受理、25種類の未使用宣言での拒否、可変仮引数、予約名、モジュール名を確認する。位置制限の拒否は文言・span・件数を完全一致で照合する。公開試験は3機能の単独・全組合せ、未使用の汎用関数・field・式だけの言及を、rootと未使用のimport先、hosted/freestandingで確認する。CLIの40入力について終了値1・C出力なし・整形済み診断の完全一致を検査し、ライブラリの単一入力・モジュール入力・ヘッダー付き入力でも診断の文言・位置・件数・順序を照合する。合法な文字列・コメント・field名の入力は両profileで受理した。

証拠は外部作業フォルダー `str31-20261222-decl` に保存した。

| 検証 | 結果・証拠 |
|---|---|
| RED `cargo test --lib strview_parameter_declarations` | exit 101。`fn accept(t: strview) {}` の内部意味解析が受理されない。`red.log`。初回のPython shimによる0件実行はREDに数えず、実体指定後の1件の失敗を保存 |
| 内部対象試験 `cargo test --lib strview_` | 最終版は全Rust試験に含まれ5件成功。対象試験の途中結果は `targeted.log` |
| 公開対象試験 `cargo test --test str_operations` | 全組合せを含む最終版は全Rust試験に含まれ2件成功。追加前の対象試験は `public.log` |
| `cargo fmt --all -- --check` | exit 0。`fmt.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0。`clippy.log` |
| `cargo test` | exit 0。3,525件成功・失敗0・ignored 0。新規 `full-test-output` を `CYTLUS_UNIT_TEST_OUTPUT` に指定し、Windows GCC/ClangのPATHを設定。`test.log` |
| `cargo build` | exit 0。`build.log` |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` | exit 0。2,382観測・想定外差分0。MSYS UCRTのPython3実体を使用。`compat.log`・`compat/summary.json` |
| `cccc --no-cache --table` とJSON | 前後ともexit 0。`cccc-before.*`・`cccc-after.*` |
| LF・BOM・`git diff --check` | 変更したRust12ファイルはLF・BOMなし、差分検査exit 0。`source-state.json` |

`cccc` 1.8.0、同じ設定で変更前HEADの10ファイルと変更後12ファイルを測定した。関数数2,623→2,642、解析エラー0。変更関数の認知/循環は `resolve_named` 10/11→13/13、汎用の `bind_named` 31/22→35/24、構文完了の `finish` 2/2→3/3、`primitive_type` 1/26→1/27、`array_type_candidate` 2/15→2/16。`object_size_lower_bound` 2/15、`is_reserved_module_name` 1/6、`is_reserved_type_name` 0/1、`c_base_type` 3/19、型表示の `render` 0/1、`assert_value_type` 9/8は前後同値。新規 `allows_strview` は0/1、`gated_span` は3/9、公開制限の `diagnostics` は14/7。公開経路を組み合わせて検査する新規試験は27/9で、関数内部のclosureもJSONに記録している。

索引世代 `2026-12-22T03:46:05Z` はreadyだが、既存の対象はmetadata_changed、新規2ファイルはnot_trackedのため実ソースで補完した。仕様文書と今回のコードの食い違いはない。tasks.md・spec.json・承認記録・固定期待値を変更せず、コミットも作成していない。標準compact・WSL試験・feature全体の判定はこの段階の対象外。


### Task 3.1 のレビュー指摘修正 — 予約名診断の完全一致

`strview_is_reserved_at_declaration_names` の部分一致を廃止し、struct・enum・関数・仮引数・型仮引数・enum variant・局所変数の7例ごとに、宣言種別を含む診断全文・span・件数・順序を `assert_eq!` で固定した。期待する診断は各例に文字列リテラルで記載している。既存の `a enum name` という文言も現在の診断に合わせて固定し、製品コードの文言は変更していない。

修正差分はこの試験関数と本追記だけ。試験関数を除いた `semantic.rs` はレビュー前の内容と一致する。修正後の `cargo fmt --all -- --check`、`cargo test --lib strview_`（5件成功）、`cargo clippy --all-targets -- -D warnings`、`git diff --check` はすべてexit 0。証拠は外部作業フォルダー `str-review-31-1797946776930/diagnostic-repair` の `fmt.log`・`targeted.log`・`clippy.log` と各 `.exit`、`repair.patch`・`source-state.json` に保存した。全Rust試験・build・固定比較は前項の結果を再利用し、今回の試験修正については対象試験で検証した。

同じcccc 1.8.0で `--no-cache --table` とJSONを前後計測し、すべてexit 0。対象1ファイルの関数数は713→714（診断を列挙するclosureを1つ追加）、解析エラー0。変更した試験関数の認知/循環は1/2→1/2、追加closureは0/1。変更対象Rust12ファイル全体の最終計測は2,643関数・解析エラー0、認知合計3,466・循環合計5,826。`cccc-before.*`・`cccc-after.*`・`cccc-all-after.json` に保存し、Rust12ファイルのLF/BOM確認と最終ハッシュも更新した。


## Task 3.2 — 成功・失敗の文の内部構文解析（2026-12-22）

開始版は `feat/strview` の `4c753ae`。要件1.1・1.3・1.4・2.1・3.1と設計「言語の形」（76–90行）、AST・各段の担当表に従い、`Statement::BorrowText` と `TextSource::{Substring, Utf8}` を追加した。`parse_if_statement` は直後が `let` の場合だけ専用 parser に進み、`defer if let` も同じ入口を使う。右辺は既存の `parse_condition` で解析する。両端のある範囲と、引数1個の `strview::from_utf8` を区別し、`else` は必須、失敗名は部分文字列だけで省略可能とした。

| 要件・境界 | 証拠 |
|---|---|
| 1.1：両側必須、値の位置を拒否 | `borrow_text_rejections` がelse欠落、値の位置、通常ifからのelse if let、借用分岐からのelse if letを拒否。10例すべて診断全文・byte span・件数・順序を固定期待で比較 |
| 1.3・1.4：両ブロック・名前・入れ子 | `borrow_text_ast_preserves_forms_names_and_continuation` が成功名・失敗名、両ブロックと後続文を検査。`borrow_text_syntax_acceptance` が入れ子と失敗名省略、defer内の両形式を受理 |
| 2.1：部分文字列の両端 | 範囲の基底・開始・終了をASTに保持し、端点省略は既存subslice診断で拒否。逆順の定数端点も構文として受理。i64型検査と実行時の分岐は後続タスク |
| 3.1：UTF-8検査の形式 | `Utf8` に共有引数式を保持。失敗名を専用診断で拒否し、0個・2個の実引数も拒否。バイト検証そのものは後続タスク |
| 既存の文の走査とdefer | `walk_node_pruned`、評価計画、型実体化・patternの共通walk、body局所名、参照、move入力・使用収集、定数型使用、モジュール言及、可変constructor walk、C名・宣言収集に入力と両側を接続。`borrow_text_walk_visits_header_both_blocks_and_defer_in_order`、`borrow_text_module_mentions_in_header_and_either_block`、`borrow_text_rewrites_constructors_in_inputs_and_both_deferred_branches` が訪問順・枝・deferを確認。`borrow_text_requires_both_branches_to_leave` が両側の終了判定を確認 |
| 公開前の境界 | 共通 `text_feature_gate` は維持。公開CLI・ライブラリの両profile・依存モジュール・未使用関数を試す既存試験にUTF-8、defer、入れ子を追加。内部の意味解析も未提供診断で拒否し、MoveFlowは未完了、生成は到達不可とする。貸出・束縛の型検査・生成は実装していない。定数関数の既存single-return制約も維持 |

証拠は外部作業フォルダー `str-task32-20261222` に保存した。

| 検証 | 結果・証拠 |
|---|---|
| RED `cargo test --lib borrow_text_syntax_acceptance` | exit 101、1件失敗。``expected an expression, found `let` ``、span 12..15。`red.log`。初回Python shimによる0件実行はREDに数えない |
| `cargo test --lib borrow_text` | exit 0、7件成功。`green-final.log` |
| `cargo fmt --all -- --check` | exit 0。`fmt.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0。`clippy.log` |
| `cargo test` | exit 0、91群・3,532件成功・失敗0・ignored 0。新規 `unit-output` を `CYTLUS_UNIT_TEST_OUTPUT` に設定、Windows GCC/ClangのPATHを設定。`cargo-test.log`・`cargo-test-summary.json` |
| `cargo build` | exit 0。`build.log` |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` | exit 0、2,382観測・想定外差分0。`compat.log`・`compat/summary.json` |
| `cccc --no-cache --table` とJSON | HEADから復元した既存15ファイルと変更後17ファイル、前後ともexit 0。`cccc-before-table.log`・`cccc-before-files.json`・`cccc-after-table.log`・`cccc-after-files.json` |
| LF・BOM・差分 | Rust17ファイルはLF・BOMなし、`git diff --check` exit 0。`source-state.json`・`diff-check.log` |

cccc 1.8.0、同じ設定で関数数2,555→2,572、解析エラー0。新規ファイル2つを除く15ファイルは同一対象で比較した。変更関数の認知/循環は下表のとおり。高い既存関数は責務を変える分割を行わず、必要な文の分岐と走査を追加した。

| 関数 | 前 | 後 |
|---|---|---|
| `parse_if_statement` | 0/1 | 1/2 |
| 新規 `parse_borrow_text` | — | 4/3 |
| 新規 `text_source` | — | 2/6 |
| 新規 `TextSource::expressions` / `expressions_mut` | — | 各1/3 |
| `collect_statement_expressions` | 17/20 | 17/21 |
| `collect_statement_declarations` | 26/26 | 30/29 |
| `ConstructorWalker::statement` | 23/21 | 25/23 |
| モジュール言及 `statement` | 11/28 | 12/31 |
| 定数型使用 `statement` | 24/26 | 28/29 |
| 評価計画 `statement` | 11/19 | 13/21 |
| `statement_uses` | 17/18 | 19/20 |
| `check_statement_inputs` | 35/29 | 37/31 |
| MoveFlow `check_statement` | 51/38 | 51/39 |
| 参照 `check_statement` | 20/19 | 22/21 |
| `statement_leaves` | 3/8 | 4/10 |
| `analyze_statements` | 35/31 | 35/32 |
| `generate_statement` | 23/23 | 23/24 |

索引世代 `2026-12-22T03:46:05Z` はreadyだが対象ファイルはmetadata_changedのため実ソースで補完した。仕様文書と今回のコードの食い違いはない。tasks.md・spec.json・承認記録・固定期待値は変更せず、コミットは作成していない。compact、WSL、feature全体の完了判定はこの段階の対象外。


## Task 3.3 — 失敗理由の型の条件付き提供（2026-12-22）

開始版は `feat/strview` の `d3363eb`。要件1.4・2.2・2.3・8.2と設計「言語の形」、各段の担当表、6「既存出力の維持」に従い、同梱 std の末尾に `pub enum SubstrError { OutOfRange, NotBoundary }` を追加した。既存の `program_mentions` に専用の検索を加え、宣言・型・pattern・式への言及、または失敗名がある場合だけ型を残す。失敗名は `Search::Std` の読み込み条件にも加えた。判定は同梱 std を追加する前に全利用側モジュールに対して行い、型の省略は関数到達性やC名の割り当てより前に済ませる。

| 要件・境界 | 証拠 |
|---|---|
| 1.4・2.2・2.3：失敗理由の内部型 | `substr_error_retained_for_declarations_patterns_expressions_and_failure_names` が2 variantの名前・順序・payloadなし・公開属性・同梱stdのModuleIdを確認。実際の範囲／境界判定と失敗名の意味解析は後続タスク |
| 失敗名だけの暗黙読込 | 同試験で明示importあり／なし、失敗名、defer、成功側／失敗側の入れ子を確認。`substr_error_failure_in_dependency_imports_std` が未使用の依存モジュールの関数でもstd読込・import先・enumが1つであることを確認 |
| 宣言・型・pattern・式の保持 | 仮引数、戻り値、struct field、enum payload、extern、trait、impl、定数型・定数式、配列長式、入れ子の型引数、ローカル注釈、constructor、型名の式、match pattern、無名関数、castを明示importあり／なしで確認 |
| 不使用時の省略 | `substr_error_omitted_without_use_including_explicit_import` が明示importあり／なしと失敗名なしの組、UTF-8検査、strview仮引数、std.min、同名のローカルenum、コメント、文字列を確認 |
| 8.2：既存出力・名前・診断 | 固定2,382観測の終了値・診断・C・該当ヘッダーに想定外差分なし。std.cytは既存全文をbyte prefixとして保持し、既存宣言の位置は不変。新enum名のSourceMapが `<cytlus:std>` の正確な範囲を指すことも内部試験で確認 |
| 公開前の境界 | 共通gateを維持。`public_borrowed_text_gate_covers_cli_and_library` に明示importと失敗名の有無、pattern、field、定数の6ケースを追加。CLI・ライブラリ・header経路・両profile・依存モジュール・未使用宣言で診断全文、位置、件数、順序と出力なしを照合 |

証拠は外部作業フォルダー `str-task33-20261222` に保存した。

| 検証 | 結果・証拠 |
|---|---|
| RED `cargo test --lib substr_error` | exit 101、3件中2件失敗。型がないため `fn f(e: std.SubstrError) {}` の期待に失敗、失敗名だけの依存入力ではstdなし。`red.log`。先行する0件実行・試験のRust表記エラーはREDに数えない |
| GREEN `cargo test --lib substr_error` | exit 0、3件成功。`green.log` |
| `cargo fmt --all -- --check` | exit 0。`fmt.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0。`clippy.log` |
| `cargo test` | exit 0、91群・3,535件成功・失敗0・ignored 0。新規 `unit-output` を `CYTLUS_UNIT_TEST_OUTPUT` に設定、Windows GCC/ClangのPATHを設定。`cargo-test.log`・`cargo-test-summary.json` |
| `cargo build` | exit 0。`build.log` |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` | exit 0、2,382観測・想定外差分0。`compat.log`・`compat/summary.json` |
| `cccc --no-cache --table` とJSON | 同じ3既存Rustファイルの前後と新規試験ファイルを測定、すべてexit 0。`cccc-before-files.table/json`・`cccc-after-files.table/json`・`cccc-new-tests.table/json` |
| LF・BOM・差分 | 変更ソース5ファイルはLF・BOMなし、std既存全文のbyte prefix一致。`source-state.json`、`git diff --check` exit 0 |

cccc 1.8.0、同じ設定で既存3ファイルの関数数205→208、新規試験ファイルは5、解析エラーはいずれも0。Cytlusの `.cyt` は対応言語外のため未計測。

| 変更関数（認知/循環） | 前 | 後 |
|---|---|---|
| `attach_bundled_std_if_needed` | 6/5 | 7/6 |
| 新規 `program_needs_substr_error` | — | 0/1 |
| `Search::qualified` | 3/6 | 4/8 |
| `Search::matches_call` | 1/4 | 1/4 |
| `Search::array_length` | 0/1 | 0/1 |
| `Search::statement` | 12/31 | 13/33 |
| `public_borrowed_text_gate_covers_cli_and_library` | 27/9 | 27/9 |

索引世代 `2026-12-22T03:46:05Z` はreadyだが、対象はmetadata_changedまたはnot_trackedだったため実ソースで補完した。仕様文書と今回のコードの食い違いはない。tasks.md・spec.json・承認記録・固定期待値は変更せず、コミットは作成していない。compact、WSL、feature全体の完了判定はこの段階の対象外。


## Task 3.4 分岐入力の型と各ブロックの名前（2026-12-22）

開始版は `feat/strview` の `a1a107b`。承認済み要件1.1–1.6・2.1・2.2・2.5・3.1・8.3、設計Components and Interfaces §2と「完全式の競合」に従う。

Task Brief: 内部の `if let` に限り、`str` の場所または `strview` の名前と `i64` 両端、既存の共有 `&[u8]` 実引数を検査する。定数の逆順を拒否しない。元・開始・終了を一つの完全式として競合検査し、成功名と失敗名を各ブロックだけに不変で宣言する。両側の返却と既存の移動検査を保つ。公開CLI・ライブラリの共通ゲートは維持する。

`semantic/borrow_text.rs` を追加し、成功名を `StrView`、失敗名を暗黙または明示importの標準 `SubstrError` で宣言する。UTF-8実引数には既存の `typing::type_argument` を使用し、引数自身のspanを参照表の鍵とする。評価計画の整合検証もこの引数に接続した。`strview::from_utf8(...)` を分岐の外で値として使う場合は設計§2の専用診断にする。

`references::check_expression_group` によりヘッダ全体の可変参照呼び出しを検査する。MoveFlowはヘッダ中の直接変更・重なる所有値の消費を確認し、両分岐で所有状態と後始末frameを保存・復元して合流する。成功ブロック全体の永続loan、借用値の保存・転送制限、C生成はそれぞれ後続タスクの対象。

新規内部試験は6件。定数逆順、再切り出し、共有スライス・配列・文字列bytes、失敗名の列挙型と両側return、スコープとshadowing、独立field・定数添字、defer、具体化と無名関数を確認した。拒否例ではリテラル・呼び出し直接入力、異なる端点型、型違反、反対側と分岐後の名前、ヘッダ内の可変借用と所有値消費、既存のsubslice範囲診断の文言・位置・件数・順序を固定する。`&xs`・`&xs[lo..hi]`・`&s.bytes`・`&s.bytes[lo..hi]` 各形の分岐後にも `h; h;` を置き、二度目の `h` だけに `use of moved value` が出ることを検証した。

証拠フォルダは外部作業領域の `str34-20261222-97b8c0d5`。個人環境の絶対パスは公開文書に記載しない。

| 検査 | 実測 |
|---|---|
| RED: `cargo test --lib borrow_text_internal_inputs_and_returns` | exit 101。正しい定数逆順入力が既存の `borrowed string features are not yet available` で拒否された。`red.log` |
| `cargo test --lib borrow_text_` | exit 0、13件成功（既存7＋新規6）。`targeted-final.log` |
| `cargo fmt --check` | exit 0。`fmt-check.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0。`clippy.log` |
| `cargo test` | exit 0、91 suites / 3541 passed / failed 0 / ignored 0。fresh `CYTLUS_UNIT_TEST_OUTPUT`。`cargo-test-final.log` |
| `cargo build` | exit 0。`build-final.log` |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat-final` | exit 0、2,382観測・想定外差分0。`compat-final.log`・`compat-final/summary.json` |
| `git diff --check`・LF/BOM | exit 0、変更Rust8ファイルすべてLF・BOMなし。`diff-check.log`・`source-state.json` |
| cccc 1.8.0 `--no-cache --table` とJSON | 全コマンドexit 0。既存6ファイルは2,042→2,049関数、新規2ファイルは14関数、解析エラーは全て0。`cccc-before-all.*`・`cccc-after-all.*`・`cccc-new.*` |

ccccは同じ設定・バージョンで、開始版と変更後を外部証拠フォルダの同じ相対階層へ複製して比較した。

| 変更関数（認知/循環） | 前 | 後 |
|---|---|---|
| `analyze_statements` | 35/32 | 35/32 |
| `type_expression_inner` | 26/48 | 30/50 |
| `validate_completeness_with` | 24/23 | 28/25 |
| `references::check_statement` | 22/21 | 20/20 |
| `check_full_expression` | 18/10 | 13/6 |
| 新規 `check_expression_group` | — | 6/6 |
| `MoveFlow::check_statement` | 51/39 | 51/39 |
| 新規 `check_text_header` | — | 5/6 |
| 新規 `borrow_text::analyze` | — | 18/13 |
| 新規 `borrow_text::analyze_branch` | — | 1/2 |

索引世代 `2026-12-22T03:46:05Z` はreadyだが、対象はmetadata_changedまたはnot_trackedのため実ソースで補完した。仕様文書と今回のコードの食い違いはない。定数逆順から失敗側へ進む実行結果は生成を接続する5.2で確認する。tasks.md・spec.json・承認記録・固定期待値は変更せず、コミットは作成していない。compact、WSL、feature全体の完了判定は今回の対象外。


## Task 3.5 借用名の転送と持ち出し禁止（2026-12-22）

対象は `feat/strview`、開始版 `7c2aec5`。要件5.1、5.2、5.3、5.6、5.7、5.8、5.9、設計 Components and Interfaces 1 を確認した。借用名の識別子を値の型付け入口で既定拒否し、`text_operand` を仮引数への転送と部分文字列の元で使う。名前の使用と defer の参照を既存と同じ表に記録する。無名関数の copy 捕捉から `StrView` を除外し、参照取得は通常呼び出しと汎用推論で同じ拒否を使う。未使用宣言の型位置検査は3.1の規則を維持する。

有効な内部転送を評価計画へ渡すと、従来の `assert_value_type` が失敗したため、呼び出しの operand と `OperandValue` 一時値に限って `StrView` を許した。通常の保存型を検査する `assert_value_type` は拒否を維持する。副作用のある後続引数と組み合わせた転送も内部解析で確認した。比較・走査・len・添字・bytes の接続は5.3/5.4、C生成は5.2以降の担当とする。公開CLI・ライブラリの共通ゲートは維持し、未完成機能の公開受理は行っていない。

証拠フォルダは外部作業領域の `str-task35-20261222/`（以下 `<evidence>`）。公開文書に個人の絶対パスは記載しない。

| 検査 | 実測と証拠 |
|---|---|
| RED `cargo test --lib borrow_text_value_escape_matrix` | exit 101。`fn f(t: strview) { t; }` の実診断が空で、期待した `a borrowed string cannot be stored or used as a value`、span 56..57 に不一致。`red.log` |
| 拒否行列 | 23式×仮引数/成功束縛の46入力。保存、str変換、複合値、Option/Result、型推論、明示型引数、match、条件、演算、再代入を診断全文・位置・件数・順序まで照合。参照取得4経路、許可位置からの捕捉、複数診断3件の順序も照合 |
| 転送 | 通常・汎用の推論/明示・メソッド・defer・再転送と副作用引数を内部解析で確認。`borrow_text_forwarding_internal`、`borrow_text_diagnostic_order_and_retransmission` |
| `cargo test --lib borrow_text_` | exit 0、17件成功。`green-matrix.log`。最後に追加した副作用引数ケースは下記全Rust試験でも成功 |
| `cargo fmt --check` | exit 0。`fmt-check.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0。`clippy.log` |
| `cargo test` | exit 0、91 suites、3,545 passed、failed 0、ignored 0。fresh `CYTLUS_UNIT_TEST_OUTPUT`。`cargo-test.log` |
| `cargo build` | exit 0。`build.log` |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` | exit 0、2,382観測・想定外差分0。`compat.log`、`compat/summary.json` |
| `git diff --check`・LF/BOM | exit 0、変更Rust6ファイルは全てLF・BOMなし。`diff-check.log`、`source-state.json` |
| cccc 1.8.0 `--no-cache --table` とJSON | 開始版/変更後の同じ6ファイルを同じ相対階層・既定設定で測定。全コマンドexit 0、1,058→1,066関数、解析エラーは前後とも0。`cccc-before-all.*`、`cccc-after-all.*` |

| 変更関数（認知/循環） | 前 | 後 |
|---|---|---|
| `type_expression_inner` | 30/50 | 30/51 |
| `type_argument` | 23/17 | 25/19 |
| 新規 `text_operand` | — | 2/3 |
| 新規 `reject_text_reference` | — | 2/3 |
| `Inference::classify` | 19/24 | 20/25 |
| `copy_type` | 5/9 | 5/9 |
| `EvaluationPlanner::values` | 11/8 | 11/9 |
| `assert_temp_type` | 5/6 | 7/8 |
| `borrow_text::analyze` | 18/13 | 18/13 |

索引世代 `2026-12-22T03:46:05Z` はreadyだが、対象はmetadata_changed/not_trackedのため全対象を実ソースで確認した。3.1の未使用宣言違反と公開ゲートのCLI/ライブラリ両経路の試験も全Rust試験で成功。仕様文書と今回のコードの食い違いはない。tasks.md、spec.json、承認記録、固定期待値は変更せず、コミットは作成していない。compact、WSL、C生成の接続、機能全体の完了判定は今回の対象外。

## Task 4.1 後始末と借用の終了順（2026-12-23）

対象は `feat/strview`、開始版 `fef622c`。要件1.4、1.6、4.1、4.2、4.3、4.4、4.5、設計 Architecture「貸出の検査」の手順0〜5を確認した。基底を `PlaceRead` で検査してから貸出だけの `Frame` を積み、端点を値として検査する。UTF-8入力の範囲は基底と端点に分ける。成功側のブロックが積む後始末のframeより外側に貸出を置き、内側のdeferを検査し終えてから貸出を外す。失敗側の前と分岐の後には保存した外側のframeを復元するため、入れ子の成功側がreturnしても外側の貸出を失わない。

`check_guard_write` を `check_protected_write` に広げ、既存の7経路と検査の省略条件を貸出にも適用した。7経路×抜け方の全行列・負対照は4.2、flow完了の強制は4.3の対象として残す。公開CLI・ライブラリの共通ゲートは維持した。C生成・実行時の借用機能の公開は行っていない。

実装上の表現差: 設計の `Loan.name: Span` に対し、実装はASTの `Identifier` への参照を保持する。識別子のspanは `name.token.span` に保持され、診断名は `name.value` から得る。flowがソース本文を保持しない既存構造に合わせたもので、貸出は設計どおりframe内だけに置く。端点で所有者を移動する既存の拒否例1件は、暫定の完全式診断から設計で定める貸出診断へ変更し、位置も借用元 `s.text` から移動する `s` の105..106へ厳密に更新した。

証拠フォルダは外部作業領域の `str-task41-20261223/`（以下 `<evidence>`）。公開文書に個人の絶対パスは記載しない。

| 検査 | 実測と証拠 |
|---|---|
| RED `cargo test --lib borrow_text_loan_lifetime_rejections` | exit 101。成功側の `s = "x"` が診断なしで通り、期待した ``cannot change, mutably borrow or move this place while `t` borrows it``、span49..50に不一致。`red.log` |
| `cargo test --lib borrow_text` | exit 0、20件成功。`green.log`。拒否6入力は診断全文・位置・件数・順序を照合し、入れ子のreturn後の失敗側と後続文では2診断の順序も固定。成功側の通常/defer/return、空範囲の入れ子、UTF-8入力の範囲外要素の保護を確認 |
| 再利用と基底の読み取り | 許可5入力で成功側deferの読み取り、外側deferでの書き換え、失敗側・分岐後・次の反復・再借用を確認。移動済み所有者の `h.s` からの借用は `use of moved value`、span55..58を厳密照合。全Rust試験でも成功 |
| `cargo fmt --check` | exit 0。`fmt-check.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0。`clippy.log` |
| `cargo test` | exit 0、91 suites、3,548 passed、failed 0、ignored 0。fresh `CYTLUS_UNIT_TEST_OUTPUT`。`cargo-test.log` |
| `cargo build` | exit 0。`build.log` |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` | exit 0、2,382観測・想定外差分0。`compat.log`、`compat/summary.json` |
| cccc 1.8.0 `--no-cache --table` とJSON | 同じ2ファイルを開始版/変更後の同じ相対階層・既定設定で測定。全コマンドexit 0、227→235関数、解析エラーは前後とも0。`cccc-before.*`、`cccc-after.*`、`metrics.log` |
| LF/BOM | 変更Rust2ファイルはLF・BOMなし。`source-state.json` |

| 変更関数（認知/循環） | 前 | 後 |
|---|---|---|
| `check_text_header` | 5/6 | 4/5 |
| `check_guard_write` → `check_protected_write` | 1/2 | 2/3 |
| 新規 `has_protected_places` | — | 1/2 |
| `check_statement` | 51/39 | 51/39 |
| `unwind` | 10/7 | 10/7 |
| `unwind_return` | 3/3 | 3/3 |
| `check_return` | 10/9 | 10/9 |
| `register_defer` | 8/10 | 8/10 |
| `check_call` | 17/11 | 17/11 |
| `check_identifier` | 12/12 | 12/12 |
| `check_assignment` | 9/9 | 9/9 |
| `check_compound_assignment` | 7/7 | 7/7 |

索引世代 `2026-12-22T03:46:05Z` はreadyだが、flowはmetadata_changed、借用関連ファイルはnot_trackedであり、グラフのsnippetも現在の行位置と一致しないため対象を実ソースで確認した。公開CLIとライブラリのゲート試験も全Rust試験で成功。tasks.md、spec.json、承認記録、固定比較の期待値は変更せず、コミットは作成していない。compact、WSL、4.2の全経路行列、4.3の完了検査、feature全体の完了判定は今回の対象外。

## Task 4.2 書き込みと消費の全経路（2026-12-23）
対象は `feat/strview`、開始版 `4ff35f4`。要件1.6、4.1、4.2、4.3、4.4、4.5、4.6、設計 Testing Strategy 2 と tasks.md 冒頭の段階別検証・公開制限を確認した。変更は `src/semantic/borrow_text_tests.rs` の内部試験のみ。診断ヘルパーを bundled std を含む `analyze_loaded` に接続し、`?` とイテレータを標準型で検査する。

`borrow_text_seven_routes_five_exits` は通常代入・複合代入・組代入・可変引数・可変レシーバ・イテレータ・移動の7経路を、正常終了・return・?・break・continue の5種類と組み合わせる。各組で本体の変更拒否、内側 defer の変更拒否、内側 defer の読み取り許可、外側 defer での再利用を確認する。拒否は全文・span・件数・順序を `assert_loan_markers` で照合する。
`borrow_text_overlap_boundaries` は親の置換、別フィールド、定数添字、動的添字、添字変数の変更、空範囲、最後の読み取り後の保護、失敗側・次の反復・終了後の再借用を確認する。`borrow_text_nested_exits_preserve_outer_loan` は5種類の抜け方で内側の失敗側と後続文に外側の保護が残ることを確認する。要件4.6の実行時の場所固定は生成を接続する5.2の範囲であり、今回は添字変更後も競合を保守的に拒否する内部解析を確認した。

証拠フォルダは外部作業領域の `str-task42-20261223-001513/`（以下 `<evidence>`）。以下の既存ログを再利用し、重い試験は再実行していない。

| 検証 | 実測と証拠 |
|---|---|
| 7経路の個別無効化 | 外部コピーのflow検査を1経路ずつ無効化し、`cargo test --lib borrow_text_seven_routes_five_exits -- --nocapture` が7回すべてexit 101、期待した診断比較のassertionで失敗。`mutate.py`、`mutations.json`、`mutation-*.log`。各失敗ログを再確認し、復元後のflowが作業ツリーとバイト一致することも確認 |
| 復元後 `cargo test --lib borrow_text -- --nocapture` | exit 0、外部コピーで22件成功（`scratch-green.log`）。入れ子の脱出試験を加えた公開作業ツリーでは23件成功、`green.log` |
| `cargo fmt --check` | exit 0、`fmt-check.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0、`clippy.log` |
| `cargo test` | exit 0、91 suites、3,551 passed、failed 0、ignored 0。専用 `CYTLUS_UNIT_TEST_OUTPUT`。`cargo-test.log` |
| `cargo build` | exit 0、`build.log` |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` | 外側セッションは中断してexit 1。比較自体の元の終了コードは記録できておらず、成功終了したとは扱わない。保存済み `compat/summary.json` は2,382観測・差分0・through 2.4で、`compat/observations.json` も全件保存済み |
| 保存観測の独立再照合 | `tests/str_operations/compat.py` の `check_all` を保存済み全観測のバイト列へ再適用しexit 0、2,382観測・差分0・through 2.4。固定inventory、現在のコンパイラ、変更RustファイルのSHA256も記録と一致。`compat-recheck.log`。元の中断セッションの終了コードを補完するものではない |
| cccc 1.8.0 `--no-cache --table` とJSON | 開始版/変更後の同じ1ファイルを同条件で測定。各コマンドexit 0、17→23関数、解析エラー前後0。認知合計32→47、循環合計35→51。`cccc-before*`、`cccc-after*`、`source-state.json` |
| LF/BOM | 変更RustはLF、BOMなし。`source-state.json`。今回追記した文書もLF、BOMなし |

| 追加関数（認知/循環） | 値 |
|---|---|
| `loan_matrix_source` | 1/3 |
| `assert_loan_markers` | 8/4 |
| `borrow_text_seven_routes_five_exits` | 3/3 |
| `borrow_text_overlap_boundaries` | 2/3 |
| `borrow_text_nested_exits_preserve_outer_loan` | 1/2 |

元から通る検査への試験追加であり、製品の挙動変更に先立つ通常のREDは対象外。各検査の欠落を検出するREDは上記7経路の個別無効化で取得した。公開CLI・ライブラリ共通の制限試験も全Rust試験に含まれる。仕様文書と今回の試験に食い違いはない。tasks.md、spec.json、承認記録、固定比較の期待値は変更せず、コミットは作成していない。compact、WSL、生成・実行時の借用検証、4.3の完了検査、feature全体の完了判定は今回の対象外。

## Task 4.3 本体ごとの借用検査完了（2026-12-23）

対象は `feat/strview`、開始版 `53077c2`。Task Brief: 要件1.6、4.1、4.3、4.5と設計の「検査できないときに受理しない」および Testing Strategy 2 に従い、借用分岐を含む出力対象本体の移動解析が未完了なら、既存診断の集約・具体化完了後に内部診断で拒否する。未具体化の汎用宣言と、後の再検査で完了する本体は拒否しない。

原因は `check_functions` と `check_literal` が情報不足による中断を通常の空の `MoveCheck` と区別せず返していたこと。`MoveCheck.completed_bodies` に完了した本体を記録し、通常経路は `finish_model`、汎用呼び出し経路は `InstanceAnalysis::check_borrow_completion` で確認する。無名関数は `BodyId::Literal { owner, site }` の表を再帰的に参照する。汎用関数の記録は具体化ごとのモデルに保持するため、同じspanの別具体化が未完了でも、別の具体化の成功で隠れない。診断は `internal error: borrow text move analysis did not complete`、位置は対象本体で最初の借用分岐の `if`。既存の診断がある場合は追加しない。

`borrow_missing_inputs_fail_closed_and_recheck_can_complete` は宣言型情報を欠かして解析を中断させ、正確な診断を確認し、情報を戻した再検査が成功することを確認する。`completion.rs` の試験は通常・汎用具体化・無名関数ごとの完了情報欠落を検出する。`borrow_completion_final_instances_*` は具体化後の集約済みデータを使って `InstanceAnalysis::check_borrow_completion` を直接呼び、通常本体のモデル欠落と完了欠落、複数診断の位置・件数・順序、既存診断との重複抑止、同じspanの別具体化と無名関数の分離を確認する。`borrow_text_completion_constants_inference_and_returns` は名前付き定数を使う通常・汎用・無名関数の貸出違反、推論した `std.min`、returnとcontinueが併存するfor更新式の保護、未使用の汎用宣言、具体化後の無名関数の再検査成功を確認する。拒否例は診断全文・span・件数・順序を固定する。

証拠フォルダは外部作業領域の `str43-20261223/`（以下 `<evidence>`）。検証は直列実行した。

| 検証 | 実測と証拠 |
|---|---|
| RED `cargo test --lib borrow_completion_is_recorded` | exit 101。完了記録がなく通常の空の結果と一致するassertionで失敗。`red.log` |
| 初回GREEN 同コマンド | exit 0、1件成功。`green-initial.log` |
| `cargo test --lib borrow_` | exit 0、38件成功。`borrow-green.log` |
| `cargo test --lib completion` | exit 0、7件成功。集約後の検査メソッドを直接呼ぶ試験を含む。`final-route.log` |
| `cargo fmt --check` | exit 0。`fmt-final.log` |
| `cargo clippy --all-targets -- -D warnings` | exit 0。`clippy-final.log` |
| `cargo test` | exit 0、91 suites、3,559 passed、failed 0、ignored 0。fresh `CYTLUS_UNIT_TEST_OUTPUT`。`cargo-test.log` |
| `cargo build` | exit 0。`build.log` |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` | exit 0、2,382観測・想定外差分0。`compat.log`、`compat/summary.json`、`compat/observations.json` |
| cccc 1.8.0 `--no-cache --table` とJSON | 全コマンドexit 0。同条件・既定設定で既存6ファイルの開始版と変更後、新規1ファイルを測定。6→7ファイル、1,152→1,180関数、解析エラー前後0。`cccc-before*`、`cccc-after*` |
| LF/BOM・差分 | 変更Rust7ファイルと今回の文書追記はLF・BOMなし。`source-state.json`。`git diff --check` exit 0 |

| 変更関数（認知/循環） | 前 | 後 |
|---|---|---|
| `check_literal` | 6/6 | 6/6 |
| `check_functions` | 23/18 | 23/18 |
| `analyze_prepared_function_instances` | 2/3 | 3/4 |
| `finish_model` | 1/2 | 3/4 |
| 新規 `InstanceAnalysis::check_borrow_completion` | — | 2/3 |
| 新規 `completion::check` | — | 1/2 |
| 新規 `completion::collect` | — | 2/3 |

索引世代 `2026-12-22T03:46:05Z` はreadyだが、対象はmetadata_changedまたはnot_trackedであり、引き継いだグラフ上の呼び出し情報と実ソースを照合した。公開CLI・ライブラリ共通の制限試験も全Rust試験で成功。仕様と実装に食い違いは見つからなかった。tasks.md、spec.json、承認記録、固定比較の期待値は変更せず、コミットは作成していない。compact、WSL、借用のC生成・実行時検証、feature全体の完了判定は今回の対象外。

### Task 4.3 追加検証（解析入口からの回帰試験）

開始版 `8915282`。レビューで、完了検査を呼ぶ2か所を無効にしても従来のライブラリ試験1,930件が成功すると判明した。検査メソッドを直接呼ぶ試験だけでは、解析経路との接続が失われても検出できなかった。

`completion_entry_*` の4件は `validated::analyze_program` から同じ入力を2回解析する。対象の経路と通常時の成功を確認し、次にテスト時だけ実行スレッド内で本体の完了記録を省く。診断が1件だけで、全文と最初の借用分岐の `if` の位置が一致することを確認する。製品ビルドでは記録を省く分岐を含めない。

証拠は外部作業領域の `str43-entry-20261223-ops/` に保存した。隔離コピーの初回ビルドは `include_str!` の参照先4件のコピー漏れで失敗し、下記の検証結果から除いた。開始版から参照先を補い、各変更を独立に適用した。

| `cargo test --lib completion_entry_` の条件 | 結果 |
|---|---|
| 記録を省く処理の接続前 | 診断がなく4件とも失敗、exit 101（`red.log`） |
| 接続後 | 4件成功、exit 0（`green.log`） |
| 隔離コピーで `finish_model` の確認対象を0件にする | 通常経路の通常関数と無名関数だけが失敗、exit 101（`ordinary.log`） |
| 隔離コピーで `check_borrow_completion` の戻り値を捨てる | 汎用経路の通常関数と汎用関数の具体化だけが失敗、exit 101（`instance.log`） |
| 両方を復元 | 4件成功、exit 0（`restored.log`） |

`cccc --no-cache --table` とJSONは変更前後ともexit 0。Rust 2ファイル、234→241関数、解析エラー0。認知/循環は `check_literal` 6/6、`check_functions` 23/18で不変。新設の `record` は1/2、試験用ヘルパーと4試験は各0/1。

全体試験の初回は既定のPATHで生成Cのコンパイルを含む28件が失敗した（exit 101、`cargo-test-default-path.log`）。最小のCプログラムでも同じGCCがexit 1となり、UCRT64とClang64のbinをプロセスのPATHの先頭に置くとコンパイル・実行ともexit 0になった（`gcc-default.log`、`gcc-explicit.log`、`probe.log`）。試験の期待値は変更していない。

`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` はexit 0。上記PATHと新規の `CYTLUS_UNIT_TEST_OUTPUT` で `cargo test` は91群・3,563件成功、失敗・無視とも0、初回に失敗した28件もすべて成功した。`cargo build` と `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` もexit 0、固定基準との比較は2,382観測・想定外差分0。証拠は `fmt.log`、`clippy.log`、`cargo-test.log`、`build.log`、`compat.log`、`exits.txt`。

### Task 3.1・4.3 追加検証（公開制限と複数本体の診断）

開始版 `19d1a7a`。独立レビューの2件を再現して修正した。検証ログは外部作業領域の `str43-neon-20261223/` に保存した。

1. 設計の「`if let` は今の構文では必ず誤りになる」という前提には例外がある。値を返す `if` の分岐内で、入れ子の `if` の条件に既存の `let … in` 式を使える。`fn main() -> i32 { return if true { if let x = 1 in x == 1 { 0 } else { 1 } } else { 2 }; }` は基準版 `e25b757` のCLIでexit 0、開始版でexit 1（`before.err`、36..42が公開制限に該当）。ライブラリ試験でも同じ誤拒否を再現した（`red-gate.log`、exit 101）。構文解析で条件が `Expression::LetIn` と確定した値の `if` の位置だけを記録し、その位置を公開制限から除いた。承認済み設計文書は変更していない。
2. 通常経路で2関数の完了記録を省くと、先頭の15..17だけが報告され、次の62..64が欠落した（`red-completion.log`、exit 101）。各本体の検査に空の診断列を渡し、結果を集めて開始・終了位置で整列する。既存診断がある場合の抑止は維持した。

| 検証 | 結果 |
|---|---|
| `cargo test --lib completion_entry_` | exit 0、5件。通常・汎用両経路で2関数分の文言・位置・件数・順序を確認（`green-completion.log`） |
| `cargo test --test str_operations` | exit 0、3件。両出力でCLI・単一ファイル・モジュール経由・依存先・借用文との混在を確認（`green-gate-cli.log`） |
| CLIの生成C比較 | 通常の例と `if` と `let` の間に行コメントを置く例の2入力 × hosted・freestandingの両出力で `e25b757` とバイト一致（`probe.log`）。通常例のhosted出力をGCCでコンパイル・実行し、いずれもexit 0。混在例は両出力で借用文の位置（1行108列）のみ拒否し、標準出力は空 |
| `cccc --no-cache --table` とJSON | 変更前後ともexit 0。Rust 7ファイル、1,144→1,149関数、解析エラー0。認知/循環は `parse_value_if_expression_inner` 1/3→2/4、`gated_span` 3/9→4/10。新規の公開制限試験は3/3、`gate_directory` と複数本体の試験は各0/1。他の変更関数は不変（`finish_model` 3/4、`diagnostics` 14/7、`finish` 3/3、`parse_single` 4/5、`parse_module` 0/1、`load_provisional_iterators_with_check` 3/4、`Loader::new` 0/1、`with_implicit_std` 1/2、`assert_entry_rejects_incomplete` 0/1、既存の公開制限試験27/9） |
| 全体 | `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`cargo build` はexit 0。Clippy初回は追加試験の不要な参照を指摘し、修正後に成功。Rust試験は91群・3,565件成功、失敗・無視とも0。WindowsでUCRT64・Clang64をPATHの先頭に指定し、新規の `CYTLUS_UNIT_TEST_OUTPUT` を使用 |
| `compat.py <compiler> --through 2.4 --scratch <evidence>/compat` | exit 0、2,382観測・想定外差分0（`compat.log`、`compat/summary.json`） |

変更したRustファイルのハッシュと改行は `changes.json`、各検証の終了値は `exits.txt` に記録した。今回の追加検証にはcompact・WSL・借用文字列の生成Cの検証は含まない。

## Task 5.1　両出力で共有する UTF-8 検査（2026-12-23）

`feat/strview-codegen` の開始版は `14c5304990f9d11517238540fbf63e6f09be2240`。開始時の作業ツリーに変更なし。要件3.1〜3.3、8.1と設計「生成と実行時の判定」のうち、UTF-8 検査関数の選択と動作を確認した。証拠は外部作業領域の `str51-1797979001032/` に保存した。対象6ファイルの差分は `code.patch`、SHA-256 は `changes.json`、実行環境は `versions.txt`、終了値は `exits.txt` に記録した。

`BodyTable::analyze_body` が本体ごとに `from_utf8` の使用を記録する。`KeepSet::compute_for_entry` は到達した本体の記録だけを `io.print_bytes` と同じフラグに集約する。`io_runtime.c` の検査本体は変更せず、freestanding の検査セクションだけで型名 `size_t` を `u64` に置き換えた。公開 CLI とライブラリの制限は維持した。

| 検証 | 実測 |
|---|---|
| `cargo test --lib codegen::io::utf8_tests` | 実装前は単独使用で検査関数が0個（期待1個）、入出力併用は1個で成功。全体は exit 101（`red-fixed.log`）。実装後は `-- --nocapture` で3件成功、exit 0（`green.log`）。無名関数、複数の具体化、未到達の関数と部分文字列だけの入力も確認 |
| 生成した検査関数の実行 | Windows の GCC 16.2.0・Clang 23.1.6 × hosted・freestanding、C11で全4構成成功。各構成で全スカラー値1,112,064件、先頭2バイト65,536組を長さ2・3・4で各1回、個別15件の計1,308,687件を Rust の `str::from_utf8` と照合した。各入力を前後に保護ページを置いた領域の先頭と末尾で試し、反対側には不正バイトを置いた。戻り値（成功0・失敗1）と入力の不変を確認 |
| 複雑度 | cccc 1.8.0 の `--no-cache --table` と JSON は全て exit 0。既存4ファイルは前後とも225関数、新規2ファイルは11関数、解析エラー0。認知/循環は `compute_for_entry` 28/21、`analyze_body` 1/2（内側11/14）、`io_runtime` 0/1 が不変。セクション変換のクロージャーは0/1→3/3。新規試験の最大値は認知11（`guarded_page`）、循環9（C の `main`）。詳細は `before.table`、`after.table`、`new.table` と同名の JSON |
| 全体 | Windows で `C:\msys64\ucrt64\bin` と `C:\msys64\clang64\bin` を PATH の先頭に追加。`CYTLUS_UNIT_TEST_OUTPUT` に対象試験用と全体用で別の新規ディレクトリを指定した。`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`、`cargo build` は全て exit 0（`fmt.log`、`clippy.log`、`test.log`、`build.log`）。Rust 試験は公開制限の3件を含む91群・3,568件成功、失敗・無視とも0件 |
| 固定比較 | `python3 -B tests/str_operations/compat.py target/debug/cytlusc.exe --through 2.4 --scratch <evidence>/compat` は exit 0。2,382観測、想定外差分0件（`compat.log`、`compat/summary.json`）。期待値は変更していない |

初回の `red.log` には関連パスの解決を経ないローダーでの失敗も含まれたため、通常の解決を通して公開制限の直前で解析する内部試験に直した。`green-first.log` では部分文字列をリテラルから直接借りた試験入力が拒否され、変数に束縛してから借りる形に直した。借用文全体の C 生成は5.2、公開と次の標準検証は5.4で扱う。今回の実測に WSL は含まない。

独立レビューは `APPROVED`。検証対象6ファイルのハッシュと実行ログを再確認し、Task 5.1 の完了判定は `VERIFIED`。機能全体の判定は保留。

## Task 5.2　部分文字列と UTF-8 の分岐（2026-12-23）

開始版は `82f7c79`（作業ツリーに変更なし）。要件1.2〜1.4、2.1〜2.4、3.1、4.3、4.6、5.1と設計「生成と実行時の判定」を対象にした。証拠は外部作業領域 `str52-1797979001032/` の `code.patch`、`changes.json`、`exits.txt` と各ログに保存した。

元と両端は文ごとの C ブロック内に順に退避し、範囲外を先に、継続バイトを次に判定する。成功時だけ出力先に書き、失敗理由は標準列挙型のバリアント名から組み立てる。UTF-8 側もスライスを一度評価して判定し、成功時に既存の文字列構造体を組み立てる。両分岐は既存のブロック生成を通す。公開制限は継続した。

- `cargo test --lib codegen::borrow_text_tests -- --nocapture` は実装前に2件が借用文生成の未実装で失敗（`red.log`、exit 101）。実装後は2件成功（`branches1.log`）。追加した汎用関数の試験入力で引数が未使用になり GCC が拒否（`branches2.log`）。成功・失敗の返却値に型引数を使い分け、警告をエラーとする設定を保って4件成功（`green.log`、exit 0）。
- Windows の GCC・Clang × hosted・freestanding、C11・最適化ありで各4入力を実行。端点の最小・最大値、範囲外と境界違反の競合、空範囲、入れ子、転送・再転送、添字変数変更後の借用、スライスの不正入力と再利用を確認。呼び出し履歴 `1234567` と `12312345678789` で式の評価順、早期脱出、両分岐と各種脱出での後始末を確認した。
- cccc 1.8.0 の `--no-cache --table` と JSON は全て exit 0。既存6ファイル912→913関数、新規2ファイル12関数、解析エラー0。認知/循環は `string_support` 6/7→7/8、`with_keep_set` 2/6→2/7、`analyze_body` 内のクロージャー11/14→14/16。新規の `generate_borrow_text` は4/5、`emit_text_binding` は0/1、試験の `execute` は9/5。詳細は `before.table`、`after.table`、`new.table` と JSON。
- 初版の生成 C は `substring` の仮引数にも専用名を割り当てていた。設計「既存出力の維持」の共有規則に反するため、仮引数を既存の `value`、`left`、`right`、`index` に変更し、文内の退避変数だけを専用名とした。到達時の宣言と未使用時の省略を検査する試験で、初版は宣言の一致0件（期待1件、exit 101）、修正後は5試験成功。修正版の差分・ハッシュ・複雑度・全検証は `str52-1797979001032-review/` に保存した（`red-names.log`、`green.log` ほか）。
- Windows で UCRT64 と Clang64 を PATH の先頭に置き、`CYTLUS_UNIT_TEST_OUTPUT` に新規の出力先を指定した。`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（91群・3,573件成功、失敗・無視とも0件）、`cargo build` は全て exit 0（`fmt.log`、`clippy.log`、`test.log`、`build.log`）。`python3 -B tests/str_operations/compat.py target/debug/cytlusc.exe --through 2.4 --scratch <evidence>/compat` は exit 0、2,382観測・想定外差分0件（`compat.log`、`compat/summary.json`）。固定期待値は変更していない。

独立レビューは `APPROVED`。ソースのハッシュと検証結果の一致を確認し、Task 5.2 を `VERIFIED` とした。

## Task 5.3　借用文字列の長さ、添字、共有バイト列（2026-12-23）

開始版は `bc0b27b`、作業ツリーに変更なし。要件5.4〜5.7と9.1〜9.6を、設計「型 strview と使える位置」に照らして確認した。証拠は外部作業領域 `str53-1797979001032/` の `code.patch`、`changes.json`、`exits.txt` と各ログに保存した。

長さ・添字・バイト列の基底では借用名を読み取れる。基底の型は `StrView` のまま記録し、既存の添字検査、共有スライスと部分範囲の生成を使う。代入・個別参照の拒否には、既存の長さと添字の位置を参照する。公開制限は継続した。

- `cargo test --lib borrowed_bytes_ -- --nocapture` は実装前に基底の名前が値として拒否されて3件失敗（`red.log`、exit 101）、接続後に3件成功（`first.log`）。追加した `t[at()?]` が伝播処理の一時領域の検査で停止した（`propagate.log`、exit 101）。値用の一時領域に限り、添字の伝播と部分範囲の基底にも `StrView` を保持できるようにした。最終版は4件成功（`green.log`、exit 0）。
- GCC・Clang × hosted・freestanding で、埋め込み NUL、空範囲、継続バイト、符号付き・符号なし添字、副作用の回数、長さとバイトの返却、`defer` 内の読み取り、`?` を含む添字と部分範囲、長さ付きの C への引き渡しを確認。負の添字、長さと同じ添字、u64 の最大値、空範囲の添字0は、hosted の SIGABRT と freestanding の停止ハンドラーを試験側で終了値99として検出した。書き込み・参照・直接の C 文字列渡しの9例は診断全文、位置、件数を比較した。
- cccc 1.8.0 の `--no-cache --table` と JSON は前後とも exit 0。5ファイル、996→1,002関数、解析エラー0。認知/循環は `access` 19/20→19/21、`projection_base_type` 2/3、`execute_modes` 12/6。`type_index_access` 22/21、`type_member_of` 16/13、`type_str_bytes_argument` 12/11、`assert_temp_type` 7/8、`subslice_base_capture` 2/6、`subslice_result` 2/5 は不変。詳細は `before.table`、`after.table` と JSON。
- Windows で UCRT64 と Clang64 を PATH の先頭に置き、`CYTLUS_UNIT_TEST_OUTPUT` に新規の出力先を指定した。`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（91群・3,577件成功、失敗・無視とも0件）、`cargo build` は全て exit 0（`fmt.log`、`clippy.log`、`test.log`、`build.log`）。`python3 -B tests/str_operations/compat.py target/debug/cytlusc.exe --through 2.4 --scratch <evidence>/compat` は exit 0、2,382観測・想定外差分0件（`compat.log`、`compat/summary.json`）。固定期待値は変更していない。

独立レビューは `APPROVED`。ソースのハッシュと検証結果の一致を確認し、Task 5.3 を `VERIFIED` とした。

## Task 5.4　走査・混合比較と公開経路の統合（2026-12-23）

開始版は `e02a847`、作業ツリーに変更なし。要件5.1、5.4、6.1〜6.3、7.1〜7.3、8.1、8.2を対象とした。証拠は外部作業領域 `str54-1797979001032/` の `code.patch`、`changes.json`、`exits.txt` と各ログ。公開時の一律の拒否を解除し、型検査が走査の入力と比較の直接のオペランドに借用名を許す。一般の値への持ち出しは引き続き拒否する。

- `cargo test --lib --test str_operations --no-fail-fast -- borrowed_ public_` は接続前に借用名の読み取りと公開経路で失敗（`red.log`、exit 101）。初版で依存先にも main を書いた試験が余分な診断を受けたため、依存先には検査対象の宣言だけを渡した（`first.log`）。最終版は33件と4件成功（`green.log`、exit 0）。
- GCC・Clang × hosted・freestanding で左右の型4組×6演算子、NUL 以降・接頭部分・符号なし比較、呼び出しと `?` の順序、結合文字と4バイト文字、後始末、文字と比較結果の返却、補助関数の到達性と衝突を確認。設計冒頭の例は両出力で CLI とライブラリの生成を照合し GCC で終了値0。単一ファイルと依存先の診断は文言・位置・件数・順序、ヘッダーを含むライブラリと CLI の出力まで確認した。
- cccc 1.8.0 の `--no-cache --table` と JSON は exit 0。既存11ファイル2,135→2,140関数、削除前1ファイル6関数、解析エラー0。認知/循環は `type_infix_chain` 15/9→19/11、`finish_infix` 34/31→36/34、`borrowed_name` 0/1。詳細は `before`、`after`、`removed` の table・JSON。
- Windows の `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo build`、`python3 -B tests/str_operations/compat.py target/debug/cytlusc.exe --through 2.4 --scratch <evidence>/compat` は全て exit 0。固定2,382観測、想定外差分0（`compat/summary.json`）。
- `pwsh -NoProfile -File tests/run_compact.ps1` は exit 1（`compact.log`、`target/test-logs/20261222T231401857Z-4fca4db6dd9b4cee994ab6d3e539ecd1/`）。Rust 以外の31群はすべて成功。Rust は `cargo test --all-targets --no-fail-fast` で3,580件成功、CLI の2件が既存ディレクトリに対する `AlreadyExists` で失敗した。PID 32440 の出力先が再利用され、00:44 に作られた sub と blocked が08:14 の再実行前から残っていた（`header-existing.txt`）。
- `cargo test --test cli header_cases_never_reuse_existing_directories` で同じ名前から同じパスが2度返ることを再現した（`cli-red.log`、exit 101。ログ判定コマンドの引数誤りはログ原文と引数を直した検索で補完）。`tests/cli.rs` の試験用ヘルパーを、ディレクトリを新規作成し衝突時のみ連番を進める方式にした。既存データを削除せず、`cargo test --test cli` で新規試験と失敗2件を含む41件すべて成功、書式と Clippy も exit 0（`cli.patch`、`cli.json`、`cli-green.log`、`cli-fmt.log`、`cli-clippy.log`）。cccc は同条件で前後とも exit 0、1ファイル63→64関数、解析エラー0、`header_case` は0/1→3/5。ほかの群は検証対象に変更がないため上記の成功ログを再利用した。

独立レビューは `APPROVED`。ソースのハッシュと検証結果の一致を確認し、Task 5.4 を `VERIFIED` とした。

## Task 6.1　既存の範囲検査と UTF-8 入力境界（2026-12-23）

開始版は `3949b6d`、作業ツリーに変更なし。要件2.2、3.1、3.3、8.3、9.4。証拠は外部作業領域 `str61-1797979001032/`（`code.patch`、`changes.json`、`exits.txt`）。試験だけを追加した。

- `cargo test --test str_operations public_borrowed_text_rejections` が成功。長さ5の固定長配列では端点9だけを指す診断1件を CLI・ライブラリで照合した（`fixed.log`）。長さ5の文字列は `OutOfRange` に分岐して終了値0、長さ5のスライスは検査前に停止、基底の添字と借用範囲の直後の添字でも停止する。停止対象は失敗側に進んでも0を返すので誤って通らない。
- `pwsh -NoProfile -File tests/snapshot/run_snapshot.ps1` は追加直後に期待出力のない4件で exit 1（`red.log`）。生成 C の端点・長さ・タグ・添字の検査順を確認し、新規4件だけを固定。全140件成功、未検証0件（`snapshot.log`）。`tests/e2e/run_e2e.ps1 -Filter '*_str_*'` は C11 の GCC・Clang（O2）、MSVC（O0）で各4件成功。97 は0、98・99・100 は各 -1073740791（`gcc.log`、`clang.log`、`msvc.log`）。
- `python3 -B tests/str_operations/boundaries.py target/debug/cytlusc.exe --cc C:/msys64/clang64/bin/clang.exe --sanitize <address|undefined> --scratch <新規ディレクトリ>` は両方 exit 0（`final-clang64-*.log` と同名のディレクトリ）。不正バイトに挟まれた入力、割当末尾までの5バイト、末尾の空範囲、途中切れで両出力が0。freestanding の停止3件はハンドラーの印1回と終了値42。別コピーの検出対照は ASan で末尾の1バイト読み越し、UBSan で符号付き加算のオーバーフローを検出し各1。初回の ASan 対照は15秒でタイムアウトした。同じバイナリでシンボル解決等を抑え、5バイトの配列の直後の読み越しを確認した（`asan-probe.log`）。この設定は対照だけに適用した。
- Task 1.1 の最小プログラムが通った UCRT64 Clang の UBSan は、生成 C ではランタイム記号が未解決となりリンク失敗（`final-ucrt64-undefined.log`）。別の resource-dir を指定した試行もリンクできなかった。Clang64 での成功と区別し、未実行の構成を成功に含めていない。Linux 側の実行結果は Task 6.4 に記録する。
- cccc 1.8.0 の表・JSON は全て exit 0、解析エラー0。既存 Rust 1ファイル9関数で `public_borrowed_text_rejections_cover_cli_and_library` は認知18/循環7のまま。新規 C と Python の5ファイル29関数、`run_case` 15/13、`negative_control` 3/3、生成 C の `cytlus_entry_body` 最大30/23。Cytlus 入力4件は未対応で計測外。
- Windows で UCRT64 と Clang64 を PATH の先頭に置き、`CYTLUS_UNIT_TEST_OUTPUT` に新規の出力先を指定した。`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（91群・3,583件成功、失敗・無視とも0件）、`cargo build` は全て exit 0（`fmt.log`、`clippy.log`、`test.log`、`build.log`）。`python3 -B tests/str_operations/compat.py target/debug/cytlusc.exe --through 2.4 --scratch <evidence>/compat` は exit 0、2,382観測・想定外差分0件（`compat.log`、`compat/summary.json`）。固定期待値は変更していない。

独立レビューは `APPROVED`。ソースのハッシュと検証結果の一致を確認し、Task 6.1 を `VERIFIED` とした。

## Task 6.2　利用例と移行（2026-12-23）

開始版は `e714cc8`、作業ツリーに変更なし。対象は要件1.1、5.2、5.5、5.9、7.4、8.2。証拠は外部作業領域 `str62-1797979001032/` の `code.patch`、`changes.json`、`exits.txt` と各ログ。

- 日英 README に借用の入口、比較による照合と予約名の改名を追加。言語仕様の文字列節と未実装一覧には部分文字列を未対応とする記述が残っていた。借りた範囲を読む手順に更新し、型名の予約・型一覧・走査・C 表現にも反映した。
- `python3 -B tests/str_operations/docs.py target/debug/cytlusc.exe <evidence>/examples2` は言語仕様の例が未登録のとき exit 1（`red.log`）。公開 CLI の `main.cyt:1:42` の診断を記載し（`diag.log`）、比較時に CLI が付ける最後の空行も含めるよう修正した（`green.log` → `green2.log`、exit 1→0）。借用値を返せない診断1件の全文、終了値1と空の標準出力を確認した。比較例と埋め込み NUL を含む長さ付き C 連携例は GCC・Clang 各2件で終了値0。
- `python3 -B tests/generic_types/docs.py --generic-functions` は `str` を指定・推論して順序比較する例を含む23ブロック（受理10・拒否13）、exit 0（`generic.log`）。`python3 -B tests/run_docs.py` は標準ライブラリの `std.SubstrError` の照合と新規検査を含む21/21成功、exit 0（`docs.log`）。
- cccc 1.8.0 の表・JSON は各 exit 0、解析エラー0。既存 Python 1ファイル1関数の `main` は認知16/循環9のまま。新規 Python 1ファイル2関数は `examples` 4/5、`main` 14/11。Markdown と JSON は対象外。
- Windows で UCRT64 と Clang64 を PATH の先頭に置き、`CYTLUS_UNIT_TEST_OUTPUT` に新規の出力先を指定した。`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（91群・3,583件成功、失敗・無視とも0件）、`cargo build` は全て exit 0（`fmt.log`、`clippy.log`、`test.log`、`build.log`）。`python3 -B tests/str_operations/compat.py target/debug/cytlusc.exe --through 2.4 --scratch <evidence>/compat` は exit 0、2,382観測・想定外差分0件（`compat.log`、`compat/summary.json`）。固定期待値は変更していない。

独立レビューは `APPROVED`。ソースのハッシュと検証結果の一致を確認し、Task 6.2 を `VERIFIED` とした。

## Task 6.3　Windows の最終検証（2026-12-23）

検証版は `e8b686537eecd618847a77fd8cb65a4892dfb530`（Task 6.2 完了版）。開始時の作業ツリーは clean。製品・試験・設定の変更なし。要件8.1〜8.3と全体の回帰を確認した。外部作業領域は `C:/Users/Astromeda/AI-Temp/work/str63-1797979001032/`。版と SHA-256 は `base.txt`、`versions.log`、`msvc-version.log`、`changes.json`、終了値は `exits.txt` に保存した。

Rust/Cargo 1.100.1、PowerShell 7.7.1、Python 3.14.7、GCC 16.2.0、Clang 23.1.6、MSVC x64 19.44.35230.0。UCRT64、Clang64 を PATH に追加し、Python はユーザーの `.local/bin/python3.exe`、`CYTLUS_UNIT_TEST_OUTPUT` は新規ディレクトリを指定した。以下を上から順に実行した。書式・Clippy は同じ実装・試験・文書に対する6.2の成功ログを再利用した。

| 検証 | 実測と完全ログ |
|---|---|
| `pwsh -NoProfile -File tests/run_compact.ps1` | exit 0、全32群成功。`compact.log`、`target/test-logs/20261223T001635785Z-aba5f1eabe074755972451aa3649aed8/`。Rust 3,583件成功、失敗・無視0。5.4 で修正した CLI の回帰試験を含む。スナップショット140件、GCC・Clang の O0 と O2、MSVC の O0 で各140件、スキップ0。全5構成で97は0、98・99・100は -1073740791 |
| 借用と UTF-8 の実行 | 同じ標準検証の `rust.stdout.log` で45項目に対応する38種の試験名の成功行を確認。公開例、両出力の借用、全スカラー値の走査、UTF-8 の全1,308,687入力を含む保護ページ検査が成功 |
| `pwsh -NoProfile -File tests/freestanding/run_matrix.ps1` | exit 0。140入力×8構成で構文1,120件、除外0。実行112件。 `free.log`、`target/test-logs/freestanding/20261223T005710612Z-25676/` |
| `python3 -B tests/run_docs.py` と `python3 -B tests/generic_types/docs.py --generic-functions` | 各 exit 0。21/21群、汎用関数23ブロック（`docs.log`、`generic.log`） |
| `python3 -B tests/str_operations/compat.py target/debug/cytlusc.exe --through 2.4 --scratch <evidence>/compat` | exit 0。1,191入力×2出力、2,382観測、ヘッダー319件、想定外の差分0件（`compat.log`、`compat/summary.json`、`compat/observations.json`） |
| `boundaries.py`（6.1と同じ引数、Clang64） | ASan、UBSan 各 exit 0。正常入力は両出力で0、停止は3件とも42、検出対照は各1。`clang64-address.log`、`clang64-undefined.log` と同名のディレクトリ |

Windows でのサニタイザーの成功は Clang64 に限る。GCC と MSVC の不足は1.1、UCRT64 Clang のリンク失敗は6.1に記録した。これらの構成は最終検証で未実行。WSL は6.4で同じ検証版を使う。

独立レビューは `APPROVED`。ソースのハッシュと検証結果の一致を確認し、Task 6.3 を `VERIFIED` とした。

## Task 6.4　WSL Ubuntu の実測と全45項目の照合（2026-12-23）

開始版は `dc241df`、作業ツリーは clean。6.3の記録2ファイルだけを加えた版から、Windows で検証した `e8b686537eecd618847a77fd8cb65a4892dfb530` を Linux ファイルシステムに独立展開した。`src`、`tests`、`docs` の Git ツリーは開始版と一致。製品・試験・環境全体の設定は変更していない。

外部証拠は `C:/Users/Astromeda/AI-Temp/work/str64-1797979001032/`。実行条件は `run.sh`、`versions.log`、`commands.txt`、`exits.txt`。Ubuntu 26.04.1 LTS x86_64、Rust/Cargo 1.100.1、PowerShell 7.7.0、Python 3.14.4、GCC 15.2.0。1.1の時点で既定の PATH から見つからなかった Clang は、既存の `/usr/lib/llvm-18/bin` をこの検証環境で指定し18.1.8を使用した。

### Windows と Linux の結果

| 項目 | 照合結果 |
|---|---|
| 書式・静的検査・ビルド | Linux で `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo build` は各 exit 0（`fmt.log`、`clippy.log`、`build.log`）。Windows は6.2・6.3参照 |
| 標準検証 | Linux の `pwsh -NoProfile -File tests/run_compact.ps1` は exit 1。23群成功、`io-input` 1群失敗、MSVC 専用8群は非対象（`compact.log`、`target/test-logs/20261223T010640058Z-161f02c349a64d079247f0d6259f9785/`）。後述の補完を含め Linux 対象24群を検証。Windows は全32群が exit 0 |
| Rust | 両方で共通3,580件。Windows 3,583件、Linux 3,584件、失敗・無視0。`test-name-diff.txt` の差は Windows のドライブ相対パス・標準出力の切断・既存ファイル保護の3件、Unix/Linux の非 Unicode パス・シンボリックリンク・パイプ・バックスラッシュの4件で、各 `cfg` と一致 |
| 出力と実行 | 両方でスナップショット140件、GCC・Clang × O0・O2 各140件。97の終了値は0、98〜100の停止は Linux で134、Windows で -1073740791（`*-e2e*.stdout.log`）。Windows のみ MSVC も同じ結果。Linux の float-release は glibc 等の固有検査13件を含み68件、Windows は55件。入出力3群は MSVC の2構成を含む Windows 各18構成、Linux 各16構成 |
| freestanding | `tests/freestanding/run_matrix.ps1` は両方で exit 0。構文1,120件、除外0、実行112件。Linux は `free.log`、`free-summary.json`、`target/test-logs/freestanding/20261223T014215646Z-115667/` |
| 文書 | `tests/run_docs.py` と `tests/generic_types/docs.py --generic-functions` は両方で各 exit 0。21/21群と23ブロック。`docs.log`、`generic.log` |
| 互換性 | `compat.py --through 2.4` は両方で exit 0。各1,191入力×2出力、2,382観測、うちヘッダー319件。2.2で許可した2観測を含め、OS 間で `compat/observations.json` の SHA-256 が `48d125644cd4756a2112e4ad9cf0c11dff104dba50a3eb17b0bea5946be4a6aa` と一致。想定外差分0、未観測0（`compat/summary.json`） |
| 境界と検出対照 | Linux の `boundaries.py` は GCC・Clang × ASan・UBSan 全4構成で exit 0。各構成とも正常入力は両出力で0、停止3件は42、検出対照は各1。`gcc-address.log` 等4ログと同名のディレクトリ。Windows の成功は Clang64 の2構成のみ（6.3） |

Linux の表中の相対ログパスは、外部証拠に保存した `linux-test-logs.tar.gz` 内のパス。収録一覧とハッシュは `archive-files.txt`、`archive.sha256` に記録した。

### 入力ロケールの不足と補完

初回の `io-input` は16構成とも `de_DE.UTF-8` がなく、6群中 locale だけが未実行だった（`io-first.json`、`before-locale.log`）。`locale -a` にあるのは C、C.utf8、POSIX だけ。既存の `io-printf` 検査と同様に、`localedef --no-archive -i de_DE -f UTF-8` で専用作業先にロケールを生成し、そのプロセスの `LOCPATH` で小数点がカンマになることを確認した。

`io-recheck.sh` と `io-recheck.ps1` は `tests/run_compact.ps1 -LibraryOnly` から同じ `io-input` ステップを取得し、`Invoke-CompactValidation` で全16構成を再実行した。exit 0、16/16成功。6群×16構成すべて実行し、各構成で C とドイツ語ロケールを比較した（`io-recheck.log`、`io-final.json`、`after-locale.log`、`target/test-logs/str64-locale/`）。再検証前後のコンパイラ SHA-256 は固定比較と一致。成功済みの23群は元の環境のまま証拠を再利用した。初回の標準検証全体の終了値は1のままで、OS のロケール登録は変更していない。

### 受け入れ条件と証拠の対応

各行の試験名は Windows の6.3と Linux の6.4の `rust.stdout.log` で成功を確認した。重複を除いて38種。数字97〜100は同じ番号の E2E 入力と生成 C、文書名は文書検査、行列・固定比較・ASan は上記の実行ログを指す。判定には診断位置・件数・順序を含む試験と、生成 C の実行結果を使った。

| 要件 | 判定対象 | 両 OS で成功した試験名・補足証拠 |
|---|---|---|
| 1.1 | 必ず両分岐を要求 | `borrow_text_rejections`、`borrow_text_utf8_requires_a_branch`、`borrow_text_requires_both_branches_to_leave` |
| 1.2 | 式の順序・各1回と早期脱出 | `substring_order_propagation_and_cleanup`、`utf8_operands_and_branch_exits` |
| 1.3 | 成功側だけで該当範囲を使用 | `substring_status_and_utf8_forwarding`、`public_borrowed_text_runs_design_example` |
| 1.4 | 失敗理由・失敗後の再利用 | `substring_status_and_utf8_forwarding`、`utf8_operands_and_branch_exits` |
| 1.5 | 成功側の外からの参照を拒否 | `borrow_text_rejections_have_exact_diagnostics` |
| 1.6 | 端点の変更・移動を拒否し未完了本体を検出 | `borrow_text_header_aliases_and_existing_input_bounds`、`borrow_text_completion_constants_inference_and_returns`、`completion_entry_generic_instance`、`completion_entry_literal` |
| 2.1 | 借用範囲の先頭から i64 の半開区間 | `borrow_text_rejections_have_exact_diagnostics`、`substring_status_and_utf8_forwarding` |
| 2.2 | 範囲外判定を優先。定数でも分岐 | `substring_status_and_utf8_forwarding`、97 |
| 2.3 | 空範囲を含む文字境界の判定 | `substring_status_and_utf8_forwarding`、STD |
| 2.4 | 空・末尾・NUL を保持 | `substring_status_and_utf8_forwarding`、`borrowed_bytes_lengths_and_c_ranges`、97 |
| 2.5 | リテラルや呼び出し結果の直接借用を拒否 | `borrow_text_rejections_have_exact_diagnostics` |
| 3.1 | 指定範囲の独立判定、範囲外読み取りと変更の防止 | `validate_utf8_matches_rust_at_both_page_boundaries`、97、ASan |
| 3.2 | 全スカラー値・空・NUL の受理 | `validate_utf8_matches_rust_at_both_page_boundaries` |
| 3.3 | 不正な UTF-8 は全体を拒否 | `validate_utf8_matches_rust_at_both_page_boundaries`、`substring_status_and_utf8_forwarding`、97 |
| 4.1 | 最後の読み取り後も含む重複の禁止 | `borrow_text_seven_routes_five_exits`、`borrow_text_overlap_boundaries`、`borrow_text_moved_base_is_rejected` |
| 4.2 | 共有と独立箇所を許可し、外側の保護を継続 | `borrow_text_nested_exits_preserve_outer_loan`、`borrow_text_overlap_boundaries` |
| 4.3 | 通常・return・?・break・continue の後始末順 | `borrow_text_seven_routes_five_exits`、`utf8_operands_and_branch_exits` |
| 4.4 | defer の読取り許可・変更拒否 | `borrow_text_seven_routes_five_exits`、`borrowed_bytes_propagating_indices_and_deferred_reads` |
| 4.5 | 後始末の後は再利用可能 | `borrow_text_loan_lifetime_acceptances`、`utf8_operands_and_branch_exits` |
| 4.6 | 添字を変更しても対象を維持 | `substring_order_propagation_and_cleanup` |
| 5.1 | 読み取り専用の転送・再転送 | `borrow_text_forwarding_internal`、`substring_status_and_utf8_forwarding` |
| 5.2 | 保存・返却・捕捉を拒否 | `borrow_text_value_escape_matrix`、`borrow_text_reference_and_capture_rejections`、言語仕様 |
| 5.3 | 型引数化・推論・変換を拒否 | `borrow_text_value_escape_matrix`、`strview_declaration_positions_reject_unused_signatures` |
| 5.4 | 文字・長さ・バイト・比較結果を返却 | `borrowed_iteration_handles_scalars_and_cleanup`、`borrowed_bytes_lengths_and_c_ranges`、`borrowed_comparisons_cover_both_operands_and_all_operators` |
| 5.5 | 同じ範囲の共有バイト列と長さ付き C 連携 | `borrowed_bytes_lengths_and_c_ranges`、言語仕様 |
| 5.6 | 外部・公開 C への直接指定を拒否 | `strview_declaration_positions_reject_unused_signatures`、`borrowed_bytes_reject_writes_references_and_c_strings` |
| 5.7 | 可変化・再代入・直接参照等を拒否 | `strview_mutable_parameter_is_rejected`、`borrow_text_reference_and_capture_rejections`、`borrowed_bytes_reject_writes_references_and_c_strings` |
| 5.8 | 未使用宣言でも参照型を拒否 | `strview_declaration_positions_reject_unused_signatures` |
| 5.9 | 借用名への match を拒否し他の照合を維持 | `borrow_text_value_escape_matrix`、`borrowed_comparisons_cover_both_operands_and_all_operators`、言語仕様 |
| 6.1 | 反復元を1回評価しスカラー値を順に読む | `string_iteration_public_runtime_and_demand`、`next_char_all_scalars_and_guard_page` |
| 6.2 | NUL・結合文字・4バイト文字も走査 | `borrowed_iteration_handles_scalars_and_cleanup`、97 |
| 6.3 | continue・break と後始末 | `borrowed_iteration_handles_scalars_and_cleanup`、`string_iteration_public_runtime_and_demand` |
| 7.1 | 左右4組と6演算子 | `borrowed_comparisons_cover_both_operands_and_all_operators` |
| 7.2 | 評価順・早期脱出と符号なし辞書順 | `borrowed_comparison_keeps_propagation_and_call_order`、`order_helper_compiles_and_runs` |
| 7.3 | NUL 以降を含めバイト列そのままで比較 | `string_ordering_public_runtime_and_demand`、`borrowed_comparisons_cover_both_operands_and_all_operators` |
| 7.4 | str の Ord と明示・推論 | `string_ordering_public_runtime_and_demand`、汎用関数、固定比較 |
| 8.1 | 両出力の動作・到達時だけの補助関数 | `public_borrowed_text_runs_design_example`、`borrowed_helpers_are_pruned_and_avoid_collisions`、`print_bytes_and_from_utf8_share_one_definition`、行列 |
| 8.2 | 既存 str、C の終端・埋め込み NUL、予約名 | `strview_is_reserved_at_declaration_names`、`public_borrowed_text_rejections_cover_cli_and_library`、固定比較、c-buffers-and-strings |
| 8.3 | 入力構築時の診断と停止を維持 | `public_borrowed_text_rejections_cover_cli_and_library`、98、99 |
| 9.1 | 長さは借用したバイト数 | `borrowed_bytes_lengths_and_c_ranges`、97 |
| 9.2 | 符号付き・符号なし添字と評価順 | `borrowed_bytes_lengths_and_c_ranges`、`borrowed_bytes_propagating_indices_and_deferred_reads` |
| 9.3 | 範囲先頭から継続バイトも取得 | `borrowed_bytes_lengths_and_c_ranges`、97 |
| 9.4 | 負・末尾・空などで読み取り前に停止 | `borrowed_bytes_trap_before_reading_outside_the_view`、100 |
| 9.5 | 長さ・添字への代入を拒否 | `borrowed_bytes_reject_writes_references_and_c_strings` |
| 9.6 | 長さ・添字の個別参照を拒否 | `borrowed_bytes_reject_writes_references_and_c_strings` |

### 設計と実装の照合

- `Statement::BorrowText` と `TextSource` は構文解析から意味解析へ渡り、既存の完全式検査と場所の重なり判定を使う。成功側の貸出は `Frame` に置き、7種の書き込み経路と5種の抜け方を再検証した。具体化後の完了検査は `semantic/moves/completion.rs` に分け、通常関数、具体化、無名関数の検査漏れを検出する。
- 型の記録と到達性から必要な C の名前と補助関数を選ぶ。未使用の `SubstrError` は出力せず、`io.print_bytes` とは検査関数を共有する。既存の `str` の C 表現、添字の停止経路、スライスの規則、C 連携と入出力の契約を維持した。所有文字列や一般のパターン分岐は追加していない。
- 設計のファイル配置との違いを確認した。`text_operand` と分岐外の `from_utf8` の拒否は、既存の型付け入口がある `semantic/typing.rs` で扱う。`patterns.rs` と `generic_types/uses.rs` は既存の共通走査で両分岐をたどる。入力・両端・結果の退避には専用の `TempRole` 4種を増やさず、`cnames.rs` の `SubstringNames` と `codegen/borrow_text.rs` の文ごとの C ブロックを使った。評価順・入れ子・衝突は上表の試験と5.2・5.4の記録で確認した。freestanding は既存の行列が新しい E2E 入力も列挙し、専用の停止検査は `boundaries.py` が既存のハンドラーを使う。
- 既存の記録にある差も保持した。ループ更新前の復元は通常終了経路にも必要（1.3）。`Loan.name` は位置と名前が必要なので `Identifier` への参照（4.1）。値を返す入れ子の `if` 条件では既存の `let … in` が有効（3.1・4.3の追加検証）。承認済みの設計・要件は変更していない。

独立レビューは `APPROVED`。ソースのハッシュと検証結果の一致を確認し、Task 6.4 を `VERIFIED` とした。


## Task 7.1 — v0.3 の負の添字を照合する基準と比較器

2026-12-25 の保存ログを照合した。6.4以前の記録は変更していない。ここからの証拠は、
一時作業領域内の実行ID `owned-string-20261224-fj825e7c/resume-ci-710` を基点とする。
以下のログ名はすべてこの基点からの相対パス。

Task 7.1 の開始版は `948be9673eed95c623c440b39c6eb37bfe0d9382`、
完了版は `5414a628432d80cc10dbe0a7d0b87bfb13caf529`。
このタスクでコンパイラは変更していない。`owned-string` 6.3 の開始版
`b1d721e8fefbae78195165200935401c54b7f73f` の基準を引き継ぎ、
従来比較器・固定物・許容差を維持したまま、統一後専用の比較器と再現手順を追加した。

| 検証 | 結果・終了値 | 完全ログ・入力 |
|---|---|---|
| Windows の従来比較 `tests/owned_string/compat.py --through 6.2` | 14,578観測、失敗0、終了0 | `pre71/win.cmd`・`win.log`・`win.exit`、`pre71/cmp/` |
| WSL Ubuntu の同じ比較 | 14,578観測、失敗0、終了0 | `pre71/linux.cmd`・`linux.log`・`linux.exit`、`pre71/linux.sh`、`pre71/wsl-cmp/` |
| 新比較器の自己試験 `index_compat.py --self-test` | 14,578件、必須変更2件、117,587負の対照、終了0 | `impl71/final/self-test.command.json`・`self-test.stdout`・`self-test.stderr`・`self-test.exit`、`self-test/` |
| 独立した診断全文と両変更の受理・改変拒否 | 成功、終了0 | `impl71/final/acceptance.*` |
| 入力形式・観測集合の境界 | 17拒否対照、全コーパスのCLI正例、診断位置と下線を照合、終了0 | `impl71/final/boundary.*`・`boundary-controls.json`、`control-observations/` |
| 正しい統一後観測のCLI比較 | 失敗0、終了0 | `impl71/final/cli-positive.*` |
| 変更前の出力を新比較器へ指定 | 指定2件を検出し終了1（想定どおり） | `impl71/final/old-output.*` |
| Python `-O` | 従来実行器のassertion無効化を拒否し終了1（想定どおり） | `impl71/final/optimized.*` |

`pre71/rev.txt` は開始版とソースアーカイブのハッシュを保存している。
Windows・Linux の両方で、3群は `frozen` 2,382件、`allocator` 11,208件、`owned` 988件。
両OSの各群の観測ファイルは同一バイトであり、ハッシュは次のとおり。

| `<群>.observations.json` | 統一前のSHA-256 |
|---|---|
| `frozen` | `1ee43e8d1e3abc96039b1e8374d4a4bba6f5c1ed5f2982c8ae37175b17a969cc` |
| `allocator` | `cf9dbd46585139b5d043b8c497afda9f7e27142187a991a6b118caa3e7ff2d99` |
| `owned` | `cdfa03a940f79a721eccc86ae59e873bf4a785401eee9562819301221303642d` |

固定入力3群のハッシュ、独立に定めた変更2件の診断全文、再現コマンドは
[`tests/str_operations/README.md`](../../../tests/str_operations/README.md#v03-の負の添字の固定比較task-71) に記載した。
比較器は欠落・追加・対象外変更、診断2件それぞれの改変、旧出力の残存、ヘッダー不在と空ヘッダーの違いを拒否する。
自己試験の期待値を統一後のコンパイラ出力から作成していない。

`impl71/final/audit.json` は対象2ファイルのハッシュ、LF、従来READMEの保持と差分検査の終了0を記録する。
`cccc --no-cache --table tests/str_operations/index_compat.py` とJSON計測は終了0、1ファイル・13関数・解析エラー0。
`self_test` の認知的複雑度は37、循環的複雑度は20（最大値）。完全出力は `impl71/final/cccc-{table,json}.*`。
新規比較器なので変更前の関数値はない。独立レビューで必須修正なし。
要件8.1〜8.4・9.4に対する比較基準の証拠であり、製品全試験の完了を示すものではない。

## Task 7.2 — 3型の1バイト添字の負値判定を統一

開始版 `5414a628432d80cc10dbe0a7d0b87bfb13caf529` から
`5e54d87652433ef5bbd8042c0a9c36d21dc74e9a` までの実装を確認した。
`type_index_access` で、基底の型と添字の整数型を確認した後に `str`・`strview`・`string.String` の
負の整数リテラルの判定を共通化した。動的な範囲検査の生成には変更を加えていない。

REDでは新規拒否試験を変更前に実行し、負値が受理されて `unwrap_err()` が失敗した。
`impl72/red.log`・`red.exit` は1件失敗・終了101を保存する（当時の試験入口は `tests/string_indices.rs`）。
最終的な入口は `tests/str_operations.rs` 内の `indices` モジュール。

| 検証 | 成功数・終了値 | 完全ログ |
|---|---|---|
| `cargo test --test str_operations` | 8件、終了0 | `impl72/static4.log`・`static4.exit` |
| `cargo test --lib codegen::borrow_text_tests` | 15件、終了0 | `impl72/runtime3.log`・`runtime3.exit` |
| `cargo test --lib owned_string_index` | 10件、終了0 | `impl72/owned-indices.log`・`owned-indices.exit` |
| `cargo test --lib semantic::allocator::tests::access` | 40件、終了0 | `impl72/allocator-access.log`・`allocator-access.exit` |
| `cargo test --lib subslices` | 6件、終了0 | `impl72/subslices.log`・`subslices.exit` |
| `cargo test --lib semantic::borrow_text_tests` | 18件、終了0 | `impl72/borrow-semantic.log`・`borrow-semantic.exit` |
| `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`git diff --check` | 各終了0 | `impl72/{fmt,clippy,diff}.log`・同名 `.exit` |

主試験23件と既存の回帰試験74件を区別している。回帰試験の正確なコマンドと環境は `impl72/checks.py`。
途中の `static.log`・`static3.log`・`runtime.log`・`runtime2.log` にある失敗を成功として扱わず、
入力と位置の修正後の `static4`・`runtime3` を最終証拠とする。
最終試験は両プロファイル、CLI・ライブラリ、3型、リテラル・括弧・接尾辞・多重負号・`-0` を含む。
全診断の文言・位置・件数・順序、終了値、Cとヘッダーの有無、型エラーと所有一時値の診断順序を確認した。
動的負値と `0 - 1`、長さ以上・空・符号なし最大値の停止、評価順、部分文字列の失敗分岐、
バイト列範囲と配列・スライス・ブロックの従来の診断も確認した。

追加の公開CLI比較 `probes-pre71/results.json` と `probes-post72/results.json` は各74件。
3型・2出力のうち `str`・`strview` の負値5式×2出力×2型の20件だけが予定どおり変わり、
残り54件は終了値・標準出力のハッシュ・診断全文・ヘッダーのハッシュが一致した。
各入力、標準出力、標準エラー、ヘッダーは両ディレクトリのケース別フォルダーに保存されている。

### 両OSの固定比較と対象版

`post72/rev.txt` の開始版に `post72/overlay.json` の4ファイルを重ねたソースで比較した。
これら4ファイルのハッシュが完了版の実ファイルと一致することを改めて確認した。
差分の帰属は開始版＋このオーバーレイで固定し、当時未コミットだった実装を版名だけで推定していない。

| 対象ファイル | SHA-256 |
|---|---|
| `src/semantic/typing.rs` | `f26dfae39ed153b35d00c8048918cd09c3c6540dfca87a40080fdbe1625641d9` |
| `src/codegen/borrow_text_tests.rs` | `875d5da598e5927df9e09584dbcbe37bac59db3b9533dcd06bb15a8e70c89350` |
| `tests/str_operations.rs` | `d10243abf25cae33a8d19d26a352a241baeec972ef5b2660612740cf4f264233` |
| `tests/str_operations/indices.rs` | `f365487d51c5a3713324b19748654a9665fa7048b6dcb032fa98bfa38818e004` |

| 構成 | 固定比較 | 終了値・完全ログ |
|---|---|---|
| Windows / hosted・freestanding | 14,578観測、予定の2変更、他14,576件の全バイト一致 | 0、`post72/win.cmd`・`win.log`・`win.exit`、`post72/cmp/` |
| WSL Ubuntu / hosted・freestanding | 同14,578観測、同じ2変更、他14,576件の全バイト一致 | 0、`post72/linux.cmd`・`linux.log`・`linux.exit`、`post72/linux.sh`、`post72/wsl-cmp/` |

コマンドは `index_compat.py --compiler <保存済みコンパイラ> --before <pre71のOS別観測> --scratch <OS別出力>`。
いずれも群別件数は2,382・11,208・988で、失敗0。変更対象は
`allocator:embedded/b8737da87c674c93/main.cyt` の両出力のみ。
終了1・標準出力なし・ヘッダーなし・位置5:33の診断全文が7.1の期待値に一致した。
統一後の `allocator.observations.json` は両OSとも
`813bb02d9b14f23c4fbff6a9a6c74ea48db8252a69bf4f3c1915c187684bdf2c`。
他2群のハッシュは7.1の表と同じ。全観測・入力のハッシュと失敗一覧はOS別の `summary.json`。
WindowsコンパイラのSHA-256は `f02632697c53b02484469e46a216b6a3fea30f771cf591d6c0e7e35d175661b5`、
Linuxは `4159380fc744067df8ec023cb61b00b05ec6d648ab21d81af1f14b7232192e58`。

`cccc 1.8.0` の `--no-cache --table` とJSONの終了値は0。既存3ファイルの変更前は
658関数、変更後は新規試験ファイルを含む4ファイル・669関数、どちらも解析エラー0。
新規ファイル分を含む集計同士を同一対象の増減とは扱わない。
共通の既存関数 `type_index_access` は認知的31→32、循環的31→30。
完全な対象・関数値は `impl72/measure.py`・`baseline-all.{json,table}`・`after.{json,table}`・同名の終了値。
独立レビューで必須修正なし。要件2.2・5.5・8.1〜8.4・9.2〜9.4と設計6の変更に対応する。

## Task 7.3 — 利用者向け説明と統合検証

対象は `5e54d87652433ef5bbd8042c0a9c36d21dc74e9a` に文書変更を重ねた版。
`docs/LANGUAGE_SPEC.md` の文字列・所有文字列・借用文字列の説明を共通規則に揃え、
v0.2との非互換、静的拒否と実行時停止の区別を記した。
`docs/RELEASE-v0.3.0.md` は `UNRELEASED` とし、公開・リリースの完了を表していない。

既存の `post72/s/target/debug/cytlusc.exe` を用いて、追加した本文からコードブロックと診断を抽出し、
掲載表の式を3型・両出力で確認した。コンパイラの新規ビルドは行っていない。
`check73.py` は終了0。66コンパイル事例、GCC・Clangによる20実行、完全診断2件の照合が成功。
拒否例は `main.cyt:1:34` に単一診断、終了1、C・ヘッダーなし。
変数の負値と `0 - 1` はコンパイルを通過し、hostedのSIGABRTまたはfreestandingの停止ハンドラーを
検証用Cで終了99として捕捉した。`-0`・二重負号・部分文字列の負の端点は予定どおり終了0。
文書に掲載した2つのCytlus例は改変せずにコンパイラへ渡し、C側にのみ停止の観測器を追加した。

実行コマンドは `python3 <実行IDの基点>/check73.py`。
集計・文書ハッシュ・全診断は `impl73/direct-summary.json`、終了値は `impl73/direct.exit`、
各ケースの完全ログは `impl73/<ケース>-<出力>/` 内の `*.command.json`・`*.stdout`・`*.stderr`・`*.exit`。
7.1・7.2から再利用した証拠の照合結果は `impl73/evidence-summary.json` に保存した。
文書のみの変更なのでREDとコード複雑度の新規計測は対象外。

### 統合結果と最終版（2026-12-25追記）

上記の初回実測と7.1・7.2の保存記録は、実行当時のコミットIDのまま保持した。
文書検査器の修正 `0e625e8105471682ed8fdd184b8d7628f19c175c` を前提に履歴を積み直した後、
対応する版は次のとおり。公開文書2件の内容は初回実測から変わっていない。

| 段階 | 初回証拠の版 | 積み直し後の版 |
|---|---|---|
| 7.1開始 | `948be9673eed95c623c440b39c6eb37bfe0d9382` | `ae0361f20aa4be18ec808b401dae0b8246c070da` |
| 7.1完了・7.2開始 | `5414a628432d80cc10dbe0a7d0b87bfb13caf529` | `0d08dc601ee50c837029c36e22eac018f374bc3e` |
| 7.2完了・7.3対象 | `5e54d87652433ef5bbd8042c0a9c36d21dc74e9a` | `6fa84a3159fafa0cf1214433674b0f85ddeb245e` |

最終対象は `6fa84a3159fafa0cf1214433674b0f85ddeb245e` ＋公開文書2件。
`5e54d87..6fa84a3` の差は `tests/traits/docs.py` だけで、コンパイラの `src` ツリーは同じ。
7.1の比較器・README、7.2のオーバーレイ4ファイル、初回文書ハッシュの一致を `auditD.py` で照合した。
7.1の両OS固定比較と7.2の予定された2変更・他14,576件の一致、7.3の直接検査を再利用できる。
変更後の出力で期待値を更新していない。

以下では従来の実行IDの基点を `V`、同じ一時作業領域内の別実行ID `idx73b-5e54d87` を `B` と記す。
`B` は名前に旧IDを含むが、`B/snapshot.json` のHEADは最終版 `6fa84a3`。
Windows初回は `V/win73/snapshot.json`、最終Windowsは `B/snapshot.json`、
Linux初回は `V/linux73/files.sha256`、修正後は `V/linux73/fixed.sha256` で入力を固定した。
Linuxの変更は検査器1ファイルだけ。修正後の3,733ファイルは最終Windowsと全件同じハッシュだった。
完全な照合ログは `V/audit-final.log`（UTF-16、両OS監査の終了0）。
この照合は本節追記前のソース・入力・公開文書を対象とし、本節自体の検証を循環して主張しない。

### 実行環境と統合検証

| ツール | Windows | WSL Ubuntu |
|---|---|---|
| Rust | 1.100.1 | 1.100.1 |
| GCC | MSYS2 ucrt64 16.2.0 Rev7 | Ubuntu 15.2.0 |
| Clang | MSYS2 23.1.6 | Ubuntu 18.1.8 |
| Python | 3.14.7 | 3.14.4 |
| PowerShell | 7.7.1 | 7.7.0 |

バージョンの完全出力は `B/{rustc,gcc,clang,python,pwsh}.log` と `V/linux73/` の同名ログ。
Windowsの通常PATHは ucrt64、clang64 の順、サニタイザーでは clang64 を先頭にした。
正確なコマンドと環境は `V/win73.py`・`V/winB.py`・`V/linux73.sh`・`V/linuxfix.sh`、
終了値は `B/commands.txt`・各 `.exit`、`V/linux73/{commands,exits}.txt` に保存した。
各環境の重い試験群は直列実行した。Windows初回の標準検証は単独実行であり、他の試験群を重ねていない。

| 検証 | Windows | WSL Ubuntu | 完全ログ |
|---|---|---|---|
| `tests/run_compact.ps1` | 初回32段階中31成功、`msvc-e2e` のみ失敗、全体終了1。後述の隔離再検証で同段階成功 | 対象24段階すべて成功、終了0。MSVC専用8段階はOS対象外 | `V/win73/compact.log`、`B/compact.log`、`V/linux73/compact.log` |
| Rust試験（標準検証内） | 3,837成功、失敗・無視0 | 3,838成功、失敗・無視0 | OS別標準検証の `rust.stdout.log`・`rust.stderr.log` |
| `cargo fmt --check` | 終了0 | 終了0 | `B/fmt.log`、`V/linux73/fmt.log` |
| `cargo clippy --all-targets -- -D warnings` | 終了0 | 終了0 | `B/clippy.log`、`V/linux73/clippy.log` |
| `cargo build --locked --offline` | 終了0 | 終了0 | `B/build.log`、`V/linux73/build.log` |
| `tests/freestanding/run_matrix.ps1` | 構文1,120（140入力×8）、実行112、skip 0、終了0 | 同件数、skip 0、終了0 | `B/free.log`、`V/linux73/free.log` |
| `tests/run_docs.py` | 22/22、終了0 | 初回21/22・終了1、検査器修正後22/22・終了0 | `B/docs.log`、`V/linux73/docs.log`・`docs-fixed.log` |
| `tests/generic_types/docs.py --generic-functions` | 23ブロック（受理10・拒否13）、67コマンド、終了0 | 同件数、終了0 | `B/generic.log`、`V/linux73/generic.log` |

追加のRust 1.101でのClippyも終了0。保存ログは `V/clippy72-101.log`・`clippy72-101.exit`。
LinuxのMSVC専用8段階は `msvc-e2e`・`msvc-arith`・`msvc-float`・`msvc-c-interop`・
`msvc-c-scalar-types`・`msvc-c-float-boundary`・`msvc-c-buffers-and-strings`・`msvc-c-callbacks`。
Windowsではこれらも対象として実行した。

Rustの件数差は共通3,834件に加えWindows固有3件、Linux固有4件で説明できる。
全成功名の差は `V/rust-os-diff.txt`、Linuxの全成功名は `V/linux73/rust.stdout.log`。
次の実ソースの条件と一致し、欠落や無視による差ではない。

| 対象OS | 固有の試験と条件 |
|---|---|
| Windows | `filesystem_drive_relative_imports_stay_on_the_root_drive`（`src/modules.rs:1758`、`cfg(windows)`） |
| Windows | `disconnected_standard_output_is_an_error`（`src/main.rs:200`、`cfg(all(windows, test))`） |
| Windows | `emit_header_replace_failure_preserves_existing_file_and_cleans_temporary_file`（`tests/cli.rs:292`、`cfg(windows)`） |
| Linux | `emit_header_accepts_non_unicode_output_path`、`emit_header_protects_symbolic_link_aliases_of_inputs`（`tests/cli.rs:315,335`、`cfg(unix)`） |
| Linux | `root_source_from_a_pipe_is_compiled_on_the_first_read`（`tests/cli.rs:531`、`cfg(target_os = "linux")`） |
| Linux | `filesystem_imports_preserve_backslashes_in_unix_names`（`tests/modules_cli.rs:153`、`cfg(unix)`） |

### WindowsのMSVC失敗と出力先の長さの切り分け

初回の `msvc-e2e` は140件中139成功、1件のCコンパイル失敗、skip 0。
対象は `82_array_assignment_outer_index_trap_precedes_inner_spin`、診断はC1083
（`Cannot open compiler generated file: '': Invalid argument`）。
生成CのSHA-256は `48a5c281b44a9c10ad72ca01a915a5a496b1f96b7afd82a5b9500590b011ee81`。
`V/pathcheck.ps1`・`V/pathcheck.log` は、この同一Cとコンパイラでオブジェクト出力先の長さだけを変え、
267・260文字では終了1、259・231文字では終了0になることを記録した。
生成Cの内容による失敗ではなく、MSVCの出力パス長に依存する環境条件を再現した証拠である。

短い隔離先 `B` でも同じCハッシュを確認し、`V/recheck.ps1` が
`tests/run_compact.ps1 -LibraryOnly` から `Get-CompactValidationSteps` の `msvc-e2e` だけを選び、
既存の `Invoke-CompactValidation` で再検証した。結果は140/140、失敗・skip 0、終了0。
完全ログは `B/compact.log` と
`B/s/target/test-logs/msvc-recheck-69f7eecd12d54a21bf3aadb9147b95e4/`。
初回31段階と再検証1段階を合わせて必要な32段階を確認したが、
単一のWindows全体コマンドが終了0になったとは主張しない。
初回の全体終了1とパス長の制限は保存し、成功した再実行だけで修復を認定していない。

### 文書検査器の差分と境界の実行検証

Linux初回の失敗は `tests/traits/docs.py --document` の、STDに追加済みの所有文字列バイト列例を
traits用マーカー必須例として数えてしまう不整合だった。公開文書とコンパイラは変更せず、
前提コミット `0e625e8` が検査器だけを修正した。
`V/docfix/controls.log` はSTD・TRAITSの9種類の破損対照がすべて拒否されたことを示す。
検査器のSHA-256は `145c44c67fa2085f78d0e523cb12ead38c01c943175c44ae82ebf4e9935c6d5d`。
Linuxではこの1ファイルを重ねて22検査器を再実行し、Windowsの最終隔離版にも同じ検査器を含めた。

| サニタイザー構成 | 終了値 | 完全ログ |
|---|---|---|
| Windows clang64 Clang / ASan | 0 | `B/address.log`・`address.exit`、`B/address/` |
| Windows clang64 Clang / UBSan | 0 | `B/undefined.log`・`undefined.exit`、`B/undefined/` |
| Linux GCC / ASan・UBSan | 各0 | `V/linux73/gcc-{address,undefined}.log`、対応する `commands.txt`・`exits.txt` |
| Linux Clang / ASan・UBSan | 各0 | `V/linux73/clang-{address,undefined}.log`、対応する `commands.txt`・`exits.txt` |

いずれも `tests/str_operations/boundaries.py` を保存コンパイラで実行した。
各構成で検出能力の負の対照は想定どおり終了1、`97_str_bounds` はhosted・freestandingとも終了0、
`98_str_slice_trap`・`99_str_index_trap`・`100_str_byte_trap` のfreestanding実行は停止ハンドラーの終了42。
読み越しの検査と、期待した範囲違反による停止を区別した。
Windowsで今回実行したサニタイザーはclang64の2構成であり、ucrt64 GCC・ucrt64 Clang・MSVCの
サニタイザー成功を主張しない。LinuxのMSVCは対象外。

Windowsの完全な段階別ログは初回の
`V/win73/s/target/test-logs/20261225T043232981Z-62bda2c618b54b25acadcb9e4212bc5a/` と `B/s/target/test-logs/`、
Linuxの段階別ログは `V/linux73/logs.tar.gz` に保存した。
Linux標準検証の実行IDは `20261225T051812102Z-267501026cd64163aca887f080e20ad1`、
freestandingは `20261225T055513268Z-865818`。
Windows最終freestandingは `20261225T061213906Z-15648`。
ログ内の絶対作業パスは実行時の記録であり、本節では個人パスを使わず相対参照にした。

以上は要件8.1〜8.4・9.2・9.4、設計6とTesting Strategyの統合証拠である。
OS固有試験、MSVCの出力パス条件、文書検査器の差分と再検証を説明した。
Task 7.3の独立レビューと完了判定、feature全体の承認・公開は、この記録では行っていない。
