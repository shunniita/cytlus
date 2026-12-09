# Design Document: let-patterns

## Overview

Cytlusコンパイラにおいて、`match` 式で利用可能な反駁不能（irrefutable）な一般パターン（タプル、構造体、配列、単一variantのEnum、ワイルドカード `_`、省略 `..`、`|` 候補）を、`let` 局所変数宣言および通常関数の仮引数で使用可能にする。これにより、値を分解するためだけに1アームの `match` 式を書く必要をなくし、宣言的なデータ分解を簡潔に記述できるようにする。

既存の構文解析・型検査・網羅性判定（`analyze_coverage`）・所有権追跡（`bind_pattern_moves`）・C言語コード生成における抽出基盤を最大限再利用する。型注釈のない平坦な `let x = expr;`・`let _ = expr;`・`let (a, b) = expr;`（tuple-let-bindings）については、決定論的なパーサールーティング規則（Rule N4）により既存の処理経路を維持し、診断メッセージおよび生成されるCコードのバイト完全一致を保証する（要件1.6）。また、C形式 `for` の初期化節における未対応診断（要件5.2）を確実に保護する。

本仕様は `requirements.md`（要件1〜5）に基づく技術設計であり、`workflow-delegation.md` に従い設計およびタスクのレビュー合格版をもって実装へ進める。

### Goals

- `let P = expr;` および `let P: T = expr;` において、反駁不能な一般パターン `P` を受理し、各束縛名を不変ローカル変数として宣言・初期化する。
- 通常関数（汎用関数を含む）の仮引数 `P: T` において反駁不能なパターン `P` を受理し、各束縛名を本体で利用可能な不変引数として初期化する。
- 反駁可能なパターン（リテラル、範囲、複数variantを持つEnum、片方のみのbool等）および型の不一致をコンパイル時に検知し、未照合の値の例（witness）を添えた明確な診断を出力する。
- move型を含むパターンの束縛において、右辺全体を適切に消費し、束縛変数を移動可能な値として所有権解析（`flow.rs` の3パスおよび引数初期化ループ）に統合する。
- 既存の平坦な変数宣言およびタプル分割代入の生成Cコードをバイト単位で保ち、リグレッションをゼロにする。
- パターンによって束縛された変数が本体で未使用の場合でも、E2E検証環境（`-pedantic-errors -Werror=implicit-function-declaration -Werror=unused-function -Werror=parentheses`）および厳格なCコンパイラ警告環境（`-Werror=unused-variable` / `-Werror=unused-but-set-variable`）で警告なくコンパイルできるCコードを出力する（要件5.3）。

### Non-Goals

- `mut`・`ref`・参照パターンの束縛（`let mut (a, b)` や `(mut a, b)`、`fn f(mut (a, b): T)` を含む）はサポートしない（未対応診断を出力）。
- `let P = expr else { ... }` 構文の導入は行わない。
- 右辺を `&place` として観察モードで分解する構文は導入しない（所有権束縛のみ）。
- C形式の `for (let ..; ..; ..)` の初期化節における一般パターンの導入は行わない（平坦形式のみ）。
- `#[export]` 関数、extern "C" 外部関数、および参照型（`&T`、`&mut T`）の仮引数における一般パターンはサポートしない。
- `for x in iter` のループ変数位置や、分割代入 `(a, b) = rhs;` の左辺の一般化は行わない。

---

## Boundary Commitments

### This Spec Owns

- 通常関数ブロック内の `let P = expr;` および `let P: T = expr;` の構文解析、型検査、反駁不能性判定、所有権登録、およびC言語コード生成。
- 通常関数（汎用関数を含む）の仮引数 `P: T` の構文解析、重複名検査、型検査、反駁不能性判定、およびCシグネチャ・本体先頭展開コード生成。
- 反駁可能パターンの拒否と、代表反例（witness）を含む新しい診断メッセージの定義。
- パターン束縛変数の未使用警告を抑止するC言語キャスト（`(void)`）の生成。
- 既存平坦形式との後方互換性保証およびバイト完全一致検証スクリプト（`tests/let_patterns/compat.ps1`）。
- 利用者向け言語仕様書（`docs/LANGUAGE_SPEC.md`）の更新とテスト例の同期。

### Out of Boundary

- `match` 式自体のパターン構文・網羅性判定アルゴリズムの基本ロジック（`src/semantic/patterns/coverage.rs` は既存機能を呼び出すのみ）。
- `mut` 修飾子による可変束縛パターンのサポート（将来仕様）。
- 参照型引数および外部ABI関数（`#[export]`, extern "C"）のシグネチャ拡張。
- 分割代入文（`Statement::TupleAssign`）の一般化。

### Allowed Dependencies

- `src/ast.rs` は構文ノード定義のみを持ち、意味解析やC名割当に依存しない。
- `src/parser/patterns.rs` の `parse_match_pattern`（既存の `pub(super)`）を `let` および仮引数パーサーから直接呼び出す。
- `src/semantic/patterns.rs` の `PatternChecker` および `src/semantic/patterns/coverage.rs` の `check_irrefutable_coverage`（内部で `analyze_coverage` を使う）を用いて型付けと反駁不能性を判定する。
- `src/semantic/moves/flow.rs` の `bind_pattern_moves` を用いてmove型束縛を所有権追跡状態に登録する。
- `src/cnames.rs` を用いて、仮引数パターンのC関数引数用合成識別子（基底名 `cytlus_param`、`NamePosition::BlockScope`）および各束縛変数のブロック名割当を行う。
- `src/codegen/tagged_unions.rs` で確立された `pattern_binding_value` を活用するヘルパーをコード生成で再利用する。
- 外部依存クレートの追加は行わず、Rust標準ライブラリのみを使用する。

### Revalidation Triggers

- `analyze_coverage` のシグネチャまたは戻り値構造の変更 → `let` / 仮引数の反駁不能性検査および反例メッセージ生成を再検証。
- `Pattern` AST 列挙型のバリアント追加・変更 → `parse_statement`、`parse_function_params`、コード生成のパターン走査を再検証。
- C言語のシグネチャ生成ルール（`cnames.rs` / `codegen.rs`）の変更 → 仮引数の合成引数名生成と平坦形式のバイト一致性を再検証。

---

## Architecture

### Existing Architecture Analysis

1. **構文解析 (Parser)**:
   - `parse_statement` は `TokenType::Let if self.peek_token_is(&TokenType::LParen)` の場合に `parse_tuple_let_statement` を呼び出し、それ以外を `parse_let_statement` に送る。
   - `parse_for_statement`（`:1089`）も初期化節で `parse_let_statement` を呼び出している。`tests/tuple_let_bindings.rs:352-355` が固定する通り、`for (let (a, b) = ...)` は `parse_let_statement` 内部の `expect_binding_name` で拒否される必要がある。
   - `parse_function_params` は `expect_parameter_name` を経由して各引数を単一の `Identifier` として解析していた。Cytlusでは単一引数名 `_`（`:1897`）は有効な識別子として扱われる（`tests/tuple_let_bindings.rs:346`）。
