# char-type 検証記録

## 7.3 開始版との生成物の比較

- 日時: 2026-12-20
- 対象: `spec/char-type` の `72b9e55`（Windows、MSYS2 の gcc・clang を PATH の先頭に置いた Git Bash）。比較に使ったコンパイラは `target/debug/cytlusc.exe`（SHA-256 の先頭 `f3f14eaf1126f488`）。
- 基準: 開始版 `79a00d5` のコンパイラで保存した 1,174 入力 × hosted・freestanding の 2,348 件（`tests/char_type/compat/inventory.json.gz`）。
- コマンド: `python3 -X utf8 -B tests/char_type/compat.py . target/debug/cytlusc.exe <新しい出力先>`
- 結果: 終了コード 0、`PASS char-type compatibility: 2348 observations (1174 inputs), 0 differences`。
- 意味:
  - 生成 C（標準出力のハッシュ）と終了コードは、全件で開始版と一致した（要件 8.1）。
  - 診断の差分は、タスク1で事前に固定した意図した差分だけだった。`match` の対象の型の一覧に `char` が加わる診断（`docs/TAGGED_UNIONS.md` の例 003 と `tagged_unions/unit_bare`）と、名前に `char` を使う確認用の入力の拒否・後続の診断（`char_name_*`、完全一致で固定）である。
  - std の互換性の入力（root の `fn n()`・`fn value()`・`fn char_from_u32()`）と io の互換性の入力（root の `fn value()`・`fn dest()`・`fn leaf_char()`）でも、関数の C 名は開始版と同じだった。
- 各タスクの完了時にも同じ比較を行い、すべて差分なしだった。

## 9. 同一版の全体検証（2026-12-20〜21 JST）

検証版は両環境とも `10f04940a6ec7624762ef32f46f25de7105fc662`。この後の完了記録は本ファイルと tasks.md のチェックだけ。要件・設計は spec.json の LF ハッシュと一致。タスクの承認ハッシュは fa309cc 時点の本文と一致し、その後の差分は進捗と 7.2 の追記。承認記録は変更していない。

| 環境 | `pwsh -NoProfile -File tests/run_compact.ps1` | `python3 -X utf8 -B tests/run_docs.py` |
|---|---|---|
| Windows | 32段成功、Rust 3,494件、snapshot 136件、io-printf 18構成、終了0 | 20/20、終了0 |
| WSL Ubuntu 26.04.1 | 24段成功、Rust 3,495件、snapshot 136件、io-printf 16構成、終了0 | 20/20、終了0 |

実行した段の失敗・スキップ・無視は0。Ubuntu の MSVC 専用8段は対象外で、Windows で全て実行した。生成 C のビルド・実行は GCC、Clang、Windows の MSVC の E2E で確認。7.2 の当初の記載と異なり、io は freestanding と共通の E2E・snapshot には入っていない。出力は hosted の専用試験でコンパイル・実行してバイト列と失敗を検査した。io の生成 C 全文を固定する試験とは区別する。

- Windows の初回は int-text の固定件数が古く失敗。旧 83,163 件に、文字の通常幅 8値×4幅、左寄せ 4値×4幅、最大幅1件を加え、各構成 83,212 件とした。実測から期待値を生成せず、構成ごとの完全一致を維持した。変更は tests/io_printf/suite.py の定数だけ。cccc --no-cache の前後は1ファイル9関数、解析エラー0、validate の認知的複雑度14・循環的複雑度7で不変。
- Ubuntu 初回は io-input の locale 群だけ全16構成で未実行（終了3）。OS のロケールは C、C.utf8、POSIX のみ。専用 LOCPATH に `localedef --no-archive -i de_DE -f UTF-8 "$LOCPATH/de_DE.UTF-8"` で生成し、小数点がカンマになることを確認して標準検証全体を再実行。io-input は16/16成功。
- ローカルログは `C:/Users/Astromeda/AI-Temp/work/char9-10f04940a6ec7624762ef32f46f25de7105fc662/` の win.log、win-docs.log、ubuntu.log、ubuntu-docs.log。linux.log は初回失敗。各 checkout の target/test-logs/ 以下の実行 ID は Windows が `20261220T142506300Z-e917ec6f662144fc8f2831a419eafe8c`、Ubuntu が `20261220T154650568Z-caa4d89548574eee81529c80a975d93c`。
- 変更の影響を受けない補足検証は fdd49fd の Windows ログ（同 work 配下の char-t9/win_rest.sh、win_summary.txt、win_*.log）を再利用。fmt、Clippy、全ターゲット試験、freestanding（構文1,088件・実行112件）、比較2,348件と自己試験、出力バイト列・失敗検査はいずれも終了0。旧 win_io_printf_suite.log の失敗は上記再検証で解消。

### 受け入れ条件と証拠

全43項目。表中の行番号は検証版のもの。C は `tests/char_type.rs`、L は `src/lexer.rs`、P は `tests/io_print.rs`、F は `tests/io_printf.rs` を指す。Rust の試験は標準検証の rust 段で実行する。

