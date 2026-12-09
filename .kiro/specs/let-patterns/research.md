# Research & Design Decisions: let-patterns

## Summary
- **Feature**: `let-patterns`
- **Discovery Scope**: Extension (Light Discovery)
- **Key Findings**:
  1. **matchパターン検証・抽出基盤の完全再利用**: `src/parser/patterns.rs` の `parse_match_pattern`（`pub(super)`）、`src/semantic/patterns.rs` の `PatternChecker`、`src/semantic/patterns/coverage.rs` の `analyze_coverage`（`pub(super)` 化）および `src/semantic/patterns/coverage/diagnostics.rs` の `render_witness`（`pub(super)` 化）、`src/codegen/tagged_unions.rs` の抽出パス（`pattern_binding_value` を用いる `pub(super)` ヘルパー）を再利用し、反駁不能性判定と束縛値抽出を統一する。
  2. **決定論的パーサールーティング規則 (Rule N4)**:
     - (a) `let` Ident 直後が `=`, `:`, `;` または構文エラー → 既存の `parse_let_statement` へ（変更なし）。C形式 `for` の初期化節（`:1089`）もこれを呼ぶため、`for (let (a, b) ...)` は単一の既存未対応診断を維持する（要件5.2）。
     - (b) `let ( Ident (, Ident)+ )` 直後が `:` 以外 → 既存の `parse_tuple_let_statement` へ（変更なし）。既存の不正平坦入力の診断を保持する（要件5.1）。
     - (c) 上記以外（`let Wrapper(x)`, `let 1`, `let ()`, `let (a)`, `let (a, b): T`, `let (_, b)` 等） → `parse_match_pattern` を経由して `Statement::PatternLet` へ。
     - `let mut ...` は `parse_let_statement` 内で `mut` 消費後に `expect_binding_name` が `(a, b)` や `-1` を検知し、`patterns are not supported in \`let\`; use a flat list of names` を単一報告する。
  3. **Cターゲット命名規則と実C出力形状**: `creserved.rs:27-31` の `NamePosition` は `FileScope`, `BlockScope`, `Member` の3種であるため、合成引数名は `registry.allocate("cytlus_param", NamePosition::BlockScope)` で割り当てる（初回は `cytlus_param`、競合時のみサフィックスが付与される）。型名は `i32`、タプル型は `cytlus_tuple_0`、メンバーは `cytlus_element_0`、一時変数は `TempRole::PatternLetSubject` により `is_dedicated_temp`（`cnames.rs:1170-1182`）および関数先頭宣言へ統合される。

---

## Research Log

### 1. 決定論的パーサールーティング (Rule N4) とピン留めテスト
- **Context**: 既存の `src/parser.rs:2514`（`binding_patterns_report_once_at_the_first_token_and_recover`）および `tests/tuple_let_bindings.rs:292-341` には、多数の拒否パターンがピン留めされている。また `parse_for_statement`（`:1089`）も初期化節で `parse_let_statement` を呼んでいる。
- **Sources Consulted**:
  - `src/parser.rs:15-16`, `:878-882`, `:969-1035`, `:1089`, `:1881-1907`, `:2514-2545`
  - `tests/tuple_let_bindings.rs:292-360`
- **Findings**:
  - 以下の3分岐ルール（Rule N4）を採用することで、既存平坦形式および不正入力の診断を完全に維持できる：
    - (a) `let` Ident 直後が `=`, `:`, `;` またはエラー → `parse_let_statement`（変更なし）。
    - (b) `let ( Ident (, Ident)+ )` 直後が `:` 以外 → `parse_tuple_let_statement`（変更なし）。
    - (c) その他すべて → `parse_match_pattern` へ回して `Statement::PatternLet` を構築。
  - `let mut (a, b) = e;` や `let mut -1 = e;` は `parse_let_statement` に入り、`consume_optional_mut()` が `mut` を消費した直後に `expect_binding_name` が `(` や `-1` を検知して `"patterns are not supported in \`let\`; use a flat list of names"` を1件だけ報告して中断する（要件5.2）。
  - `let (a: i32, b) = (1, 2);` は Rule N4(c) により `parse_match_pattern` へ渡り、`parse_tuple_pattern` が `a` の直後に `,` や `)` がないことを検知して `expected \`)\` after the tuple pattern, found \`:\`` を報告する。
  - 仮引数解析 `parse_function_params` では、単一識別子（`_` を含む）は既存の通常引数経路（`Pattern::Binding(Identifier)`）とし、`_` が `Pattern::Wildcard` に化けて本体で参照できなくなる破壊を防ぐ（要件5.1）。

