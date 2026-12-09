# 実装計画 (Implementation Plan)

要件5群23基準（`requirements.md` UTF-8 LF SHA-256 `27854e7d4dfd0162aec17bc0fab63f883d3bd4e84ba3919e4ab285ee3691c649`）と設計（`design.md` SHA-256 `d50b2cf1e1f3ed6a67e95e281af83d2ba49e2947758e915d83fcd04aa7314337`）に対応する。工程の進行許可は `workflow-delegation.md` による仮決定で、正式なhuman承認は保留する。

## 共通の規則

- AST・解決済みパターン（`MatchTable.let_patterns`）・評価要求・C出力の形式を共有するため、`(P)` を付けたものを除き記載順に直列で実装する。各sub-taskは1回の実装依頼で終わる大きさとする。
- 各sub-taskの完了時に `cargo build` と `cargo test`（既存テストを含む）が通り、Task 1の互換比較スクリプト `tests/let_patterns/compat.ps1` が通る状態を保つ。
- 既存の平坦形式（`let x = expr;`、`let _ = expr;`、`let (a, b) = expr;` 型注釈なし）および通常の関数仮引数の判定・診断・生成Cはバイト単位で一切変更しない（要件1.6, 5.1）。
- 境界外のパターン位置（`mut`、`ref`、`&`、`let ... else`、C形式for初期化節、`#[export]`・extern関数仮引数、参照型仮引数など）は、要件5.2に従い初出トークンで1件の未対応診断として拒否し、Cを出力しない。
- 既存のピン留めテスト（`src/parser.rs:2514`、`tests/tuple_let_bindings.rs:292-341`）で固定されている拒否パターンのうち、本仕様で解禁される構文（入れ子タプル、型注釈付きタプル、タプル内ワイルドカード等）の期待を更新し、平坦形式の回帰がないことを確認する。
- 互換比較の目録（入力一覧・ハッシュ・期待される変化）と埋め込みソース抽出ファイルは `tests/let_patterns/compat/` に配置する。基準の出力（生成C・診断）は `target/test-logs/let-patterns/compat-baseline/` に置き、無ければ開始版コミットから作り直す。

- [x] 1. 開始版の互換比較の基準を作る
  - 開始版 `e1c82d5820a1d1ca29cded5e03bfa5079dca5258` の `cytlusc` を `target/wt-lp-base` の専用worktreeでビルドする比較スクリプト `tests/let_patterns/compat.ps1` を作る。基準の出力（生成C・診断・exitコード）は `target/test-logs/let-patterns/compat-baseline/` に記録し、破損・欠落時はスクリプトが開始版から再構築する。
  - 比較対象目録 `tests/let_patterns/compat/inventory.json` と埋め込みソース展開用ディレクトリ `tests/let_patterns/compat/embedded/` を用意する。比較対象は `tests/tuple_let_bindings.rs`、`tests/e2e/cases/*.cyt`、および既存の主要テストケースとする。
  - 開始版で受理された入力は生成Cのバイト完全一致、拒否された入力は診断の一致を要求し、1バイト改変した生成Cや欠落入力を検知する負対照（`-NegativeControls`）で確認する。
  - 開始版の `src/parser.rs`、`src/semantic.rs`、`src/semantic/patterns.rs`、`src/semantic/moves/flow.rs`、`src/cnames.rs`、`src/codegen.rs` を `cccc --no-cache --table` で計測し、版・対象数・関数数・parse error数を記録する。
  - 完了時には、基準出力を削除して再実行しても同じハッシュの基準が再構築され、未変更ツリーとの比較がPASSし、負対照がすべて正しくFAILする。
  - _Boundary: Validation_
  - _Requirements: 1.6, 5.1_