| 要件 | 試験・確認内容 |
|---|---|
| 1.1 | C:29, 203, 985 — 型名、スカラー値、サロゲートと上限超過の拒否 |
| 1.2 | C:29, 429, deeply_nested_char_calls_spill_through_the_call_sequence — 変数、引数、戻り値、複合型、汎用型、深い呼び出し |
| 1.3 | C:429 — peek、bump、first、fill で参照とスライスの読み書き |
| 1.4 | C:224 — Copy、Eq、Ord の境界と汎用関数 |
| 1.5 | C:66, a_field_named_char_keeps_its_existing_c_keyword_diagnostic — 予約位置と C キーワードの制約 |
| 1.6 | C:540 — 外部 C、export、repr(C) とヘッダー生成時の拒否 |
| 1.7 | C:510 — const と const fn での型・リテラルの拒否 |
| 1.8 | C:29, 925、freestanding/run_matrix.ps1 — 両プロファイルでの実行と停止先 |
| 2.1 | L char_literals_hold_one_scalar_value、C:203 — ASCII、ひらがな、補助平面 |
| 2.2 | L char_literals_hold_one_scalar_value — エスケープの復号 |
| 2.3 | L char_literal_errors_cover_the_whole_literal_and_recover、unterminated_char_literal_ends_at_line_break_or_eof — 不正な文字、診断範囲、回復 |
| 2.4 | L byte_and_char_literals_are_told_apart — バイトと文字の区別 |
| 3.1 | L unicode_escapes_in_strings_decode_to_utf8_and_keep_embedded_nul、char_literals_hold_one_scalar_value — 文字列と文字での復号 |
| 3.2 | L char_literal_unicode_escape_errors_point_at_the_escape、invalid_unicode_escapes_report_the_designed_range_and_recover — 無効な値と診断位置 |
| 3.3 | 同じ L の2試験 — 桁数、非16進数字、波括弧の誤り |
| 3.4 | L unicode_escapes_in_strings_decode_to_utf8_and_keep_embedded_nul — 埋め込み NUL |
| 3.5 | L byte_literals_keep_their_diagnostics_for_unicode_escapes — バイトリテラルの既存診断 |
| 4.1 | C:162 — 境界値を含む6比較 |
| 4.2 | C:343–361 — u32、str、接尾辞なし整数との比較を拒否 |
| 4.3 | C:246 — 単項、算術、ビット、シフト、論理、複合代入の拒否 |
| 5.1 | C char_patterns_branch_correctly_in_every_position_in_both_profiles、C:674 — 文字、範囲、選択と照合の生成 |
| 5.2 | 同じ分岐試験と C:870、a_failing_char_let_else_runs_the_else_block — 入れ子、束縛、ガード、let else |
| 5.3 | C:878, 891 — サロゲートをまたぐ範囲と到達不能判定 |
| 5.4 | C:818, 844, 878 — 文字の反例、入れ子、値域の境界 |
| 5.5 | C:754–764 — 空範囲と逆順の診断 |
| 5.6 | C:703 — 双方向の型の取り違え |
| 6.1 | C:925 — char から u32 への往復 |
| 6.2 | C:904, 925 — u8 の拡張 |
| 6.3 | C:925, 1002, 1071 — u32、接尾辞なしリテラル、負の値、期待型の適用範囲 |
| 6.4 | C:985 — 定数のサロゲートと上限超過を拒否 |
| 6.5 | C:961、tests/freestanding/run_matrix.ps1 — 実行時の異常終了と trap handler |
| 6.6 | C:1116 — std.char_from_u32 の両端と無効値での Some / None |
| 6.7 | C:1017 — 逆方向の縮小など未対応の変換を拒否 |
| 7.1 | P:724、tests/io_print/verify_bytes.py・verify_failures.py — stdout、stderr、改行、参照、書き込みと flush の失敗 |
| 7.2 | P:724 — show::<char> 経由の io.Print |
| 7.3 | F printf_writes_characters_as_utf8_with_byte_width_padding、sprintf_writes_characters_and_leaves_the_buffer_untouched_when_too_small、verify_bytes.py の only-c — NUL、UTF-8、バッファ境界 |
| 7.4 | tests/io_printf/verify_int_text.py の char_rows、verify_bytes.py の printf-width — バイト幅、左寄せ、切り詰めなし |
| 7.5 | F:121 と書式引数の型検査 — フラグ、精度、Unicode エスケープ後の位置、型不一致 |
| 7.6 | P:1710 — freestanding で同梱 io が解決されないこと |
| 8.1 | 上記 7.3 と比較器の自己試験 — 生成 C、終了状態、許可した診断差分、名前衝突 |
| 8.2 | docs/LANGUAGE_SPEC.md の文字型の節と tests/run_docs.py — 実行例と拒否例 |
| 8.3 | 同仕様書の文字列・書式節、F:121、verify_bytes.py — Unicode エスケープと %c |
| 8.4 | docs/STD.md:215、docs/TRAITS.md:53 と io.Print の記述、文書検査、C:224, 1116、P:724 |