2. **意味解析 (Semantic)**:
   - `Statement::Let` と `Statement::TupleLet` はそれぞれ個別に型付けされ、`TupleLet` では入れ子や型注釈が拒否されていた。
   - `match` 式向けに `src/semantic/patterns.rs`（`PatternChecker`）と `coverage.rs`（`analyze_coverage`）が整備されており、型検査、重複名検査、反例（witness）探索が実装されている。
   - パターン解決結果の集約先として `MatchTable`（`src/semantic/tagged_unions.rs:144-151`）が存在する。
3. **所有権追跡 (Move Flow)**:
   - `src/semantic/moves/flow.rs` には `statement_uses`（`:157`）、引数初期化ループ（`:256-306`）、`check_statement_inputs`（`:332-347`）、`check_statement`（`:795-819`）の各走査が存在する。
4. **一時変数管理 (Evaluation & CNames & Codegen)**:
   - `TupleLet` の一時変数は `src/semantic/evaluation.rs` で `EvaluationTempRequest`（`TempRole::TupleBinding`）として要求され、`src/types.rs` の `TempRole` に従って `src/cnames.rs:1170-1182`（`is_dedicated_temp`）で関数先頭に宣言される。
   - `creserved.rs:27-31` の `NamePosition` は `FileScope`, `BlockScope`, `Member` の3種である。合成引数名は `registry.allocate("cytlus_param", NamePosition::BlockScope)` により `cytlus_param` 等として割り当てる。
   - 実際のCコンパイラ出力（`target/debug/cytlusc.exe` 検証結果）は `i32`、`cytlus_tuple_0`、メンバー名 `cytlus_element_0`、一時変数名 `cytlus_tempN` である。

### Architecture Pattern & Boundary Map

```mermaid
flowchart TD
    subgraph Parser [構文解析: parser.rs / patterns.rs]
        Tokens[Token Stream] --> StmtRoute{let / param ?}
        StmtRoute -->|for文初期化節| ParseLetStmt[parse_let_statement: 既存診断維持]
        StmtRoute -->|Rule N4 a: 平坦 let x| FlatLet[Statement::Let]
        StmtRoute -->|Rule N4 b: 平坦 let a, b| TupleLet[Statement::TupleLet]
        StmtRoute -->|Rule N4 c: 一般パターン / 型注釈付きタプル| PatLet[Statement::PatternLet]
        StmtRoute -->|単一名 / 単一 _ 引数| SingleParam[Parameter.pattern: Binding]
        StmtRoute -->|複合パターン仮引数| PatParam[Parameter.pattern: 一般Pattern]
        PatLet --> ParseMatchPattern[parse_match_pattern]
        PatParam --> ParseMatchPattern
    end

    subgraph Semantic [意味解析: semantic.rs / patterns.rs]
        FlatLet & TupleLet --> LegacySemantic[既存の意味解析経路]
        PatLet --> CheckLetPattern[check_let_pattern]
        SingleParam & PatParam --> CheckParamPattern[check_param_pattern]
        CheckLetPattern & CheckParamPattern --> PatternChecker[PatternChecker: 型整合・重複束縛検査]
        PatternChecker --> AnalyzeCoverage[analyze_coverage: 網羅性検査]
        AnalyzeCoverage -->|反駁可能| EmitRefutableError[診断: refutable pattern + witness]
        AnalyzeCoverage -->|反駁不能| PatternTable[MatchTable.let_patterns: Span -> ResolvedMatchArm]
    end

    subgraph EvaluationFlow [評価・所有権解析]
        PatternTable --> TempReq[evaluation.rs: TempRole::PatternLetSubject 要求]
        PatternTable --> MoveFlow[flow.rs: 4パスでの move 型 Available 登録]
    end

    subgraph Codegen [C言語コード生成: cnames.rs / codegen.rs / tagged_unions.rs]
        LegacySemantic --> LegacyEmit[既存Cコード生成: バイト完全一致]
        TempReq --> PredeclareTemps[関数先頭での一時変数宣言]
        PredeclareTemps --> NewEmit[pattern_binding_assignments による展開 + void キャスト]
        MoveFlow --> NewEmit
    end
```

- **Selected Pattern**: 既存の `Statement::Let`、`Statement::TupleLet`、および `parse_let_statement`（C形式 `for` 用）の経路を100%温存し、一般パターンおよび型注釈付きパターンを新設の `Statement::PatternLet` と `Parameter.pattern` に振り分ける「デュアルパス分離アーキテクチャ」。
- **Integration Points**: 構文解析では決定論的パーサールーティング規則（Rule N4）により `parse_match_pattern`（`pub(super)`）を再利用し、意味解析では coverage.rs の `check_irrefutable_coverage` を呼び出して `MatchTable.let_patterns` に記録。コード生成では `TempRole::PatternLetSubject` により関数先頭で一時変数を確保し、`src/codegen/tagged_unions.rs` のヘルパーによる直接抽出代入を行う。

### Technology Stack

| レイヤー | 技術選定 / バージョン | 役割 | 備考 |
|---|---|---|---|
| コンパイラ言語 | Rust 2024 edition | 構文解析、意味解析、Cコード生成 | 外部クレート依存なし |
| 出力ターゲット | 標準C (C99/C11/C17/C23) | コンパイル対象コード | GNU拡張不使用、警告ゼロ |
| テスト・検証 | PowerShell / Rust test / gcc / clang | ユニットテスト、E2E検証、互換性比較 | `tests/let_patterns/compat.ps1` |

---

## File Structure Plan

### Directory Structure

```
src/
├── ast.rs                                # Statement::PatternLet の新設、Parameter.pattern への一般化
├── parser.rs                             # parse_statement での Rule N4 分岐、parse_function_params 改修
├── parser/
│   └── patterns.rs                      # parse_match_pattern の呼出（既存 pub(super) のまま）
├── types.rs                              # TempRole::PatternLetSubject の追加
├── semantic.rs                           # Statement::PatternLet とパターン仮引数の型付けディスパッチ
├── semantic/
│   ├── generic_types/
│   │   ├── globals.rs                   # 汎用関数シグネチャ索引の Pattern 対応
│   │   └── functions/
│   │       └── worklist.rs              # invalid_patterns の複製合流
│   ├── generic_types/
│   │   └── instances.rs                 # invalid_match_pattern_at による重複診断抑止
│   ├── scopes.rs                        # 仮引数・束縛変数のスコープ登録
│   ├── tagged_unions.rs                 # MatchTable.let_patterns テーブル定義
│   ├── typing.rs                        # 型検査ヘルパー
│   ├── evaluation.rs                    # TempRole::PatternLetSubject の一時変数要求（右辺 ResolvedType 使用）
│   ├── references.rs                    # Statement::PatternLet の参照走査
│   ├── returns.rs                       # Statement::PatternLet の戻り値走査
│   └── patterns.rs                      # check_let_pattern / check_param_pattern の新設
│   └── patterns/
│       ├── coverage.rs                  # check_irrefutable_coverage の新設（analyze_coverage は private のまま）
│       └── coverage/
│           └── diagnostics.rs           # render_witness (pub(super)) による refutable pattern 診断文と witness の描画
│   └── moves/
│       └── flow.rs                      # Statement::PatternLet およびパターン仮引数の 4 パス move 登録
├── cnames.rs                             # is_dedicated_temp 拡張、cytlus_param 合成引数名割当
└── codegen.rs                            # Statement::PatternLet および仮引数先頭展開の C 生成
└── codegen/
    └── tagged_unions.rs                 # pattern_binding_assignments ヘルパーの新設 (pub(super))
tests/
├── tuple_let_bindings.rs                 # 既存ピン留めテストの整合性検証
├── let_patterns.rs                       # 受理・拒否・move・C実行・未対応位置の結合テスト
└── let_patterns/
    ├── docs.py                          # 要件 5.4 言語仕様ドキュメント例の同期検証スクリプト
    ├── compat.ps1                       # 既存プログラムの C 出力バイト一致性を検証するスクリプト
    └── compat/
        ├── inventory.json               # 比較対象テストケースリスト（既存 e2e 等）
        └── embedded/                    # match_patterns 同様の埋め込みテストケース展開用
docs/
└── LANGUAGE_SPEC.md                      # let および仮引数におけるパターンの仕様記述
```