- [x] 2. 構文解析ルーティング (Rule N4) とピン留めテストの移行
- [x] 2.1 `Statement::PatternLet` の新設と構文ルーティング (Rule N4) を実装する
  - `src/ast.rs` の `Statement` 列挙型に `PatternLet { token: Token, pattern: Pattern, value_type: Option<TypeSyntax>, value: Expression }` を追加する。
  - `src/parser.rs` の `parse_statement` において、`TokenType::Let` 遭遇時にブロック文レベルの振り分け関数 `parse_statement_let` を呼び出す。
  - `parse_for_statement`（`:1089`）が呼び出す `parse_let_statement` は改修せず、`for (let (a, b) = ...)` に対する既存診断（`a variable name after \`let\`` at `(`）を維持する（要件5.2）。
  - `parse_statement_let` に決定論的ルール (Rule N4) を実装する：
    - (a) `let` 直後が `Ident` で次が `(`・`::`・`{`・`|`・`.` 以外 → 既存の `parse_let_statement` へ。
    - (b) `let` 直後が `(` で、複製lexerの先読みで `(` 後が `_` 以外の `Ident` 2個以上とカンマのみ、末尾カンマなし、`)` 後が `:` 以外 → 既存の `parse_tuple_let_statement` へ。
    - (c) 上記以外（`let Point { .. }`, `let (a, (b, c))`, `let (a, b): T`, `let (_, b)`, `let 1`, `let ()`, `let (a)` 等） → `parse_match_pattern`（`pub(super)`）を呼び出して `Statement::PatternLet` を構築する。
    - `let mut ...` は `parse_let_statement` に入り、`consume_optional_mut()` 後に `expect_binding_name` で `patterns are not supported in \`let\`; use a flat list of names` を単一報告する（要件5.2）。
  - 下流の意味解析接続前は、`Statement::PatternLet` は安全な内部診断で保留し、後続宣言への構文回復（要件3.5）を保証する。
  - 完了時には、単体テストで `let (a, (b, c)) = ..` や `let (a, b): T = ..`、`let (_, b) = ..` が `Statement::PatternLet` として正しく解析され、既存の平坦letが変更なく解析される。
  - _Boundary: Parser, AST_
  - _Requirements: 1.1, 1.2, 1.3, 1.6, 3.5, 5.1, 5.2_

- [x] 2.2 ピン留めテストの移行と境界外パターンの構文診断を検証する
  - `src/parser.rs:2514`（`binding_patterns_report_once_at_the_first_token_and_recover`）および `tests/tuple_let_bindings.rs:292-341`（`invalid_binding_syntax_is_rejected_at_the_offending_token`）を設計ドキュメントのピン留め移行表（Pinned Tests Migration Table）に従って更新する。
  - `let () = ..` および `let (a) = ..` が `a tuple pattern needs at least two elements`（要件1.3）として診断されることを検証する。
  - `let (a,) = ..` および `let (a, b,) = ..` が `a tuple pattern cannot end with ,` として診断されることを検証する。
  - `let (mut a, b) = ..` や `let &x = ..` が `mut, ref, and reference patterns are not supported`（要件5.2）として診断されることを検証する。
  - `let ((a, b), c) = ..`、`let (a, (b, c)) = ..`、`let (a, b): T = ..`、`let (_, b) = ..`、`let (a, _) = ..` が構文解析を通過することをテストで確認する。
  - 完了時には、更新されたピン留めテストが全件パスし、`tests/let_patterns/compat.ps1` において既存平坦形式の互換性が100%維持される。
  - _Boundary: Parser, Validation_
  - _Depends: 2.1_
  - _Requirements: 1.3, 3.5, 5.1, 5.2_

- [x] 3. AST `Parameter.pattern` への移行と既存コードベースの適合
  - `src/ast.rs` の `Parameter` 構造体を `pub struct Parameter { pub mut_span: Option<Span>, pub pattern: Pattern, pub param_type: TypeSyntax }` に移行する。
  - `src/parser.rs` の `parse_function_params` を改修し、各引数で単一識別子（`_` を含む）の場合は `Pattern::Binding(Identifier)` として通常引数経路を維持し（要件5.1）、複合パターンの場合は `parse_match_pattern` を呼び出して `Parameter` を構築する。`mut (a, b): T` 等の複合 `mut` 引数は未対応診断として拒否する（要件5.2）。
  - `Parameter.name` を直接参照している全箇所（`src/semantic.rs`、`src/semantic/scopes.rs`、`src/semantic/typing.rs`、`src/semantic/moves/flow.rs`、`src/semantic/generic_types/globals.rs`、`src/semantic/generic_types/uses.rs`、`src/cnames.rs`、`src/codegen.rs`、テストコード）を `Parameter.pattern` に適合させる。
  - `collect_params`（`src/semantic.rs:473`）が返す仮引数情報は `(Pattern, TypeSyntax)` とし、関数の署名と呼び出しの型検査には型だけを使う。単一名の仮引数の名前は従来どおり `Pattern::Binding` の識別子から取り出す。
  - 単一名引数に対する既存の動作・診断・C出力を完全に維持し、複合パターン引数は後続タスクでの意味解析・コード生成接続まで安全に処理する。
  - 完了時には、`cargo check` および `cargo test` が既存の全テストで通過し、`tests/let_patterns/compat.ps1` での生成Cバイト完全一致が崩れていないことが確認される。
  - _Boundary: AST, Parser, Semantic, Codegen_
  - _Depends: 2.1_
  - _Requirements: 1.6, 2.1, 5.1, 5.2_

