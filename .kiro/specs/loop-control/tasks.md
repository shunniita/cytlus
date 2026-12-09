# 実装計画 (Implementation Plan)

要件6群26基準（`requirements.md` UTF-8 LF SHA-256 `f00e4b3cc884cf92ef8d31ba4d8e01430bb25a923c44958c0703d8461e89600d`）と設計（`design.md` SHA-256 `441871b9e738816232f08f30b3d4caed5cfd6e95b28f5bd3db7793a4a12c322a`）に対応する。工程の進行許可は `workflow-delegation.md` による仮決定で、正式なhuman承認は保留する。

## 共通の規則

- AST・意味解析コンテキスト・所有権データフロー・Cコード生成の形式を共有するため、`(P)` を付けたものを除き記載順に直列で実装する。各sub-taskは1回の実装依頼で終わる大きさとする。
- 各sub-taskの完了時に `cargo build` と `cargo test`（既存テストを含む）が通り、Task 1の互換比較スクリプト `tests/loop_control/compat.ps1` が通る状態を保つ（要件6.1）。
- `"break"` および `"continue"` は `TokenType` に追加せず `TokenType::Ident` として字句解析し、直後がセミコロンである場合（`&& self.peek_token_is(&TokenType::Semicolon)`）のみ文頭で構文制御文として認識する。
- 変数名・関数名・構造体フィールド名等の識別子位置（`let break = 1;` 等）に置かれた場合は現行どおり C 予約語診断（`tests/cli.rs:698-752`）を出力し、既存プログラムの受理・診断・生成Cコードはバイト単位で一切変更しない（要件6.1）。
- `defer` 文の本体内（内部にネストされたループを含む）での `break` / `continue` は、C ラベル重複エラー（`error: duplicate label`）を防止するため一貫して禁止し、静的診断を出力して C コード出力を抑止する（要件3.4）。
- 不正な文脈（ループ外、`defer` 内）の `break` / `continue` を診断した後も、後続する独立した文の解析と診断を継続する（要件5.4）。
- 互換比較の目録（入力一覧・ハッシュ・期待される変化）は `tests/loop_control/compat/inventory.json` に配置する。基準の出力（生成C・診断）は `target/test-logs/loop-control/compat-baseline/` に置き、無ければ開始版コミット `b4c02c5` から再構築する。

- [x] 1. 開始版の互換比較の基準を作る
  - 開始版 `b4c02c5`（`spec/loop-control` と `spec/let-patterns` のマージベース）の `cytlusc` を `target/wt-lc-base` の専用worktreeでビルドする比較スクリプト `tests/loop_control/compat.ps1` を作る（`tests/let_patterns/compat.ps1` を複製・適合）。基準の出力（生成C・診断・exitコード）は `target/test-logs/loop-control/compat-baseline/` に記録し、破損・欠落時はスクリプトが開始版から再構築する。
  - 比較対象目録 `tests/loop_control/compat/inventory.json` を用意する。比較対象は `examples/`、`tests/e2e/cases/*.cyt`、`tests/cli.rs`、`tests/tuple_let_bindings.rs`、および既存の主要テストケースとする。
  - 開始版で受理された入力は生成Cのバイト完全一致、拒否された入力は診断の一致を要求し、1バイト改変した生成Cや欠落入力を検知する負対照（`-NegativeControls`）で確認する。
  - 開始版の `src/parser.rs`、`src/semantic.rs`、`src/semantic/range_foreach.rs`、`src/semantic/moves/flow.rs`、`src/semantic/returns.rs`、`src/semantic/references.rs`、`src/semantic/evaluation.rs`、`src/cnames.rs`、`src/codegen.rs`、`src/codegen/range_foreach.rs` を `cccc --no-cache --table` で計測し、版・対象数・関数数・parse error数を記録する。
  - 完了時には、基準出力を削除して再実行しても同じハッシュの基準が再構築され、未変更ツリーとの比較がPASSし、負対照がすべて正しくFAILする。
  - _Boundary: Validation_
  - _Requirements: 6.1_