### Modified Files

| ファイルパス | コンポーネント | 変更する責務 |
|---|---|---|
| `src/ast.rs` | AST定義 | `Statement::PatternLet { token, pattern, value_type, value }` の追加。`Parameter` 構造体を `pub struct Parameter { pub mut_span: Option<Span>, pub pattern: Pattern, pub param_type: TypeSyntax }` に確定。 |
| `src/parser.rs` | 構文解析 | `parse_statement` において Rule N4 を実装。平坦単一変数・平坦タプル・不正平坦入力を既存パーサーへ、一般パターンを `parse_match_pattern` へ分岐。`parse_let_statement` は C形式 `for` のために変更せず維持。`parse_function_params` で仮引数パターンを解析（単一名 `_` は通常引数経路を維持）。 |
| `src/types.rs` | 型・計画定義 | `TempRole::PatternLetSubject` を新設。 |
| `src/semantic.rs` | 意味解析 | `Statement::PatternLet` の意味解析ハンドラを追加。関数の仮引数検証において、パターン仮引数の重複名検査（要件2.4）および無効位置診断（要件2.5）を実施。 |
| `src/semantic/generic_types/functions/worklist.rs` | 意味解析 (Generics) | `static_bodies.matches.invalid_patterns` 経由で let/param パターンの宣言時エラーを `source_uses.invalid_match_patterns` へ複製（要件2.3）。 |
| `src/semantic/generic_types/instances.rs` | 意味解析 (Generics) | `invalid_match_pattern_at` により具体化時の重複診断出力を抑止。 |
| `src/semantic/generic_types/globals.rs` | 意味解析 (Generics) | 汎用関数シグネチャのインデックス登録処理を `Parameter.pattern` に適合。 |
| `src/semantic/scopes.rs` | スコープ管理 | パターン仮引数および `PatternLet` の各束縛変数のブロックスコープ登録。 |
| `src/semantic/tagged_unions.rs` | 意味解析モデル | `MatchTable` に `let_patterns: Vec<(Span, ResolvedMatchArm)>` を追加し、`let_pattern_at(Span)` を提供。 |
| `src/semantic/typing.rs` | 型検査 | 関数仮引数の型検査処理を `Parameter.pattern` に適合。 |
| `src/semantic/evaluation.rs` | 評価計画 | `Statement::PatternLet` に対し、右辺式の `ResolvedType` を用いて `TempKey { owner: token.span, role: TempRole::PatternLetSubject, ordinal: 0 }` を持つ `EvaluationTempRequest` を発行（`:469`, `:961`, `:1114`, `:1850`）。 |
| `src/semantic/references.rs` | 参照検査 | `statement_references`（`:150`）に `Statement::PatternLet` を追加。 |
| `src/semantic/returns.rs` | 戻り値検査 | `statement_returns`（`:35`）に `Statement::PatternLet` を追加。 |
| `src/semantic/patterns.rs` | パターン検査 | `check_let_pattern` および `check_param_pattern` を追加。`invalid_match_pattern_at` の確認、型検査、重複束縛名・`|` 整合性検査、`analyze_coverage` 呼出による反駁不能性判定を実施。 |
| `src/semantic/patterns/coverage.rs` | 網羅性解析 | `check_irrefutable_coverage` を新設し、同ファイル内の `analyze_coverage` を1armで呼ぶ。 |
| `src/semantic/patterns/coverage/diagnostics.rs` | 診断文描画 | `render_witness` を `pub(super)` に変更。反駁可能パターンに対する診断文 `refutable pattern in \`let\` binding: \`{witness}\` is not covered` および `refutable pattern in function parameter: \`{witness}\` is not covered` を生成し `cx.matches.coverage_diagnostics` へ追加。 |
| `src/semantic/moves/flow.rs` | 所有権解析 | 4つの走査パス（`statement_uses` `:157`、引数初期化ループ `:256-306`、`check_statement_inputs` `:332-347`、`check_statement` `:795-819`）に `Statement::PatternLet` およびパターン仮引数を `inputs.matches.let_pattern_at(site)` 経由で統合。 |
| `src/cnames.rs` | C名割当 | `is_dedicated_temp`（`:1170-1182`）に `TempRole::PatternLetSubject` を追加。`Statement::PatternLet`（`:1342`, `:1990-2020`）の束縛名割当。パターン仮引数（`:1547-1554`）に対し、`registry.allocate("cytlus_param", NamePosition::BlockScope)` で合成引数名を割り当て、束縛名をブロックスコープに割当。 |
| `src/codegen/tagged_unions.rs` | Cコード生成 | `pattern_binding_assignments`（`pub(super)`）を新設し、Cルート変数から各束縛変数への抽出代入式ペアを生成。 |
| `src/codegen.rs` | Cコード生成 | `Statement::PatternLet`（`:940-1000`）のコード生成（関数先頭一時変数宣言、右辺評価代入、`pattern_binding_assignments` による抽出代入、未使用変数への `(void)` キャスト出力）を追加。関数ヘッダでの合成引数名出力と本体先頭での展開コード生成（`:745-800`）を追加。 |
| `tests/tuple_let_bindings.rs` | テスト | 既存のピン留めテストのうち、本仕様で受理されるケースを更新し、平坦形式の回帰を検証。 |
| `src/parser.rs` | テスト | `binding_patterns_report_once_at_the_first_token_and_recover`（`:2514`）の更新。 |
| `tests/let_patterns.rs` | テスト | 要件1〜5を網羅するテスト群を新設（float/stringリテラル反駁テスト等を含む）。 |
| `docs/LANGUAGE_SPEC.md` | ドキュメント | 言語仕様書の `let` 宣言および関数定義の節を更新。 |

---

## System Flows