- [x] 4. 意味解析・重複名検査・反駁不能性判定
- [x] 4.1 解決済みパターンテーブルと型検査・重複束縛名・境界外検査を実装する
  - `src/semantic/tagged_unions.rs` の `MatchTable` に `pub(crate) let_patterns: Vec<(Span, ResolvedMatchArm)>` を追加し、`record_let_pattern(site, arm)` および `let_pattern_at(site)` を提供する。
  - `src/semantic/patterns.rs` に `check_let_pattern` および `check_param_pattern` を追加する。
  - `Statement::PatternLet` に対し、右辺式 `value` の型 `T_val` を解決し、型注釈 `value_type` がある場合は `T_val` との整合性を検査する（要件1.2）。
  - `PatternChecker` を用いてパターンを `T_val` に対して型検査し（要件1.1, 3.3）、パターン内の重複束縛名および `|` 候補間の名前・型不整合（要件3.4）を診断する。束縛変数はブロックスコープに不変ローカルとして登録し、右辺式評価中は未初期化とする（要件1.5）。
  - `check_param_pattern` において、同一関数の仮引数間での重複束縛名を `duplicate parameter declaration \`{name}\`` として診断する（要件2.4）。
  - `#[export]` 関数、extern "C" 関数、および参照型 `&T`・`&mut T` 引数における複合パターンを未対応診断として拒否する（要件2.5）。
  - 診断検出後も後続の宣言・文の解析を継続する回復処理を実装する（要件3.5）。
  - 完了時には、単体テストにおいて型不一致、重複束縛名、`|` 不整合、境界外引数が単独の診断で報告され、型・束縛が正当なパターンが `ResolvedMatchArm` として `MatchTable.let_patterns` に正しく記録される。
  - _Boundary: SemanticPatterns, Semantic_
  - _Depends: 3_
  - _Requirements: 1.1, 1.2, 1.5, 2.1, 2.2, 2.4, 2.5, 3.3, 3.4, 3.5, 5.2_

- [x] 4.2 網羅性解析による反駁不能性判定と反例（witness）診断を接続する
  - `src/semantic/patterns/coverage/diagnostics.rs` の `render_witness` および `WitnessScope` を `pub(super)` に変更する。
  - `src/semantic/patterns/coverage.rs` に `check_irrefutable_coverage` を新設し、同ファイル内の `analyze_coverage` を1arm（`ResolvedMatchArm`）に対して呼び出す。
  - 反駁可能な場合（`missing` が存在する場合）、`render_witness` で未照合の反例を描画し、`let` の場合は `refutable pattern in \`let\` binding: \`{witness}\` is not covered`、仮引数の場合は `refutable pattern in function parameter: \`{witness}\` is not covered` を `cx.matches.coverage_diagnostics` に追加する（要件3.1）。
  - 整数・浮動小数（反例 `NaN`）・文字列（反例 `""`）・bool（反例 `false`/`true`）・複数variantのenumに対する反駁可能パターンの拒否をテストで固定する（要件3.1）。
  - 単一variantのenumについて、子パターンが反駁不能であれば正常受理されることを検証する（要件3.2）。
  - 完了時には、単体テストにおいて各型の反駁可能パターンが設計どおりの反例付きメッセージで1件報告され、反駁不能パターンのみが `MatchTable.let_patterns` に保持される。
  - _Boundary: Coverage_
  - _Depends: 4.1_
  - _Requirements: 3.1, 3.2_

- [x] 4.3 (P) 汎用関数の宣言時パターン検査と具体化時重複診断抑止を実装する
  - 汎用関数の仮引数および関数内の `Statement::PatternLet` において、型仮引数を含むパターン検査を関数宣言時に実行する（要件2.3）。
  - `static_bodies.matches.invalid_patterns` 経由で宣言時エラーが記録されたスパンを `source_uses.invalid_match_patterns` へ伝播させ、具体化パス（`instances.rs`）において `invalid_match_pattern_at(span)` により重複診断を抑止する。
  - 完了時には、未具体化の汎用関数宣言で反駁可能・型違いパターンが宣言位置で1件診断され、複数の型引数で具体化された場合でも診断が重複せず1件に保たれる。
  - _Boundary: SemanticGenerics_
  - _Depends: 4.1_
  - _Requirements: 2.3_