- [x] 2. AST 定義と構文解析・全網羅マッチへの適合
- [x] 2.1 AST への Statement::Break / Continue 追加と全網羅 match アームの整合
  - `src/ast.rs` の `Statement` 列挙型に `Break { token: Token }` および `Continue { token: Token }` バリアントを追加する。
  - `src/semantic/returns.rs` の `statement_always_returns` にアームを追加し、`Break` / `Continue` に対して `false` を返して非発散（終端へ到達しうる）扱いを維持する（要件1.5, 6.2）。
  - `src/semantic/references.rs` の `check_statement` にアームを追加する（式を持たないため検査なし）。
  - `src/semantic/evaluation.rs` の `EvaluationPlanner::statement`（`false` 返却）および `walk_body::statement`（何もしない）にアームを追加する。
  - `src/cnames.rs` の `collect_statement_expressions`、`collect_statement_declarations`、`collect_statement_pattern_binding_spans` に空処理アームを追加する。
  - `src/semantic/moves/flow.rs` の `statement_uses`（何もしない）および `check_statement_inputs`（`Some(())` 返却）にアームを追加する。
  - `src/semantic.rs`（`analyze_statements`）および `src/codegen.rs`（`generate_statement`）に安全な仮アームを追加し、ビルドを通す。
  - 完了時には、`cargo check` および `cargo test` が既存の全テストで通過し、`tests/loop_control/compat.ps1` において既存プログラムの生成Cコードがバイト完全一致することが確認される。
  - _Boundary: AST, Semantic, Codegen_
  - _Depends: 1_
  - _Requirements: 1.5, 6.1, 6.2_

- [x] 2.2 構文解析器における文頭認識とセミコロンガード・defer 直下の文認識を実装する
  - `src/token.rs` および `src/lexer.rs` は一切変更せず、`"break"` / `"continue"` を `TokenType::Ident` として維持する（要件6.1）。
  - `src/parser.rs` の `parse_statement` において、`TokenType::Ident(ref name) if (name == "break" || name == "continue") && self.peek_token_is(&TokenType::Semicolon)` の文頭セミコロンガードを実装し、`parse_break_statement` / `parse_continue_statement` を呼び出す。
  - `parse_break_statement` / `parse_continue_statement` において、セミコロンを `expect_peek` で消費して `Statement::Break` / `Statement::Continue` を生成する。
  - 直後がセミコロンでない文（`break 42;`, `break x;`, `break = 1;`, `continue 1;` 等）は式文解析 `parse_block_expression_statement()` へフォールスルーさせ、既存の式文終端検査による単一の構文エラー（`expected ';' after the expression statement, found ...`）または意味解析エラーをバイト完全一致で維持する（要件5.3）。
  - `src/parser.rs` の `parse_defer_statement` において、文頭 `Ident("break")` / `Ident("continue")` + `;` ガード遭遇時に `DeferBody::Statement(Box::new(self.parse_break_statement()?))` / `parse_continue_statement` として受理し、意味解析へ引き渡す（要件3.4, 5.3）。
  - 完了時には、単体テストで `break;` と `continue;` が正しく構文解析され、`break 42;` や `let break = 1;` が既存とバイト完全一致の診断で拒否され、`tests/loop_control/compat.ps1` が通過する。
  - _Boundary: Parser_
  - _Depends: 2.1_
  - _Requirements: 3.4, 5.3, 6.1_

- [x] 3. 意味解析におけるループ深度追跡と不正文脈の静的診断を実装する
  - `src/semantic.rs` の `BodyOutputs<'a>` に `loop_depth: usize` フィールド（初期値 0）を追加する。
  - `src/semantic.rs` の `Statement::While`、`Statement::For`、および `src/semantic/range_foreach.rs` の `analyze` において、各ループ本体ブロックの走査前後に `out.loop_depth` をインクリメント・デクリメントする。
  - `src/semantic.rs` の `analyze_statements` において `Statement::Break` および `Statement::Continue` の文脈検査を実装する：
    - `!out.defer_names.references.is_empty()` の場合、`` `break` is not allowed inside `defer` `` または `` `continue` is not allowed inside `defer` `` を診断する（要件3.4）。defer 内にネストされたループ（`defer { while (c) { break; } }`）も一貫して拒否する。
    - `out.loop_depth == 0` の場合、`` `break` outside of a loop `` または `` `continue` outside of a loop `` を診断する（要件5.1, 5.2）。
  - 文脈エラーを `out.diagnostics` に push した後も処理を中断せず、同一ブロック内の後続の独立した文の解析と診断を継続し（要件5.4）、C コード出力を抑止する。
  - 完了時には、単体テストでループ外および defer 内（直接・ネスト問わず）の `break` / `continue` が正確なメッセージで診断され、後続文の型エラー等も同時に報告されることが確認される。
  - _Boundary: Semantic_
  - _Depends: 2.2_
  - _Requirements: 3.4, 5.1, 5.2, 5.4_