```mermaid
sequenceDiagram
    autonumber
    actor Dev as 開発者 / テスト
    participant P as Parser (parser.rs)
    participant S as Semantic (semantic.rs)
    participant C as Coverage (coverage.rs)
    participant E as Evaluation (evaluation.rs)
    participant M as MoveFlow (flow.rs)
    participant CG as Codegen (codegen.rs)

    Dev->>P: let P [: T] = expr; または fn f(P: T)
    P->>P: Rule N4 による平坦/パターンの確定
    P->>S: Statement::PatternLet または Parameter { pattern, .. }
    S->>S: invalid_match_pattern_at(span) 確認
    S->>S: 右辺式 expr の型付け (T_val)
    opt 型注釈 T がある場合
        S->>S: T_val と T の整合性検査
    end
    S->>S: PatternChecker によるパターンの型付け & 束縛名抽出
    S->>C: analyze_coverage(T_val, &[ResolvedMatchArm], enums, structs)
    alt 反駁可能な場合 (missing あり)
        C-->>S: Some(Missing { witness, .. })
        S-->>Dev: 診断: refutable pattern in `let` binding: `{witness}` is not covered
    else 反駁不能な場合 (missing なし)
        C-->>S: None (OK)
        S->>S: MatchTable.let_patterns に ResolvedMatchArm を記録
        S->>E: EvaluationTempRequest (TempRole::PatternLetSubject, T_val) 発行
        S->>M: flow.rs 4パス: 右辺消費 (Value) & bind_pattern_moves で Available 登録
        S->>CG: ValidatedProgram
        CG->>CG: 関数先頭: T_val cytlus_temp0; 一時変数宣言
        CG->>CG: 本体: cytlus_temp0 = expr;
        CG->>CG: const T_b name = cytlus_temp0.path; (pattern_binding_assignments)
        CG->>CG: (void)name; (未使用警告抑止)
        CG-->>Dev: 出力Cコード
    end
```

---

## Requirements Traceability

| 要件ID | 要件の要約 | 実装コンポーネント | インターフェース / 契約 | 検証フロー |
|---|---|---|---|---|
| **1.1** | 型注釈なし `let P = expr;` の反駁不能分解と不変ローカル宣言 | `parser`, `semantic::patterns`, `codegen` | `Statement::PatternLet`, `check_let_pattern` | 型推論とフィールド展開のユニット/E2Eテスト |
| **1.2** | 型注釈付き `let P: T = expr;` の型照合とPの検査 | `parser`, `semantic::patterns` | `check_let_pattern(pattern, Some(T))` | 型不一致時の診断テスト、一致時の正常E2Eテスト |
| **1.3** | `match` と同等のパターン構文（入れ子、`_`、`..`、`|`）と `()`/`(a)` 診断 | `parser::patterns` | `parse_match_pattern`, `parse_tuple_pattern` | 各種構文パターンのパーステスト、要素不足タプル診断 |
| **1.4** | 右辺の1回のみ評価と停止時の後続不実行 | `semantic::evaluation`, `codegen` | `TempRole::PatternLetSubject`, 一時変数保持 | 副作用関数（カウンターインクリメント等）による1回評価検証 |
| **1.5** | 不変 `let` と同等のスコープ・初期化・再宣言規則 | `semantic::scopes`, `semantic` | `scopes.declare`, `validate_declaration_name` | 右辺評価中の未初期化参照エラー、シャドーイング検証 |
| **1.6** | 平坦形式（`let x`, `let _`, `let (a, b)` 型注釈なし）のバイト単位完全一致 | `parser`, `codegen` | `Statement::Let`, `Statement::TupleLet` | `tests/let_patterns/compat.ps1` によるバイト完全一致比較 |
| **2.1** | 仮引数 `P: T` の反駁不能分解と本体での不変引数化 | `parser`, `semantic`, `codegen` | `Parameter.pattern`, `generate_function` | 仮引数分解関数の呼び出しと計算結果E2Eテスト |
| **2.2** | パターン仮引数の呼び出し側構文・評価順・型検査の不変 | `semantic::typing`, `codegen` | `Expression::Call` 型検査, 引数評価順生成 | 既存の関数呼び出しテストおよび引数評価順テスト |
| **2.3** | 汎用関数の型仮引数に対する宣言時パターン検査 | `semantic::generic_types`, `patterns` | `worklist.rs`, `instances.rs` (`invalid_patterns`) | 単体汎用関数宣言時の型エラー・受理テスト（未具体化含む） |
| **2.4** | 同一関数の仮引数間での重複束縛名の診断 | `semantic` | `report_duplicate("parameter", ...)` | 重複パラメータ名診断テスト（`duplicate parameter declaration`） |
| **2.5** | `#[export]`、extern "C"、参照型引数でのパターン拒否 | `semantic` | `validate_parameter_pattern_restrictions` | 境界外位置での未対応診断テスト |
| **3.1** | 反駁可能パターンの拒否と反例（witness）の表示 | `semantic::patterns::coverage` | `analyze_coverage`, `render_witness` | リテラル・範囲・Enum・boolの反駁可能診断テスト |
| **3.2** | 単一variantのEnumの反駁不能受理 | `semantic::patterns::coverage` | `constructor_count == 1` | 1-variant Enumの分解受理テスト |
| **3.3** | パターンの形と型の不一致診断 | `semantic::patterns` | `PatternChecker::report_shape` | 型違いパターン（boolにタプル等）のエラーテスト |
| **3.4** | パターン内重複名および `|` 候補間の名前/型不一致診断 | `semantic::patterns` | `report_duplicate`, `check_alternative`・`merge_alternative_binding`（`patterns.rs:596`, `:608`） | 重複束縛名・`|` 候補不整合の診断テスト |
| **3.5** | エラー報告後の後続宣言・文の解析継続（回復） | `parser`, `semantic` | `ParseAbort`, `cx.diagnostics` | 複数エラー検出と回復テスト |
| **4.1** | move型を含む右辺の消費と束縛変数の移動可能性 | `semantic::moves::flow` | `check_expression(Value)`, `bind_pattern_moves` | move束縛後の再利用エラー・正常移動テスト |
| **4.2** | 右辺評価における既存移動規則の適用（構造体フィールド移動等） | `semantic::moves::flow` | `check_expression(Value)` | 構造体フィールドからの移動不可診断テスト |
| **4.3** | 仮引数パターンのmove型束縛に対する所有権規則 | `semantic::moves::flow` | 引数ループでの `Availability::Available` 登録 | move型仮引数パターンの消費・再利用診断テスト |
| **5.1** | 既存プログラムの判定・診断・C出力の保持 | 全体 | リグレッションテスト | 既存回帰テスト全スイート（`run_compact.ps1`）実行 |
| **5.2** | 対象外位置（`mut`, `ref`, `let ... else`, for初期化等）での従来診断 | `parser`, `semantic` | `expect_binding_name`, 未対応診断 | 境界外パターンの1件診断テスト |
| **5.3** | 未使用束縛変数に対するCコンパイラ警告ゼロ保証 | `codegen` | `(void)name;` 出力 | E2E警告フラグ付与でのgcc/clangコンパイルテスト |
| **5.4** | 利用者文書への受理例・拒否例の記載 | ドキュメント | `docs/LANGUAGE_SPEC.md`, `docs.py` | `tests/let_patterns/docs.py` によるドキュメント例検証 |