- [x] 5. 評価計画と所有権解析（4パス走査）
- [x] 5.1 `evaluation.rs` での一時変数要求（`TempRole::PatternLetSubject`）を発行する
  - `src/types.rs` の `TempRole` 列挙型に `PatternLetSubject` を追加する。
  - `src/semantic/evaluation.rs` において、`Statement::PatternLet` に対して右辺式の `ResolvedType` を用いて `TempKey { owner: token.span, role: TempRole::PatternLetSubject, ordinal: 0 }` を持つ `EvaluationTempRequest` を発行する（要件1.4）。
  - `src/cnames.rs:1170-1182` の `is_dedicated_temp` に `TempRole::PatternLetSubject` を追加し、関数先頭での事前宣言対象に含める。
  - 完了時には、評価計画のテストにおいて `Statement::PatternLet` の右辺式に対する一時変数スロットが正しく要求・確保される。
  - _Boundary: EvaluationPlans, CNames_
  - _Depends: 4.1_
  - _Requirements: 1.4_

- [x] 5.2 `flow.rs` の全4パス走査にパターン let とパターン仮引数の所有権追跡を統合する
  - `src/semantic/moves/flow.rs` の 4 つの走査パスに `Statement::PatternLet` およびパターン仮引数を `inputs.matches.let_pattern_at(site)` 経由で統合する：
    1. `statement_uses`（`:157`）: 右辺式を `UseMode::Value` で走査する。
    2. `check_statement_inputs`（`:332-347`）: 各束縛変数の宣言型を検査し、右辺式の入力を検査する。
    3. `check_statement`（`:795-819`）: 右辺式を `UseMode::Value` で消費し（要件4.1, 4.2）、`bind_pattern_moves(&arm.bindings)` により move 型の束縛変数を `Availability::Available` として登録する。
    4. 引数初期化ループ（`:256-306`）: パターン仮引数の全束縛変数を走査し、move型を含むものを `Availability::Available` に登録する（要件4.3）。
  - 右辺式にmove型構造体のフィールドを指定した場合の既存移動不可診断（要件4.2）、move型束縛の消費後の再利用拒否（要件4.1）、move型仮引数の移動可能性（要件4.3）をテストで固定する。
  - 完了時には、所有権・move解析のテストがすべて通過し、二重移動や無効移動が既存の規則どおり正確に診断される。
  - _Boundary: Ownership_
  - _Depends: 4.1_
  - _Requirements: 4.1, 4.2, 4.3_

- [x] 6. C名割当とCコード生成
- [x] 6.1 Cターゲット名割当と抽出代入ヘルパー（`pattern_binding_assignments`）を実装する
  - `src/cnames.rs` において、パターン仮引数に対して `registry.allocate("cytlus_param", NamePosition::BlockScope)` で合成引数名（初回 `cytlus_param`、競合時サフィックス付与）を割り当て、`CNames` 構造体に仮引数patternのspanをkeyとして保持し、`parameter_c_name(span)` で提供する。codegenは署名と関数先頭の展開の両方でこのアクセサを使う。パターン内の束縛識別子はブロックスコープに割り当てる。
  - `src/codegen/tagged_unions.rs` に `pub(super) fn pattern_binding_assignments(&self, pattern: &ResolvedPattern, bindings: &[ResolvedBinding], root_var: &str) -> Vec<(String, String)>` ヘルパーを追加し、ルートC式から各束縛変数への抽出代入ペアを生成する。
  - 完了時には、単体テストにおいて構造体・タプル・配列・単一variant enumの入れ子パターンから正しいCメンバ参照式と束縛変数代入式が生成される。
  - _Boundary: CNames, Codegen_
  - _Depends: 5.1, 5.2_
  - _Requirements: 1.1, 1.4, 2.1, 2.2_