- [x] 4. 所有権・データフロー解析（Move Flow Analysis）
- [x] 4.1 LoopFlowContext の新設とインプレース defer 巻き戻しによる二重消費防止を実装する
  - `src/semantic/moves/flow.rs` に `LoopFlowContext { frame_depth: usize, outer_bindings: usize, break_states: Vec<FlowState>, continue_states: Vec<FlowState> }` を新設し、`MoveFlow<'a>` に `loop_stack: Vec<LoopFlowContext>` を追加する。通常フロー解析開始時および単体テストでの構造体構築箇所を適合させる。
  - `check_statement` において `Statement::Break` / `Statement::Continue` 遭遇時、最内ループの `(target_depth, outer_bindings)` を取得した上で、`self.unwind(target_depth)?` をインプレース実行して脱出経路上の defer を評価・消費する（要件4.3）。
  - `unwind` 後の到達可能状態（`FlowExit::Reachable(state)`）の束縛変数を `outer_bindings` に切り詰め（`truncate`）、最内ループの `break_states` または `continue_states` に保存した上で `Some(FlowExit::Unreachable)` を返す。
  - `while (true) { defer eat(h); break; } eat(h);` のような二重消費（double consume）が、インプレース unwind により確実に `use of moved value` として診断されることをテストで固定する（要件4.1, 4.3）。
  - 脱出経路上の defer が参照・移動する変数が脱出前に移動されていた場合の既存保護規則診断（`cannot move a value protected by defer`）が動作することを検証する（要件4.3）。
  - 完了時には、単体テストで break / continue 脱出時のインプレース defer 巻き戻しと二重消費防止が機能し、既存の所有権テスト全件がパスする。
  - _Boundary: Ownership_
  - _Depends: 3_
  - _Requirements: 4.1, 4.2, 4.3_

- [x] 4.2 ループ不動点反復合流と到達不能 match arm の状態隔離を実装する
  - `src/semantic/moves/flow.rs` の `check_loop` を改修し、ループ突入時に `LoopFlowContext` を push し、各反復周回の開始時に `break_states` / `continue_states` をクリアする。
  - 本体走査後、`continue_states` と本体末尾状態（`body_exit`）を合流させ、更新式 `update` を評価した上で、ループ戻り辺（back-edge）の入力状態に反映する。ループ内で移動された変数を次反復で使用した場合に `use of moved value` を診断する（要件4.2）。
  - 不動点反復収束後、非無限ループではループ条件不成立時の脱出状態に全 `break_states` を交差合流（`intersect`）させてループ後合流点に反映し、脱出経路で移動済みの変数のループ後使用を `use of moved value` として診断する（要件4.1）。
  - `while (true)` では到達可能な `break_states` が存在すれば合流状態を返し、存在しなければ `FlowExit::Unreachable` を返して戻り値解析と整合させる（要件1.5, 4.1）。
  - `flow.rs` の `check_guarded_match` において、静的に到達不能な arm を再検査する際に `loop_stack.last()` の `break_states` / `continue_states` の長さを退避・復元し、到達不能 arm 内の break / continue によるコンテキスト汚染を隔離する（要件1.3, 2.6）。
  - 完了時には、単体テストでループ戻り辺および脱出後合流点における move 追跡・移動後使用診断が正確に機能し、`match` 到達不能 arm が外側ループに干渉しないことが確認される。
  - _Boundary: Ownership_
  - _Depends: 4.1_
  - _Requirements: 1.3, 1.5, 2.6, 4.1, 4.2_

- [x] 5. Cコード生成と制御移行
- [x] 5.1 関数ローカル採番ラベル管理と emit_block_body での重複 defer 抑止を実装する
  - `src/codegen.rs` に `LoopControlContext { loop_entry_depth: usize, break_label: String, continue_label: String, break_used: bool, continue_used: bool }` を新設し、`CodeGenerator` に `loop_stack: Vec<LoopControlContext>` および `next_loop_id: usize` フィールドを追加する。
  - `generate_function` において、関数出力開始時（`self.current_function = Some(func_id);`）に `self.next_loop_id = 0` にリセットする（通常関数およびジェネリクスインスタンス関数）。
  - `emit_block_body`（`:854`）を改訂し、ブロック末尾の文が `Return`、`Break`、または `Continue` のいずれかである場合に `emit_defers(1)` をスキップし、到達不能な重複 defer（dead code）の出力を防止する（要件3.1, 3.2）。
  - `generate_statement` において `Statement::Break` および `Statement::Continue` の生成を実装する：最内ループコンテキストを参照して `break_used` / `continue_used` フラグを立て、脱出先ループ境界までのフレーム数（`self.defer_frames.len() - context.loop_entry_depth`）を `self.emit_defers` で LIFO 順に逆順展開した上で、`goto {label};` を出力する（要件1.1, 1.4, 2.1, 3.1, 3.2）。
  - ループ内の `match` 文 arm 内の break / continue が最内ループのラベルへ正しく脱出することを保証する（要件1.3, 2.6）。入れ子ループにおいて最内ループのラベルのみを対象とすることを保証する（要件1.2, 2.5）。
  - 完了時には、単体テストで break / continue 文から正しい LIFO defer 展開と `goto cytlus_break_N;` / `goto cytlus_continue_N;` が生成され、ブロック末尾の重複 defer が抑止される。
  - _Boundary: Codegen_
  - _Depends: 4.2_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 2.1, 2.5, 2.6, 3.1, 3.2_