---

## Components and Interfaces

### 1. Syntax & Parsing (`src/parser.rs`, `src/parser/patterns.rs`, `src/ast.rs`)

| 項目 | 詳細 |
|---|---|
| **責務** | `let` 文および仮引数におけるパターンの構文解析と、決定論的ルール (Rule N4) に基づく振り分け。 |
| **関連要件** | 1.1, 1.2, 1.3, 1.6, 2.1, 2.5, 3.5, 5.1, 5.2 |

#### ASTノード定義 (`src/ast.rs`)
```rust
#[derive(Debug, PartialEq, Clone)]
pub enum Statement {
    Let {
        token: Token,
        mutability: Mutability,
        name: Identifier,
        value: Expression,
        value_type: Option<TypeSyntax>,
    },
    TupleLet {
        token: Token,
        names: Vec<Identifier>,
        value: Expression,
    },
    PatternLet {
        token: Token,
        pattern: Pattern,
        value_type: Option<TypeSyntax>,
        value: Expression,
    },
    // ... 他の既存バリアント
}

#[derive(Debug, PartialEq, Clone)]
pub struct Parameter {
    pub mut_span: Option<Span>,
    pub pattern: Pattern,
    pub param_type: TypeSyntax,
}
```

#### パーサー振り分け契約: Rule N4 (`src/parser.rs`)
- `parse_statement`:
  - `TokenType::Let` を検出した場合、ブロック文レベルのヘルパー `parse_statement_let` を呼び出す。
  - `parse_let_statement` は改修せず、`expect_binding_name` による平坦変数名検査を維持する。これにより `parse_for_statement`（`:1089`）が呼び出す `parse_let_statement` は常に平坦宣言のみを要求し、`for (let (a, b) = ...)` に対する既存診断（`a variable name after \`let\`` at `(`）を100%保持する（要件5.2）。
  - `parse_statement_let` は以下の決定論的規則（Rule N4）に従って分岐する：
    1. **Rule N4(a)**: `let` の直後が `Ident` であり、その次のトークンが `(`・`::`・`{`・`|`・`.` のいずれでもない場合 → 既存の `parse_let_statement` を呼び出す（変更なし）。`let a 42;` のような従来の構文エラーもここで従来の診断になる。
    2. **Rule N4(b)**: `let` の直後が `(` であり、lexerを複製した先読みで `(` の後を最初の `)`・`=`・`;`・入力終端まで走査し、その範囲が `_` 以外の `Ident` と `,` だけから成り、`Ident` を2個以上含み、`)` の直前が `,` でなく、`)` で終わった場合はその直後が `:` でない場合 → 既存の `parse_tuple_let_statement` を呼び出す（変更なし）。入れ子の `(` や `_`・literal・`mut`・`.` を含む場合は該当しない。これにより、既存の不正な平坦入力（`let (a b)`, `let (a, b =` 等）は従来どおり `parse_tuple_let_statement` で診断され（要件5.1）、`let (_, b)`・`let (a, _)` は (c) へ進んで受理される。
    3. **Rule N4(c)**: 上記以外（`let Wrapper(x)`, `let Option::Some(x)`, `let 1`, `let true`, `let "s"`, `let -1`, `let ()`, `let (a)`, 末尾カンマ `(a,)`、タプル内の `mut`、タプル内のリテラル、`field.x`、および閉じ括弧後に `:` が続く型注釈付きタプル `let (a, b): T` 等） → `parse_match_pattern` を呼び出して `Statement::PatternLet` を構築する。
    4. **`let mut ...` の処理**: `let` 直後に `mut` がある場合は `parse_let_statement` を呼ぶ。`consume_optional_mut()` が `mut` を消費した後、`expect_binding_name` が `(` や `-1` を検知し、`patterns are not supported in \`let\`; use a flat list of names` を単一の診断として報告する（要件5.2）。
- `parse_function_params`:
  - 各引数について、単一識別子（`_` を含む）の場合は `Pattern::Binding(Identifier)` として通常引数経路を維持する（要件5.1）。
  - `(` や `{`、`[` 等の複合パターンで始まる場合は `parse_match_pattern` を呼び出し、`Parameter { mut_span: None, pattern, param_type }` を構築する。`mut (a, b): T` のように `mut` が付与された複合パターンは未対応診断として拒否する（要件5.2）。

---

### 2. Semantic Pattern Checking & Coverage (`src/semantic/patterns.rs`, `coverage.rs`, `diagnostics.rs`, `tagged_unions.rs`)

| 項目 | 詳細 |
|---|---|
| **責務** | パターンの型付け、重複束縛名検査、`|` 整合性、および `analyze_coverage` 呼出による反駁不能性判定とテーブル格納。 |
| **関連要件** | 1.1, 1.2, 2.1, 2.3, 2.4, 3.1, 3.2, 3.3, 3.4 |

#### 意味解析モデルとストレージ (`src/semantic/tagged_unions.rs`, `src/types.rs`)
- `MatchTable`（`src/semantic/tagged_unions.rs:144-151`）に以下のテーブルとアクセサを追加する：
  ```rust
  pub(crate) let_patterns: Vec<(Span, ResolvedMatchArm)>,
  ```
  ```rust
  impl MatchTable {
      pub(crate) fn record_let_pattern(&mut self, site: Span, arm: ResolvedMatchArm) {
          self.let_patterns.push((site, arm));
      }
      pub(crate) fn let_pattern_at(&self, site: Span) -> Option<&ResolvedMatchArm> {
          self.let_patterns.iter().find(|(span, _)| *span == site).map(|(_, arm)| arm)
      }
  }
  ```
- 意味解析パス（`check_let_pattern` / `check_param_pattern`）は型検査と反駁不能性検証が完了したパターンを `ResolvedMatchArm { span, legacy_variant: None, pattern, bindings, guard: None }` として `cx.matches.record_let_pattern(site, arm)` に登録する。
- `ResolvedBinding`（`src/types.rs:530-533`）は既存の定義 `{ declaration: Span, ty: ResolvedType }` を使用する。

#### 反駁不能性判定インターフェース
以下の検査関数を `src/semantic/patterns/coverage.rs` に置く。`analyze_coverage` は同じファイル内から呼ぶので可視性を変えない。`diagnostics.rs` の `render_witness` と `WitnessScope` だけを `pub(super)` にする：
```rust
pub(crate) fn check_irrefutable_coverage(
    match_span: Span,
    subject_type: &ResolvedType,
    arm: &ResolvedMatchArm,
    context_name: &str, // "`let` binding" または "function parameter"
    cx: &mut TypingContext<'_>,
) {
    let globals = cx.globals;
    let scope = WitnessScope {
        module: cx.current_module,
        imports: &globals.imports,
        structs: &globals.structs,
        struct_declaration: &|id| {
            let id = NamedTypeId::Struct(id);
            (globals.type_module(id), globals.is_type_public(id))
        },
        enum_declaration: &|id| {
            let id = NamedTypeId::Enum(id);
            (globals.type_module(id), globals.is_type_public(id))
        },
    };
    let coverage = analyze_coverage(subject_type, std::slice::from_ref(arm), &globals.enums, scope.structs);
    if let Some(missing) = coverage.missing {
        let witness = render_witness(&missing.witness, &globals.enums, &scope);
        let message = format!("refutable pattern in {context_name}: `{witness}` is not covered");
        cx.matches.coverage_diagnostics.push(Diagnostic::new(message, match_span));
    }
}
```