- [x] 6.2 `Statement::PatternLet` および仮引数パターンのCコード生成を統合する
  - `src/codegen.rs` の `generate_function` において、仮引数パターンの合成C引数名を関数シグネチャ（`format_signature`）に出力し、関数本体先頭で `pattern_binding_assignments` による展開代入文を出力する。
  - `src/codegen.rs` において `Statement::PatternLet` のコード生成を実装する：関数先頭の一時変数宣言、右辺式を1回だけ評価して一時変数に代入（要件1.4）、`pattern_binding_assignments` による各束縛変数への代入出力。
  - 未使用の束縛変数に対し、GCC/Clangでの警告を防ぐ `(void)name;` キャスト文を出力する（要件5.3）。
  - 既存の平坦な `Statement::Let` および `Statement::TupleLet` のコード生成ロジックは一切変更せず、バイト完全一致を維持する（要件1.6, 5.1）。
  - 完了時には、`Statement::PatternLet` およびパターン仮引数を含むプログラムから有効なCコードが生成され、平坦形式について `tests/let_patterns/compat.ps1` がバイト完全一致でパスする。
  - _Boundary: Codegen, Validation_
  - _Depends: 6.1_
  - _Requirements: 1.1, 1.4, 1.6, 2.1, 2.2, 5.1, 5.3_

- [x] 7. 公開契約テストと利用者文書の検証
- [x] 7.1 (P) 公開コンパイル入口での単体・結合テスト（`tests/let_patterns.rs`）を実装する
  - `tests/let_patterns.rs` を新設し、要件1.1〜5.3を網羅する結合テストを実装する：
    - 多重入れ子タプル、構造体、配列、単一variant enumを組み合わせた `let` 分解および仮引数分解の計算結果検証（終了コード42等）。
    - 右辺式に関数呼出を置き、副作用が厳密に1回だけ発生することの検証（要件1.4）。
    - 整数、浮動小数、文字列、bool、複数variant enumの反駁可能診断と反例（witness）の検証（要件3.1）。
    - 汎用関数での宣言時パターン検査および具体化時の検証（要件2.3）。
    - 重複パラメータ名（要件2.4）、境界外位置（`#[export]`、extern、参照引数、`mut`等、要件2.5, 5.2）の診断検証。
    - move型の分解、消費後の再利用拒否、構造体フィールド移動不可の検証（要件4.1, 4.2, 4.3）。
    - 未使用束縛変数を含むC出力を`tests/e2e/run_e2e.ps1` と同じ警告オプション（`-pedantic-errors -Werror=implicit-function-declaration -Werror=unused-function -Werror=parentheses`）のGCC/Clangでコンパイルし、警告ゼロであることを検証（要件5.3）。
  - 完了時には、新設テストが全件パスし、GCC/ClangによるCバイナリ実行が期待通りの終了コードを返す。
  - _Boundary: Validation_
  - _Depends: 6.2_
  - _Requirements: 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 2.1, 2.2, 2.3, 2.4, 2.5, 3.1, 3.2, 3.3, 3.4, 3.5, 4.1, 4.2, 4.3, 5.2, 5.3_

- [x] 7.2 (P) 利用者文書の更新とドキュメント例検査（`tests/let_patterns/docs.py`）を実装する
  - `docs/LANGUAGE_SPEC.md` の `let` 宣言および関数定義の節を更新し、反駁不能パターンの仕様、利用可能なパターン構文、反駁可能パターンの拒否例、および対象外の構文位置を明記する（要件5.4）。
  - `tests/let_patterns/docs.py` を新設し、ドキュメントに記載されたすべての受理コード例が正常にコンパイル・実行できること、およびすべての拒否コード例が期待通りの診断メッセージを出力することを機械的に検証する。
  - 完了時には、`python tests/let_patterns/docs.py` がPASSし、ドキュメント内の1文字の変更でも不整合を検知できる状態になる。
  - _Boundary: UserDocumentation, Validation_
  - _Depends: 6.2_
  - _Requirements: 5.4_

- [x] 8. 機能全体の最終統合検証
  - 標準検証セット `pwsh -NoProfile -File tests/run_compact.ps1` を単独実行し、全テスト群のパスとログ出力を確認する。
  - 互換性スクリプト `pwsh -NoProfile -File tests/let_patterns/compat.ps1` を実行し、既存全プログラムについて生成Cコードがベースラインとバイト単位で100%一致することを確認する（要件1.6, 5.1）。
  - `cargo fmt --check` および警告をエラー化する `cargo clippy --all-targets -- -D warnings` が通過することを確認する。
  - 変更対象ファイルを `cccc --no-cache --table` で計測し、認知的複雑度・循環的複雑度の変化を記録する。
  - 要件1.1〜5.4の全23基準がテスト・ドキュメント・互換性検証のいずれかにトレースされていることを突合する。
  - 完了時には、全検証の終了コードが0であり、変更差分が仕様要件を完全に満たしていることが確認される。
  - _Boundary: Validation_
  - _Depends: 7.1, 7.2_
  - _Requirements: 1.6, 5.1, 5.4_