### 2. 解決済みパターンテーブル（`MatchTable.let_patterns`）と所有境界
- **Context**: `SemanticBody` という型は実コードベースに存在しない。パターン情報の集約先として `MatchTable`（`src/semantic/tagged_unions.rs:144-151`）が存在する。
- **Sources Consulted**:
  - `src/semantic/tagged_unions.rs:144-172` (`MatchTable`)
  - `src/types.rs:520-560` (`ResolvedMatchArm`, `ResolvedBinding`)
  - `src/semantic/moves/flow.rs:924`, `src/semantic/evaluation.rs:362`
- **Findings**:
  - `MatchTable` に `pub(crate) let_patterns: Vec<(Span, ResolvedMatchArm)>` を追加し、`let_pattern_at(&self, site: Span) -> Option<&ResolvedMatchArm>` を生やす。
  - `flow.rs` には `inputs.matches.let_pattern_at(site)` として届き、`evaluation.rs` や `codegen.rs` も `model.matches.let_pattern_at(site)` 経由で解決済みパターンを取得できる。
  - `ResolvedBinding` は既存の型 `{ declaration: Span, ty: ResolvedType }`（`types.rs:530-533`）をそのまま使用する。

### 3. 一時変数スロットと評価要求 (`evaluation.rs`, `cnames.rs`, `types.rs`)
- **Context**: `PatternLet` の右辺式評価結果を保持する一時変数のスロット確保と関数先頭宣言。
- **Sources Consulted**:
  - `src/types.rs:342-359` (`TempRole`)
  - `src/semantic/evaluation.rs:1114-1138` (`tuple_binding_request`)
  - `src/cnames.rs:1170-1182` (`is_dedicated_temp`)
- **Findings**:
  - `types.rs` の `TempRole` に `PatternLetSubject` を追加。
  - `cnames.rs:1170-1182` の `is_dedicated_temp` に `TempRole::PatternLetSubject` を追加し、関数先頭での事前宣言対象に含める。
  - `semantic/evaluation.rs` では、右辺の型付け完了後に右辺式の `ResolvedType` を用いて `EvaluationTempRequest` を発行する（構文ノードの `value_type: Option<TypeSyntax>` を使わない）。

### 4. 網羅性検査の呼出と可視性 (`coverage.rs`, `diagnostics.rs`)
- **Context**: `analyze_coverage`（`coverage.rs:226`）および `render_witness`（`diagnostics.rs:117`）は現状 private である。
- **Sources Consulted**:
  - `src/semantic/patterns/coverage.rs:16-42`, `:226`
  - `src/semantic/patterns/coverage/diagnostics.rs:18-45`, `:117`
  - `src/semantic.rs:1636-1660` (`ResolvedGlobals`)
- **Findings**:
  - `analyze_coverage` と `render_witness` を `pub(super)` に変更する。
  - `check_irrefutable_coverage` は `coverage.rs:16-42` と同様に `cx.globals` と `cx.current_module` から `WitnessScope` を構築し、`analyze_coverage(subject_type, std::slice::from_ref(arm), &globals.enums, scope.structs)` を呼び出す。
  - 反駁可能な場合、`render_witness(&missing.witness, &globals.enums, &scope)` で反例を描画し、`cx.matches.coverage_diagnostics` に追加する。
  - 浮動小数リテラルの未照合反例は `NaN`（`diagnostics.rs:124`, `patterns.rs:1404`）となる。

### 5. 汎用関数の重複診断抑止 (`worklist.rs`, `instances.rs`, `patterns.rs`)
- **Context**: 汎用関数での宣言時検査と具体化時重複診断抑止。
- **Sources Consulted**:
  - `src/semantic/generic_types/functions/worklist.rs:339-340`
  - `src/semantic/generic_types/instances.rs:44, 54` (`invalid_match_pattern_at`)
  - `src/semantic/patterns.rs:33-38`