`check_let_pattern` の冒頭では、`patterns.rs:33-38` と同様に `let invalid_at_declaration = cx.globals.source_types.invalid_match_pattern_at(span);` を確認し、汎用関数の具体化時における重複エラー出力を抑止する。

#### 診断文の仕様（実コンパイラ完全一致）
- **`let` 宣言における反駁可能エラー**:
  `refutable pattern in `let` binding: `{witness}` is not covered`
- **関数仮引数における反駁可能エラー**:
  `refutable pattern in function parameter: `{witness}` is not covered`
- **重複パラメータ宣言**:
  `duplicate parameter declaration `{name}`` (`src/semantic.rs:1507`)
- **`|` 候補間での未束縛変数**:
  ``{name}` must be bound in every alternative` (`src/semantic/patterns.rs:580`)
- **`|` 候補間での型不一致**:
  ``{}` has type `{}` here but `{}` in the first alternative` (`src/semantic/patterns.rs:629-637`)

---

### 3. Evaluation & Move Flow (`src/semantic/evaluation.rs`, `src/semantic/moves/flow.rs`)

| 項目 | 詳細 |
|---|---|
| **責務** | 一時変数スロット要求、および所有権解析の全4パスにおける move 型変数の走査・登録。 |
| **関連要件** | 1.4, 4.1, 4.2, 4.3 |

#### 一時変数要求 (`src/semantic/evaluation.rs`, `src/types.rs`, `src/cnames.rs`)
- `src/types.rs` の `TempRole` に `PatternLetSubject` を追加。
- `src/cnames.rs:1170-1182` の `is_dedicated_temp` に `TempRole::PatternLetSubject` を追加。
- `src/semantic/evaluation.rs` において、`Statement::PatternLet` に対し右辺式の `ResolvedType` を用いて一時変数要求を発行：
  ```rust
  EvaluationTempRequest {
      key: TempKey {
          owner: token.span,
          role: TempRole::PatternLetSubject,
          ordinal: 0,
      },
      ty: rhs_resolved_type.clone(),
      kind: EvaluationTempKind::Value,
  }
  ```

#### フロー解析（`src/semantic/moves/flow.rs`）の4パス統合
1. `statement_uses`（`:157`）:
   `Statement::PatternLet { value, .. } => expression_uses(value, UseMode::Value, uses)?` を追加。
2. `check_statement_inputs`（`:332-347`）:
   `Statement::PatternLet` を追加。`self.inputs.matches.let_pattern_at(token.span)` から各束縛変数の `declaration_type` を検査し、`self.check_expression_inputs(value, checked)?` を実行。
3. `check_statement`（`:795-819`）:
   `Statement::PatternLet` に対し、`self.check_expression(value, UseMode::Value)?` を実行して右辺全体を消費し、`self.bind_pattern_moves(&arm.bindings)` を呼んで束縛変数を `Available` 登録。
4. パラメータ初期化ループ（`:256-306`）:
   パターン仮引数の場合、`self.inputs.matches.let_pattern_at(param_span)` から全束縛変数を走査し、値渡しでmove型を含むものを `flow.state.bindings.push((decl_span, Availability::Available))` に登録。

---

### 4. C Name Allocation & Codegen (`src/cnames.rs`, `src/codegen.rs`, `src/codegen/tagged_unions.rs`)

| 項目 | 詳細 |
|---|---|
| **責務** | Cターゲット安全な引数名割当、関数先頭一時変数宣言、抽出代入ヘルパー、および未使用変数警告抑止キャスト出力。 |
| **関連要件** | 1.4, 1.6, 2.1, 2.2, 5.3 |

#### 名前割当規則 (`src/cnames.rs`)
- 仮引数パターンは `registry.allocate("cytlus_param", NamePosition::BlockScope)` により `cytlus_param` 等のC引数名を割り当てる（初回使用時はサフィックスなしの `cytlus_param`、競合時のみサフィックスが付与される）。
- パターン内の各束縛識別子は `allocate_source_name` によりブロックスコープに割り当てる。

#### 抽出代入ヘルパー (`src/codegen/tagged_unions.rs`)
`src/codegen/tagged_unions.rs` に以下の `pub(super)` ヘルパーを追加し、ルートC式から各束縛変数への抽出式を生成する：
```rust
pub(super) fn pattern_binding_assignments(
    &self,
    pattern: &ResolvedPattern,
    bindings: &[ResolvedBinding],
    root_var: &str,
) -> Vec<(String, String)> // (c_name, value_expr)
```

#### 実際のCコード生成形状（実コンパイラ完全整合）

##### 1. `let` パターン文のC生成
入力例:
```cytlus
struct Point { x: i32, y: i32 }
let Point { x: a, y: b } = get_point();
```
生成Cコード:
```c
i32 main(void) {
    Point cytlus_temp0;

    cytlus_temp0 = get_point();
    const i32 a = cytlus_temp0.x;
    (void)a;
    const i32 b = cytlus_temp0.y;
    (void)b;
    // ...
}
```

##### 2. 既存平坦形式（要件1.6: バイト完全一致）
入力例:
```cytlus
let (a, b) = (1, 2);
```
生成Cコード:
```c
i32 main(void) {
    cytlus_tuple_0 cytlus_temp2;
    cytlus_tuple_0 cytlus_temp3;

    cytlus_temp3 = (cytlus_temp2.cytlus_element_0 = 1, cytlus_temp2.cytlus_element_1 = 2, cytlus_temp2);
    const i32 a = cytlus_temp3.cytlus_element_0;
    const i32 b = cytlus_temp3.cytlus_element_1;
    // ...
}
```
※ 既存の `Statement::TupleLet` のコード生成ロジックをそのまま通過させるため、空白・変数名を含めバイト単位で完全一致する。

##### 3. 関数仮引数パターンのC生成
入力例:
```cytlus
fn sum((a, b): (i32, i32)) -> i32 {
    return a + b;
}
```
生成Cコード:
```c
i32 sum(cytlus_tuple_0 cytlus_param) {
    const i32 a = cytlus_param.cytlus_element_0;
    (void)a;
    const i32 b = cytlus_param.cytlus_element_1;
    (void)b;
    return a + b;
}
```

---

## Data Models