- [x] 5.2 各種ループ構文（while, C形式 for, 範囲・配列 for-each）のラベル配置と制御接続を実装する
  - `src/codegen.rs` の `Statement::While`: ループ突入時にコンテキストを push し、本体後に `continue_used` が真なら末尾に空文付きラベル `cytlus_continue_N:;` を出力し、`while` ループ直後に `break_used` が真なら空文付きラベル `cytlus_break_N:;` を出力する（要件1.1, 2.1, 6.3）。
  - `src/codegen.rs` の `Statement::For`: ループ突入時にコンテキストを push し、本体ブロック直後・`update` 式文の直前に `continue_used` が真なら `cytlus_continue_N:;` を出力して defer 完了後の更新式実行を保証する（要件2.2, 3.3）。外側ブロック直後に `break_used` が真なら `cytlus_break_N:;` を出力する（要件1.1）。
  - `src/codegen/range_foreach.rs` の範囲 `for-each`: 本体ブロック直後・オーバーフローガードおよび刻み幅加算の直前に `continue_used` が真なら `cytlus_continue_N:;` を出力して defer 完了後の刻み幅加算・境界検査を保証する（要件2.3, 3.3）。外側ブロック直後に `break_used` が真なら `cytlus_break_N:;` を出力する（要件1.1）。
  - `src/codegen/range_foreach.rs` の固定長配列 `for-each`: C `for` 本体の末尾（`++index` の直前）に `continue_used` が真なら `cytlus_continue_N:;` を出力する（要件2.4）。外側ブロック直後に `break_used` が真なら `cytlus_break_N:;` を出力する（要件1.1）。
  - すべてのラベル直後に C11 §6.8.1 に準拠する空文 `;` を付加し、参照時のみ出力することで未使用時には余分なラベルを一切出力せず、既存プログラムの生成 C コードとのバイト完全一致を維持する（要件6.1, 6.3）。
  - 完了時には、単体テストで4種の全ループ構文において break / continue を含む有効な C11 コードが出力され、`tests/loop_control/compat.ps1` がバイト完全一致で全件パスする。
  - _Boundary: Codegen, Validation_
  - _Depends: 5.1_
  - _Requirements: 1.1, 1.2, 2.1, 2.2, 2.3, 2.4, 2.5, 3.3, 6.1, 6.3_

- [x] 6. E2E テスト引数への -Werror=unused-label 追加と既存テストの検証
  - `tests/e2e/run_e2e.ps1`（177〜187行目）の共通コンパイル引数 `$compilerArguments` に `"-Werror=unused-label"` を追加する（要件6.3）。
  - 既存の全 139 ケースの E2E テストを PowerShell で実行し、既存コード生成出力にラベルが存在せず、未使用ラベル警告・エラーなく全件パスすることを確認する。
  - 完了時には、`tests/e2e/run_e2e.ps1` の実行ログにおいて全ケースが合格し、今後未使用ラベルが生成された場合に確実にコンパイルエラーとして検出できる状態になる。
  - _Boundary: Validation_
  - _Depends: 5.2_
  - _Requirements: 6.3_