- **Findings**:
  - `check_let_pattern` の冒頭で `let invalid_at_declaration = cx.globals.source_types.invalid_match_pattern_at(span);` を確認し、`invalid_at_declaration` の場合は型を `None` として検査を行い、束縛名回復の診断等を切り詰めて重複診断を防ぐ（`patterns.rs:33-47` と同一パターン）。
  - 宣言時のエラーパターンのスパンは `cx.matches.invalid_patterns` に記録され、`worklist.rs:339-340` で `source_uses.invalid_match_patterns` へ複製される。

### 6. コード生成における抽出パスヘルパー (`codegen/tagged_unions.rs`)
- **Context**: `MatchPath`（`src/codegen/tagged_unions.rs:44`）は private であり、`MatchSubjectCapture` から構築される。
- **Sources Consulted**:
  - `src/codegen/tagged_unions.rs:44`, `:663-710` (`pattern_binding_value`), `:730-745`
  - `src/codegen.rs:940-1000`
- **Findings**:
  - `src/codegen/tagged_unions.rs` に `pub(super) fn pattern_binding_assignments(&self, pattern: &ResolvedPattern, bindings: &[ResolvedBinding], root_var: &str) -> Vec<(String, String)>` を新設する。
  - このヘルパーは、ルートC変数（`cytlus_temp0` や `cytlus_param`）を起点として内部の `pattern_binding_value` を再帰的に呼び出し、各束縛変数の宣言スパンに対応するC抽出式を計算して返す。

---

## Design Decisions

### Decision 1: パーサールーティング Rule N4 の厳格適用
- **Context**: 既存の `parse_let_statement`、`parse_tuple_let_statement`、および C形式 `for` の診断を保護する。
- **Selected Approach**:
  - `let` Ident 直後が `=`, `:`, `;` または構文エラー → `parse_let_statement`
  - `let ( Ident (, Ident)+ )` 直後が `:` 以外 → `parse_tuple_let_statement`
  - その他すべて → `parse_match_pattern`
- **Rationale**: 既存の全ピン留めテストの出力を完全に保持しつつ、一般パターンと型注釈付きタプルパターンのみを確実に `Statement::PatternLet` へルーティングできる。

### Decision 2: `MatchTable.let_patterns` による解決済みパターン保持
- **Context**: 解決済みパターンの所有者を明確化し、`flow.rs`、`evaluation.rs`、`codegen.rs` から一貫して参照できるようにする。
- **Selected Approach**: `src/semantic/tagged_unions.rs` の `MatchTable` に `let_patterns: Vec<(Span, ResolvedMatchArm)>` を配置し、スパンキーで検索する。
- **Rationale**: 既存の `MatchSite` や `invalid_patterns` と同じライフサイクル・アクセス経路（`inputs.matches`）に乗るため、アーキテクチャの統一が保たれる。

### Decision 3: `TempRole::PatternLetSubject` と `is_dedicated_temp` への追加
- **Context**: 一時変数スロットの事前確保。
- **Selected Approach**: `TempRole::PatternLetSubject` を新設し、`evaluation.rs` で右辺の `ResolvedType` を持つ要求を発行し、`cnames.rs:1170-1182` の `is_dedicated_temp` に追加する。
- **Rationale**: 関数先頭での一時変数宣言順序とスタックフレーム管理が既存の `TupleBinding` や `MatchSubject` と完全に揃う。

### Decision 4: `codegen/tagged_unions.rs` による抽出代入ヘルパーの提供
- **Context**: `let` および仮引数パターンからのメンバー抽出式の生成。
- **Selected Approach**: `tagged_unions.rs` に `pub(super)` な `pattern_binding_assignments` を新設し、Cルート変数からの抽出代入式ペアを一括生成する。
- **Rationale**: privateな `MatchPath` を外部に露出させず、`match` arm の束縛抽出ロジック（`pattern_binding_value`）を100%再利用できる。