### Logical Model: 意味解析モデルとパターン束縛
```mermaid
classDiagram
    class Statement {
        <<enum>>
        Let
        TupleLet
        PatternLet
    }

    class Parameter {
        +Option~Span~ mut_span
        +Pattern pattern
        +TypeSyntax param_type
    }

    class MatchTable {
        +Vec~Span, ResolvedMatchArm~ let_patterns
        +let_pattern_at(Span) Option~ResolvedMatchArm~
    }

    class ResolvedMatchArm {
        +Span span
        +Option~Span~ legacy_variant
        +ResolvedPattern pattern
        +Vec~ResolvedBinding~ bindings
        +Option~ResolvedMatchGuard~ guard
    }

    class ResolvedBinding {
        +Span declaration
        +ResolvedType ty
    }

    Statement --> MatchTable : PatternLet を登録
    Parameter --> MatchTable : パターン仮引数を登録
    MatchTable o-- ResolvedMatchArm
    ResolvedMatchArm o-- ResolvedBinding
```

---

## Error Handling

### Error Strategy
- エラー検出時はコンパイルを中断せず、可能な限り後続の独立した文・宣言の解析を継続する（要件3.5）。
- 診断メッセージは既存のコンパイラ標準書式に従い、ソースコード上の正確な位置（Span）と未照合の値（witness）を明示する。

### Error Categories and Diagnostic Messages

| エラー種別 | 条件 | 診断メッセージ | スパン |
|---|---|---|---|
| **反駁可能 `let` パターン** (要件3.1) | `let` のパターンが型の全値を網羅していない | `refutable pattern in `let` binding: `{witness}` is not covered` | パターン全体のSpan |
| **反駁可能 仮引数パターン** (要件3.1) | 仮引数パターンが型の全値を網羅していない | `refutable pattern in function parameter: `{witness}` is not covered` | パターン全体のSpan |
| **パターンの型不一致** (要件3.3) | パターンの構造と位置の型が合致しない | `a tuple pattern cannot match `{type}`` 等（既存のmatch診断） | パターンのSpan |
| **重複束縛名（パターン内・引数間）** (要件2.4, 3.4) | パターン内または同一関数の仮引数間で同一識別子が重複束縛された | `duplicate parameter declaration `{name}`` または `duplicate variable declaration `{name}`` | 重複した識別子のSpan |
| **`|` 候補間での未束縛変数** (要件3.4) | `|` の一部の候補に変数が現れない | ``{name}` must be bound in every alternative` | 該当パターンのSpan |
| **`|` 候補間での型不一致** (要件3.4) | `|` の候補間で束縛変数の型が一致しない | ``{}` has type `{}` here but `{}` in the first alternative` | 該当パターンのSpan |
| **無効位置パターン** (要件2.5, 5.2) | `#[export]`、extern "C"、参照引数、`mut` パターン等 | `patterns are not supported in #[export] functions` 等 | 該当位置のトークンSpan |

---

## Testing Strategy

### 1. 既存ピン留めテストの移行・整合表 (Pinned Tests Migration Table)

`src/parser.rs:2514`（`binding_patterns_report_once_at_the_first_token_and_recover`）および `tests/tuple_let_bindings.rs:292-341`（`invalid_binding_syntax_is_rejected_at_the_offending_token`）で固定されている各テスト行に対する本仕様での判定結果と根拠を以下に定義する。

| 対象コード | 変更前の結果 (旧) | 変更後の結果 (新) | 根拠・要件 (Rule N4) |
|---|---|---|---|
| `let () = (1, 2);` | 拒否: `a name in the tuple binding` at `)` | 拒否: `a tuple pattern needs at least two elements` at `()` | Rule N4(c) → `parse_match_pattern` (要件 1.3) |
| `let (a) = (1, 2);` | 拒否: `, between tuple binding names` at `)` | 拒否: `a tuple pattern needs at least two elements` at `(a)` | Rule N4(c) → `parse_match_pattern` (要件 1.3) |
| `let (a,) = (1, 2);` | 拒否: `a name in the tuple binding` at `)` | 拒否: `a tuple pattern cannot end with ,` at `,` | Rule N4(c) → `parse_match_pattern` |
| `let (a, b,) = (1, 2);` | 拒否: `a name in the tuple binding` at `)` | 拒否: `a tuple pattern cannot end with ,` at `,` | Rule N4(c) → `parse_match_pattern` |
| `let ((a, b), c) = ((1, 2), 3);` | 拒否: `patterns are not supported in let...` at `(` | **受理** (正常コンパイル) | Rule N4(c) → 入れ子タプルパターンの解禁 (要件 1.1, 1.3) |
| `let (a, (b, c)) = (1, (2, 3));` | 拒否: `patterns are not supported in let...` at `(` | **受理** (正常コンパイル) | Rule N4(c) → 入れ子タプルパターンの解禁 (要件 1.1, 1.3) |
| `let (a: i32, b) = (1, 2);` | 拒否: `, between tuple binding names` at `:` | 拒否: `expected \`)\` after the tuple pattern, found \`:\`` at `:` | Rule N4(c) → `parse_match_pattern` |
| `let (a, b): (i32, i32) = (1, 2);` | 拒否: `= after the tuple binding` at `:` | **受理** (正常コンパイル) | Rule N4(c) → 型注釈付きタプルパターンの解禁 (要件 1.2) |
| `let mut (a, b) = (1, 2);` | 拒否: `patterns are not supported in let...` at `(` | 拒否: `patterns are not supported in let...` at `(` | Rule N4: `mut` 消費後 `expect_binding_name` で拒否 (要件 5.2) |
| `let (mut a, b) = (1, 2);` | 拒否: `a name in the tuple binding` at `mut` | 拒否: `mut, ref, and reference patterns are not supported` at `mut` | Rule N4(c) → `parse_match_pattern` (要件 5.2) |
| `let (a, mut b) = (1, 2);` | 拒否: `a name in the tuple binding` at `mut` | 拒否: `mut, ref, and reference patterns are not supported` at `mut` | Rule N4(c) → `parse_match_pattern` (要件 5.2) |
| `let (_, b) = (1, 2);` | 拒否: `_ is not allowed in a tuple binding` at `_` | **受理** (正常コンパイル) | Rule N4(c) → ワイルドカードの解禁 (要件 1.3) |
| `let (a, _) = (1, 2);` | 拒否: `_ is not allowed in a tuple binding` at `_` | **受理** (正常コンパイル) | Rule N4(c) → ワイルドカードの解禁 (要件 1.3) |
| `let (a b) = (1, 2);` | 拒否: `, between tuple binding names` at `b` | 拒否: `, between tuple binding names` at `b` | Rule N4(b) → `parse_tuple_let_statement` (要件 5.1) |
| `let (a, b = (1, 2);` | 拒否: `, between tuple binding names` at `=` | 拒否: `, between tuple binding names` at `=` | Rule N4(b) → `parse_tuple_let_statement` (要件 5.1) |
| `let (a, b) (1, 2);` | 拒否: `= after the tuple binding` at `(` | 拒否: `= after the tuple binding` at `(` | Rule N4(b) → `parse_tuple_let_statement` (要件 5.1) |
| `let (a, b) = ;` | 拒否: `an expression` at `;` | 拒否: `an expression` at `;` | Rule N4(b) → `parse_tuple_let_statement` (要件 5.1) |
| `let (a, b) = (1, 2) }` | 拒否: `; after the let statement` at `}` | 拒否: `; after the let statement` at `}` | Rule N4(b) → `parse_tuple_let_statement` (要件 5.1) |
| `for (let (a, b) = ...)` | 拒否: `a variable name after let` at `(` | 拒否: `a variable name after let` at `(` | `parse_for_statement` → `parse_let_statement` (要件 5.2) |
| `let E::V(x) = e;` | 拒否: `patterns are not supported in let...` at `E::V(x)` | **パース受理**（意味解析で単一variantなら受理、複数なら反駁可能診断） | Rule N4(c) → `parse_match_pattern` (要件 3.1, 3.2) |
| `let 0 = x;` | 拒否: `patterns are not supported in let...` at `0 =` | **パース受理**（意味解析で反駁可能診断） | Rule N4(c) → `parse_match_pattern` (要件 3.1) |
| `let [x] = xs;` | 拒否: `patterns are not supported in let...` at `[x]` | **パース受理**（意味解析で配列型照合） | Rule N4(c) → `parse_match_pattern` (要件 1.3) |
| `let &x = e;` | 拒否: `patterns are not supported in let...` at `&x` | 拒否: `mut, ref, and reference patterns are not supported` at `&` | Rule N4(c) → `parse_match_pattern` (要件 5.2) |
| `let mut -1 = e;` | 拒否: `patterns are not supported in let...` at `-1` | 拒否: `patterns are not supported in let...` at `-1` | Rule N4: `mut` 消費後 `expect_binding_name` で拒否 (要件 5.2) |
| `let (a, true) = e;` | 拒否: `patterns are not supported in let...` at `true` | **パース受理**（意味解析で反駁可能診断） | Rule N4(c) → `parse_match_pattern` (要件 3.1) |
| `let (a, field.x) = e;` | 拒否: `patterns are not supported in let...` at `field.x` | 拒否: `constant patterns are not supported` at `.` | Rule N4(c) → `parse_path_pattern` |
| `let Left(x) = e;` | 拒否: `patterns are not supported in let...` at `Left(x)` | 拒否: `a variant pattern must be written as Type::Variant(...)` at `Left` | Rule N4(c) → `parse_named_pattern` |
| `let left \| right = e;` | 拒否: `patterns are not supported in let...` at `left \|` | **パース受理**（意味解析で候補間整合性検査） | Rule N4(c) → `parse_match_pattern` (要件 1.3, 3.4) |
| `fn f((a, b): (i32, i32)) {}` | 拒否: `patterns are not supported in function parameters` | **受理** (正常コンパイル) | 仮引数タプルパターンの解禁 (要件 2.1) |
| `fn f(E::V(x): E) {}` | 拒否: `patterns are not supported in function parameters` | **パース受理**（意味解析で単一variantなら受理、複数なら反駁可能診断） | 仮引数Enumパターンの解禁 (要件 2.1, 3.1, 3.2) |
| `fn f(a: i32, mut false: bool) {}` | 拒否: `patterns are not supported in function parameters` at `false` | 拒否: `patterns are not supported in function parameters` at `false` | 境界外 `mut` パターン拒否 (要件 5.2) |