- [x] 7. 公開契約テストと利用者文書の検証
- [x] 7.1 (P) 公開コンパイル入口での包括的結合テスト（tests/loop_control.rs）を実装する
  - `tests/loop_control.rs` を新設し、要件1.1〜6.3を網羅する結合テストを実装する：
    - `while`、C形式 `for`、範囲 `for-each`、配列 `for-each` での `break` / `continue` 正常系計算結果の実行検証（終了コード42等）（要件1.1, 2.1, 2.2, 2.3, 2.4）。
    - 多重入れ子ループにおける最内ループのみの脱出・継続検証（要件1.2, 2.5）。
    - ループ内 `match` 文 arm 内での `break` / `continue` による脱出・継続検証（要件1.3, 2.6）。
    - 補助ブロックや補助ループと干渉しない直接脱出の検証（要件1.4）。
    - `while (true) { break; }` および `while (true) {}` における非発散扱いと戻り値欠落診断の検証（要件1.5, 6.2）。
    - 複数ブロック・複数 `defer` との組み合わせにおける LIFO 逆順実行（内側ブロック defer -> 本体 defer -> ループ脱出/更新式）の検証（要件3.1, 3.2）。
    - C形式 `for` および範囲 `for-each` における本体 `defer` 実行後の更新式・刻み幅加算評価の検証（要件3.3）。
    - ループ外 `break;` / `continue;` の静的診断（要件5.1, 5.2）。
    - `defer break;`、`defer continue;`、および `defer` 内ネストループでの `break` / `continue` 禁止診断（要件3.4）。
    - `break 42;`、`continue 1;` などの不正後続構文の単一構文エラー診断検証（要件5.3）。
    - 文脈エラー診断後の後続文の型検査・意味解析継続検証（要件5.4）。
    - move 型変数の脱出後再使用拒否、戻り辺経由の再使用拒否、二重消費拒否（`while (true) { defer eat(h); break; } eat(h);`）、defer 保護違反の拒否（要件4.1, 4.2, 4.3）。
    - 生成 C コードを `-pedantic-errors -Wall -Wextra -Werror` の GCC/Clang でコンパイルし、警告・エラーゼロであることを検証（要件6.3）。
  - 完了時には、`cargo test --test loop_control` が全件パスし、C バイナリ実行が期待通りの終了コードを返す。
  - _Boundary: Validation_
  - _Depends: 5.2, 6_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 3.1, 3.2, 3.3, 3.4, 4.1, 4.2, 4.3, 5.1, 5.2, 5.3, 5.4, 6.2, 6.3_

- [x] 7.2 (P) 利用者文書・ステアリング文書の改訂とコード例検証（tests/loop_control/docs.py）を実装する
  - `docs/LANGUAGE_SPEC.md` の反復制御節を改訂し、`break;` / `continue;` の未対応記述を解除する。構文、各ループにおける制御移行、`defer` との評価順序（LIFO実行後の更新式評価）、move 型との相互作用、および禁止される文脈（ループ外、`defer` 内）を明記する（要件6.4）。
  - `.kiro/steering/ownership-review.md`（32, 131, 134行目等）を更新し、`OWN-DEFER` における `break` / `continue` 脱出時の defer 実行規則と二重消費防止の保証を反映する（要件6.4）。
  - `tests/loop_control/docs.py` を新設し、`docs/LANGUAGE_SPEC.md` に記載されたすべての受理コード例および拒否コード例を抽出し、コンパイル・実行および診断メッセージの完全一致を機械的に検証する（要件6.4）。
  - 完了時には、`python tests/loop_control/docs.py` が PASS し、ドキュメント内のコード例の正当性が自動検証される。
  - _Boundary: UserDocumentation, Validation_
  - _Depends: 5.2_
  - _Requirements: 6.4_

- [x] 8. 機能全体の最終統合検証
  - 標準検証セット `pwsh -NoProfile -File tests/run_compact.ps1` を単独実行し、全テスト群のパスと完全ログ出力を確認する。
  - 互換性比較スクリプト `pwsh -NoProfile -File tests/loop_control/compat.ps1` を実行し、既存全プログラムについて生成 C コードが開始版コミット（`b4c02c5`）とバイト単位で 100% 一致することを確認する（要件6.1）。
  - `cargo fmt --check` および警告をエラー化する `cargo clippy --all-targets -- -D warnings` が通過することを確認する。
  - 変更対象ファイル（`src/ast.rs`, `src/parser.rs`, `src/semantic.rs`, `src/semantic/range_foreach.rs`, `src/semantic/moves/flow.rs`, `src/semantic/returns.rs`, `src/semantic/references.rs`, `src/semantic/evaluation.rs`, `src/cnames.rs`, `src/codegen.rs`, `src/codegen/range_foreach.rs`）を `cccc --no-cache --table` で計測し、認知的複雑度・循環的複雑度の変化を記録する。
  - 要件 1.1〜6.4 の全 26 基準がテスト・ドキュメント・互換性検証のいずれかにトレースされていることを突合確認する。
  - 完了時には、全検証の終了コードが 0 であり、変更差分が仕様要件を完全に満たしていることが確認される。
  - _Boundary: Validation_
  - _Depends: 7.1, 7.2_
  - _Requirements: 1.5, 6.1, 6.2, 6.3, 6.4_