### 2. ユニットテスト (`tests/let_patterns.rs`)
- **反駁不能性・診断テスト (要件3.1)**:
  - 整数リテラル: `let 1 = x;` → `refutable pattern in `let` binding: `0` is not covered`
  - 浮動小数リテラル: `let 3.14 = f;` → `refutable pattern in `let` binding: `NaN` is not covered`
  - 文字列リテラル: `let "hello" = s;` → `refutable pattern in `let` binding: `""` is not covered`
  - boolリテラル: `let true = b;` → `refutable pattern in `let` binding: `false` is not covered`
  - 複数variant Enum: `let Option::Some(x) = opt;` → witness `Option::None()`付き診断
  - 1-variant Enum (要件3.2): `struct Wrapper(i32); let Wrapper(x) = w;` が反駁不能として正常受理されることを検証。
- **汎用関数の静的検査 (要件2.3)**:
  - 型パラメータを含む位置に反駁可能パターンが書かれた場合、未インスタンス化の関数宣言時点で正しくエラーが報告され、インスタンス化時に重複報告されないことを検証。
- **所有権・Moveテスト (要件4.1, 4.2, 4.3)**:
  - move型を含む構造体やタプルの分解後、元の変数が使用不能になり、分解後の束縛変数が正常に移動できることを検証。

### 3. E2Eテストおよび警告検証 (`tests/let_patterns.rs`)
- **計算結果の検証**:
  - 多重入れ子タプル、構造体、配列、単一variant Enumを組み合わせた関数と `let` 宣言を実行し、Cバイナリが正しい終了コード（42等）を返すことを検証。
- **評価回数検証 (要件1.4)**:
  - 右辺に関数呼出（グローバルカウンタのインクリメント等）を置き、右辺式が厳密に1回だけ評価されることを確認。
- **未使用束縛変数と警告検証 (要件5.3)**:
  - パターンで束縛した変数の一部または全部を使用しないプログラムを出力し、E2Eテストスクリプト（`tests/e2e/run_e2e.ps1:180-186`）と同じ厳格な警告オプション（`-pedantic-errors -Werror=implicit-function-declaration -Werror=unused-function -Werror=parentheses`）および `-Werror=unused-variable` / `-Werror=unused-but-set-variable` でコンパイルが通ることを検証。

### 4. 互換性完全一致検証 (`tests/let_patterns/compat.ps1`)
- **目的**: 既存のプログラムに対して、本仕様の導入前後で生成されるCコードがバイト単位で100%一致することを機械的に証明する（要件1.6, 5.1）。
- **方式**:
  - `tests/match_patterns/compat.ps1` の検証フレームワークを踏襲。
  - `tests/let_patterns/compat/inventory.json` を配置し、埋め込みソース用ディレクトリ `tests/let_patterns/compat/embedded/` を用意。
  - ベースラインコミット `e1c82d5820a1d1ca29cded5e03bfa5079dca5258` から分離worktreeで旧コンパイラをビルド。
  - 現行コンパイラをビルドし、`tests/tuple_let_bindings.rs`、`tests/e2e/cases/*.cyt` などの既存全ケースについて生成Cコードを比較し、差分が0バイトであることをアサート。
- **ドキュメント検査**:
  - `tests/let_patterns/docs.py` を新設し、`docs/LANGUAGE_SPEC.md` 中のサンプルコードが実際にコンパイル・実行できることを検証（要件5.4）。

---

## Supporting References

- `requirements.md`（UTF-8 LF SHA-256: `27854e7d4dfd0162aec17bc0fab63f883d3bd4e84ba3919e4ab285ee3691c649`）
- `research.md`: 発見フェーズの調査ログ、設計代替案の評価、決定理由の詳細記録。
- `src/semantic/patterns/coverage.rs`: 網羅性検査および反例（witness）生成のアルゴリズム実装。
- `tests/match_patterns/compat.ps1`: バイト完全一致検証スクリプトの先行リファレンス実装。
