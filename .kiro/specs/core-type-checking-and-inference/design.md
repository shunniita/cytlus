# Technical Design: core-type-checking-and-inference

## Overview

本設計は Cyan コンパイラへ型の整合判定と型推論を導入する。すべての式に型を与え、型が一致しない
組み合わせを Cyan の段階で位置付きの診断にする。あわせて、暗黙変換の一律禁止の回避手段として
整数どうしの明示変換 `as` を導入し、暫定 pass `numeric_context` を撤去する。

先行仕様 `type-system-and-semantic-analysis` が作った意味解析パス（P1–P4）と検証済み入力境界
（`ValidatedProgram`）を土台とし、P4 の本体走査を「名前を検査する走査」から「型を計算する走査」へ
拡張する。新しいパスは追加しない。型検査が必要とする状態 — 束縛の型、関数シグネチャ、構造体
スキーマ、カスケード抑止 — はすべて P4 の走査に既に存在するためである（research.md 参照）。

### Goals

- requirements の 10 要件・101 受入基準を満たす（Traceability 参照）
- 式の型を requirements 共通規則（期待型の供給と伝播、診断の選択と抑止）のとおり決定する
- 既存 19 E2E fixture の受理と生成 C を文字単位で変えない（10.1）
- `numeric_context.rs` を物理削除し、emission の出所を型検査の結果へ置き換える

### Non-Goals

- 算術オーバーフロー・実行時ゼロ除算の実行時検査の C 生成（`c-target-fidelity`）
- 束縛の可変性・再代入の可否（`binding-mutability-and-assignment`。本設計は代入の型だけを見る）
- 浮動小数・`bool` が関わる明示変換、`wrapping_*` 系操作、cast 構文のジェネリクス化
- 関数の戻り値型推論、値としての `if` の実装（本設計は明示的な拒否のみ）

## Boundary Commitments

### This Spec Owns

- 式の型付け規則の実装：演算子の型規則、期待型の供給と伝播、保留リテラルの確定、
  診断の優先順位（requirements 共通規則の実行主体）
- 文レベルの型整合：宣言・実引数・戻り値・代入・条件式・構造体フィールド・配列要素
- 型注釈のない `let` の型推論（現行の「構造体リテラル以外は i32」規則の置き換え）
- 数値リテラルの型付けと、接尾辞の型としての解釈（字句が保持した接尾辞を型へ写す）
- `as` の構文（予約語・優先順位・AST ノード）と整数間変換の意味、その C 生成（検査付きヘルパ）
- 整数定数式の評価（値域判定・定数ゼロ除算・cast の定数判定に共有）
- 非 Unit 関数の全経路 return 解析
- 値としての `if` の拒否と、codegen に残る到達不能な出力経路の撤去
- `numeric_context.rs` の撤去と、emission 表の `SemanticModel` への移設
- 診断メッセージ用の型表示（構造体名の引き当てを含む）

### Out of Boundary

- 実行時の算術意味（オーバーフローの trap/wrap、動的ゼロ除算の trap、`MIN / -1`）→ `c-target-fidelity`
- freestanding 環境で cast の trap をどう停止させるかの機構 → Phase 3 の hosted/freestanding profile
- 値域内の浮動小数リテラルの丸め規則と `f32` の C 表現 → `c-target-fidelity`
- 可変性検査（代入先が mut か）→ `binding-mutability-and-assignment`
- 配列引数・配列戻り値の意味 → `array-parameter-semantics`（先行仕様の未対応診断を維持）
- 診断の表示形式・位置単位（`structured-error-reporting` の契約に載る。変更しない）
- 名前解決・宣言の一意性・構造体出力順（先行仕様の結果を消費するだけで再実装しない）

### Allowed Dependencies

- `diagnostic.rs` の `Span` / `Diagnostic`、`numeric.rs` の `IntegerMagnitude` と接尾辞型
- `types.rs` の `ResolvedType` / `StructId` / `StructSchema` / `IntWidth` / `FloatWidth`
- 先行仕様が確立した seam：`ScopeStack`（束縛の型）、`ResolvedGlobals`（シグネチャ・スキーマ）、
  `DeclarationTypes`（宣言位置の型表）、`ValidatedProgram` の accessor 契約
- 外部 crate を追加しない（steering `tech.md`）
- 依存方向は後述の Dependency Direction に従い、逆流を禁止する

### Revalidation Triggers

- `TypeResult` / `Expectation` の形、または期待型の伝播規則が変わる
- `SemanticModel` の公開 accessor（`resolved_type_at` / `emission_for` / struct 系）の鍵や型が変わる
- `as` の優先順位・結合・予約語の扱いが変わる（公開構文）
- 診断の優先順位（共通規則の 5 段）や既定型（i32 / f64）が変わる
- 整数リテラルの表現・受理が変わる場合、`numeric-literal-and-terminal-fidelity` の
  validation 16 ケース表を同じ oracle で再確認する（本設計の emission 移設自体がこの trigger を
  発火させるため、実装完了時に再確認を必須とする）

## Architecture

### Existing Architecture Analysis

現在のコンパイル経路は次のとおり（先行仕様の完了時点）。

- `lib.rs` は構文診断が無いとき `validate_program` を呼び、成功時だけ Codegen へ進む
- `validate_program` は `validate_numeric_contexts`（numeric_context.rs）と `analyze_semantics`
  （semantic.rs）を独立に実行し、`DiagnosticMerger` で合流させる
- `analyze_semantics` の P4 は `ExpressionOutcome { Resolved, Unresolved }` を返す走査で、
  式に型を付けない。型注釈のない `let` は `infer_unannotated_let`（構造体リテラル以外 i32）で決める
- codegen は `ValidatedProgram::emission_for(span)` で整数リテラルの出力形（`UINT64_C` 包み）を引く
- 接尾辞は `numeric.rs` の `strip_integer_suffix` が値から落とすだけで、型情報として残らない
- `if` は式位置で構文的に受理され、値位置に現れると codegen が `/* if (...) ... */` という
  コンパイルできない C を出す（現在は到達しにくいが到達可能）

維持すべき契約：**診断がある入力を Codegen へ渡さない**、**検証済み境界以外から Codegen を構築
できない**、**診断はソース出現順・5 行構成**。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    Source[Cyan source]
    Lexer[Lexer with suffix capture]
    Parser[Parser with as cast]
    Ast[AST with Cast node]

    subgraph Semantic
        Globals[P1toP3 globals resolve]
        Body[P4 typed body walk]
        Typing[typing rules]
        Returns[return path analysis]
        Emission[literal emission table]
    end

    Gate[ValidatedProgram]
    Codegen[CodeGenerator with cast helpers]

    Source --> Lexer --> Parser --> Ast --> Semantic
    Globals --> Body
    Body --> Typing
    Body --> Returns
    Typing --> Emission
    Semantic --> Gate --> Codegen
```

**Key decisions**

- 型検査は独立パスにせず P4 走査の拡張とする。`ExpressionOutcome` は `TypeResult` に完全に
  置き換え、2 系統の戻り値を残さない（research.md「型検査の挿入位置」）
- `numeric_context.rs` はパイプラインから消える。emission は typing がリテラル確定時に記録する
- `DiagnosticMerger` は供給源が semantic 1 つになるため撤去する（簡素化）

### Dependency Direction

```
diagnostic → numeric → token → types → ast → struct_graph → semantic → validated → codegen
```

各層は左側の層だけを import する。`numeric_context` は列から消える。特に次を禁止する。

- `token.rs` が `types.rs` を import すること（接尾辞型は `numeric.rs` に置く。token は types より前）
- `codegen.rs` が `semantic` を直接 import すること（gate の accessor 経由のみ。先行仕様と同じ）
- `semantic/typing.rs` が `codegen` を参照すること（emission は enum 値の記録までで、C の字面は
  codegen の責務）
- `types.rs` が `ast.rs` / `semantic` を import すること（先行仕様と同じ）

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|-------|------------------|-----------------|-------|
| Compiler implementation | Rust edition 2024、依存 crate ゼロ | 型付け・定数式評価・cast 構文 | 外部 crate 追加は禁止。定数式の値域は `i128` で表現 |
| Generated target | Standard C99 以上 | cast 検査ヘルパと `#include <stdlib.h>`（ともに使用時のみ）、`abort()` による trap | trap の oracle は終了コードの具体値を固定せず「0 以外」で判定する |
| Test oracle | 19 snapshot、gcc / clang E2E 各 19 + 追加 fixture | 既存出力の文字単位一致、cast の正常経路と trap 経路 | trap fixture は `// expect: trap`（終了コード 0 以外）で判定する。runner を拡張する |

## File Structure Plan

### Directory Structure

```
src/
├── numeric.rs           # 変更: IntegerSuffix / FloatSuffix、ParsedIntegerLiteral が接尾辞を保持
├── token.rs             # 変更: TokenType::As、Float payload へ接尾辞
├── types.rs             # 変更: IntegerEmission を移設、ResolvedType の判別ヘルパ
├── ast.rs               # 変更: Expression::Cast、FloatLiteral の接尾辞、Expression::span()
├── parser.rs            # 変更: Precedence::Cast と parse_cast、as の予約語化
├── struct_graph.rs      # 変更なし
├── semantic.rs          # 変更: 文レベル検査の型化、emission 表、submodule 登録
├── semantic/
│   ├── typing.rs        # 新規: TypeResult / Expectation、演算子規則、リテラル確定、
│   │                    #       cast 検査、整数定数式評価、型表示
│   └── returns.rs       # 新規: 全経路 return 解析
├── numeric_context.rs   # 削除（実経路から外した後に物理削除）
├── validated.rs         # 変更: numeric 依存と DiagnosticMerger の撤去
├── codegen.rs           # 変更: emission 出所の差し替え、cast ヘルパ生成、値 if 腕の削除
└── lib.rs               # 変更なし（validate_program の契約が不変）

examples/array_test.cyan           # 変更: ローカル配列だけの形へ書き換え（研究記録の決定どおり）
tests/e2e/cases/20_cast.cyan       # 新規: 範囲内 cast の E2E（snapshot にも同名で追加）
tests/e2e/cases/21_cast_trap.cyan  # 新規: 動的範囲外 cast の trap（成功経路は exit 0、trap で非 0）
tests/e2e/cases/22_cast_trap_no_return.cyan # 新規: 呼び出し元へ復帰しないことの trap fixture
tests/e2e/cases/23_cast_name_collision.cyan # 新規: ヘルパ名と衝突するユーザー関数の fixture
tests/e2e/run_e2e.ps1              # 変更: `// expect: trap` 注釈（終了コード 0 以外を要求）への対応
```

| Component | File | 責務 |
|-----------|------|------|
| SuffixCapture | `src/numeric.rs` / `src/token.rs` | 接尾辞を値から落とすだけでなく型情報として保持する |
| CastSyntax | `src/token.rs` / `src/parser.rs` / `src/ast.rs` | `as` の予約語化・優先順位・AST ノード |
| ExpressionSpan | `src/ast.rs` | 任意の式の全体 Span（診断位置の統一供給源） |
| ExpressionTyping | `src/semantic/typing.rs` | TypeResult / Expectation、演算子・リテラル・cast・添字・メンバ・値 if の型規則 |
| ConstExprEvaluator | `src/semantic/typing.rs` | 整数定数式の i128 評価（値域・定数 cast・定数ゼロ除算に共有） |
| FloatBoundaryCheck | `src/semantic/typing.rs` | 浮動小数リテラルの数学的な値と f32/f64 最大有限値の厳密比較 |
| TypeDisplay | `src/semantic/typing.rs` | 診断メッセージ用の型名描画（構造体名の引き当て込み） |
| StatementChecker | `src/semantic.rs` | let / return / 代入 / 条件式 / 式文の型整合と型推論 |
| ReturnPathAnalyzer | `src/semantic/returns.rs` | 非 Unit 関数の全経路 return 解析 |
| EmissionTable | `src/semantic.rs`（SemanticModel） | リテラル span → IntegerEmission の表と accessor |
| CastPlanTable | `src/semantic.rs`（SemanticModel） | cast 式 span → CastPlan（変換元・先）の表と、使用された整数変換組の集合 |
| GateSimplification | `src/validated.rs` | numeric 依存と merger の撤去、accessor 契約の維持 |
| CastEmitter | `src/codegen.rs` | 使用された (元, 先) 組だけの検査付きヘルパ生成（4 分類の比較表に従う） |
| HelperNamer | `src/codegen.rs` | ソース由来の全識別子と衝突しないヘルパ名の決定的な選択 |
| ValueIfRemoval | `src/codegen.rs` | 到達不能になった値 if の出力経路の物理削除 |

### Modified Files

- `src/numeric.rs` — `ParsedIntegerLiteral` に `suffix: Option<IntegerSuffix>` を追加。
  `IntegerSuffix` は `I8..U64, Isize, Usize` の列挙（字句として認識する綴りの集合。`Isize` /
  `Usize` を含めるのは、1 トークンとして読み切った上で型付けが R4.13–14 の診断を出すため）。
  `FloatSuffix { F32, F64 }` を追加。既知接尾辞の集合は引き続きこのファイルだけが持つ
- `src/token.rs` — `TokenType::As` を追加し `lookup_ident` に `"as"` を登録。
  `TokenType::Float` の payload を `{ value: f64, suffix: Option<FloatSuffix> }` へ変更
- `src/types.rs` — `IntegerEmission` を `numeric_context.rs` から移設。`ResolvedType` に
  `is_integer() / is_signed_integer() / is_numeric() / is_float()` の判別ヘルパを追加
- `src/ast.rs` — `Expression::Cast { token, operand: Box<Expression>, target: TypeSyntax }` を
  追加。`FloatLiteral` に `suffix: Option<FloatSuffix>`。`Expression::span() -> Span`
  （先頭トークンから末尾トークンまで）を追加し、任意の式を指す診断の位置供給源とする
- `src/parser.rs` — `Precedence::Cast` を `Product` と `Prefix` の間に挿入。
  `TokenType::As` を infix として登録し、右辺は `parse_type_syntax` を再利用（配列長 guard を共有）。
  予約語化により識別子位置の `as` は既存の「expected a ... name」系診断へ落ちる
- `src/semantic.rs` — P4 の文レベル検査を型化。`analyze_expression` 系を `typing` submodule の
  入口へ委譲。`SemanticModel` に emission 表とその accessor を追加。
  `infer_unannotated_let` は削除（実型推論へ置き換え）
- `src/validated.rs` — `ValidatedNumericProgram` への依存と `DiagnosticMerger` を撤去。
  `validate_program` の署名と既存 accessor は不変。cast 用の passthrough accessor
  （`cast_plan_at` / `integer_cast_pairs`）を追加する
- `src/codegen.rs` — `emission_for` の出所差し替え（呼び出し形は不変）。`Expression::Cast` の
  生成（ヘルパ呼び出し。変換元の型は gate の `cast_plan_at` から引き、型検査を再実装しない）。
  使用された変換組のヘルパと `#include <stdlib.h>` を、`integer_cast_pairs` が空でないときだけ
  出力（未使用なら生成 C は 1 バイトも変わらない）。値 if の `/* if */` 腕を削除
- `tests/e2e/run_e2e.ps1` — `// expect: trap` 注釈への対応を追加。期待値が `trap` の fixture は
  「終了コードが 0 以外」を合格条件にする（`abort()` の終了コードはプラットフォーム依存のため
  具体値を固定しない）
- codegen のヘルパ名は HelperNamer が prelude 出力前に決定する。プログラム中の識別子字面の
  走査を 1 回行う（型情報は使わない）

## System Flows

### 期待型の伝播と保留リテラルの確定

```mermaid
flowchart TB
    Stmt[statement level]
    Expect{expected type exists}
    Down[propagate expected into operands]
    Probe[probe both operands without defaults]
    OneKnown{exactly one side known and operator accepts it}
    Flow[propagate known type to pending side]
    Defaults[finalize pendings to i32 or f64]
    Rule[apply operator type rule]
    Finalize[finalize pending literals with range check and emission record]

    Stmt --> Expect
    Expect -- yes --> Down --> Finalize --> Rule
    Expect -- no --> Probe --> OneKnown
    OneKnown -- yes --> Flow --> Finalize
    OneKnown -- no --> Defaults --> Finalize
```

保留リテラル（Pending）は「確定待ちの接尾辞なし数値リテラルの Span 集合」を持ち上げる。
確定は 1 箇所（Finalize）に集約され、そこで型の割り当て・整数定数式の値域判定（符号込み）・
emission の記録を同時に行う。左右を独立に解決してから合流するため、走査順に依存しない
（requirements 共通規則の「左右のどちらを先に走査したかによって変えてはならない」を構造で保証）。

### コンパイル経路の変更

変更前: `parse → [numeric_context ∥ semantic] → merge → gate → codegen`
変更後: `parse → semantic（型検査込み） → gate → codegen`

構文診断があるときに `validate_program` を呼ばない gate は不変（10.7）。

## Requirements Traceability

| Requirement | Criteria | Summary | Components |
|-------------|----------|---------|------------|
| 1 | 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 1.10, 1.11, 1.12, 1.13, 1.14 | 演算子の型規則（算術・剰余・比較・論理・単項） | ExpressionTyping |
| 2 | 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9, 2.10 | 宣言・引数・戻り値・代入・条件・フィールドの型整合、値位置の Unit 拒否 | StatementChecker, ExpressionTyping |
| 3 | 3.1, 3.2, 3.3, 3.4, 3.5, 3.6 | 型注釈のない let の型推論 | StatementChecker, ExpressionTyping |
| 4 | 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.8, 4.9, 4.10, 4.11, 4.12, 4.13, 4.14, 4.15, 4.16, 4.17, 4.18, 4.19, 4.20, 4.21, 4.22, 4.23, 4.24 | 数値リテラルの型付け・接尾辞・値域・基数境界 | ExpressionTyping, ConstExprEvaluator, FloatBoundaryCheck, SuffixCapture |
| 5 | 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 5.7, 5.8, 5.9, 5.10, 5.11, 5.12, 5.13, 5.14, 5.15, 5.16, 5.17, 5.18, 5.19 | `as` の構文・意味・trap | CastSyntax, ExpressionTyping, ConstExprEvaluator, CastPlanTable, CastEmitter, HelperNamer |
| 6 | 6.1, 6.2, 6.3, 6.4, 6.5, 6.6, 6.7, 6.8 | 添字・メンバ・配列リテラルの型検査 | ExpressionTyping, StatementChecker |
| 7 | 7.1, 7.2 | 値としての `if` の拒否と出力経路の撤去 | ExpressionTyping, ValueIfRemoval |
| 8 | 8.1, 8.2, 8.3, 8.4 | 非 Unit 関数の全経路 return | ReturnPathAnalyzer |
| 9 | 9.1, 9.2, 9.3, 9.4 | 整数定数式によるゼロ除算・ゼロ剰余の拒否 | ConstExprEvaluator, ExpressionTyping |
| 10 | 10.1, 10.2, 10.3, 10.4, 10.5, 10.6, 10.7, 10.8, 10.9, 10.10 | 既存契約の維持・emission 規則・診断の選択と抑止 | EmissionTable, GateSimplification, ExpressionTyping, 全体 |

## Components and Interfaces

### 構文層

#### CastSyntax

| Field | Detail |
|-------|--------|
| Intent | `as` を予約語・専用優先順位・AST ノードとして構文へ組み込む |
| Requirements | 5.1, 5.2, 5.3, 5.4, 5.5, 5.6, 5.8 |

**Responsibilities & Constraints**

- `Precedence::Cast` は `Product` の直上・`Prefix` の直下。Pratt の機構だけで
  R5.3（二項・代入より強い）/ R5.4（単項が cast より強い）/ R5.8（後置が cast より強い）が成立する
  （research.md「`as` の構文統合」の全順序分析）
- `as` の右辺は式でなく型なので、infix ループの反復が自然に左結合（R5.5）を与える
- 右辺の型は `parse_type_syntax` を再利用する（R5.6）。配列長の上限 guard を含め、
  型注釈 4 位置と字句レベルで同一の受理になる
- 予約語化（R5.1）は `lookup_ident` への 1 行追加。宣言名の位置に `as` を書くと
  既存の「expected a ... name, found `as`」系の構文診断になる

**Contracts**: Service

```rust
// parser.rs 内部
enum Precedence { Lowest, Assign, LogicalOr, LogicalAnd, Equals, LessGreater,
                  Sum, Product, Cast, Prefix, Call }

// ast.rs
Expression::Cast {
    token: Token,              // `as` トークン
    operand: Box<Expression>,
    target: TypeSyntax,
}
```

- Postconditions: `a + b as i64` は `a + (b as i64)`、`-1 as u8` は `(-1) as u8`、
  `x as i64 as u8` は `(x as i64) as u8`、`f() as i32` / `p.x as i32` / `a[0] as i32` は
  後置形式が先に結合する（requirements R5 の解釈例と一致）

#### SuffixCapture

| Field | Detail |
|-------|--------|
| Intent | 字句が捨てていた接尾辞を型情報として AST まで運ぶ |
| Requirements | 4.10, 4.13, 4.14, 4.15, 4.16, 4.17, 4.18, 4.19, 4.20, 4.23, 4.24 |

**Responsibilities & Constraints**

- `numeric.rs` が接尾辞の綴り集合を単独で所有する現行方針を維持し、
  `ParsedIntegerLiteral` に `suffix: Option<IntegerSuffix>` を持たせる
- `IntegerSuffix` は `Isize` / `Usize` を含む。字句としては 1 トークンで読み切り、
  型付けの段で「Cyan の型名ではない」と診断する（R4.13–14。位置はリテラル全体）
- 浮動小数は `TokenType::Float { value, suffix: Option<FloatSuffix> }` へ拡張する。
  接尾辞型を `numeric.rs` に置くのは、`token.rs` が `types.rs` より前の層にあり
  `FloatWidth` を import できないため（Dependency Direction）
- 字句形と接尾辞の対応（R4.17–20、R4.23–24）は既存の字句挙動と一致しており、
  受理・拒否は変わらない。基数接頭辞の桁境界（R4.15–16）も現行のまま

**Contracts**: State

```rust
// numeric.rs
pub enum IntegerSuffix { I8, I16, I32, I64, U8, U16, U32, U64, Isize, Usize }
pub enum FloatSuffix { F32, F64 }

pub struct ParsedIntegerLiteral {
    pub radix: IntegerRadix,
    pub magnitude: IntegerMagnitude,
    pub suffix: Option<IntegerSuffix>,   // 追加
}
```

#### ExpressionSpan

| Field | Detail |
|-------|--------|
| Intent | 任意の式の全体 Span を返し、診断位置の供給源を 1 箇所にする |
| Requirements | 2.2, 2.3, 2.4, 2.6, 2.7, 5.19, 6.2, 6.3, 6.4（「〜の位置を示す診断」全般） |

**Responsibilities & Constraints**

- 先行仕様までの診断は識別子・トークンの Span だけで足りたが、本仕様は「初期値の位置」
  「実引数の位置」「オペランドの位置」「変換式全体の位置」のように任意の式を指す
- `Expression::span()` は先頭トークンの start から末尾トークンの end までを再帰的に合成する

**Contracts**: Service

```rust
// ast.rs
impl Expression {
    pub fn span(&self) -> Span;   // 部分式を含む式全体の範囲
}
```

- Invariants: `Cast` の span は operand の先頭から `target` の型構文の末尾まで（R5.19）。
  後置形式（呼び出し・添字・配列/構造体リテラル）とブロックで終わる式は、閉じトークンの
  位置を構文木へ保持して式全体を覆う。要素の Span から終端を算術で作ると空白や入れ子で崩れる

### 型付け層（semantic/typing.rs）

#### ExpressionTyping

| Field | Detail |
|-------|--------|
| Intent | 式の型を共通規則どおりに決定し、診断の優先順位を実行する唯一の場所 |
| Requirements | 1.1–1.14, 2.7, 2.8, 4.1–4.12, 4.21, 4.22, 5.7, 5.9, 5.10, 5.14, 5.16, 5.17, 6.1–6.8, 7.1, 7.2, 9.1, 9.2, 10.8, 10.9 |

**Responsibilities & Constraints**

- 入口は「式 + 期待型 → TypeResult」。`ExpressionOutcome` を完全に置き換える
- 保留リテラル（Pending）は接尾辞なし数値リテラルの Span 集合を運び、確定を 1 箇所へ遅延する
  （System Flows 参照）。確定時に型割り当て・値域判定・emission 記録を行う
- 演算子規則は R1 の受理領域そのまま：`+ - * /` 同一数値型、`%` 同一整数型、順序比較は数値、
  等価比較は数値または bool、論理は bool、単項 `-` は符号付き整数か浮動小数
- 期待型を供給しない位置（cast のオペランド、注釈なし let 初期値、式文）は `Expectation` の
  値として明示的に表現する
- 値位置の Unit 拒否（2.8）は値を消費する側の finalize に一括で置き、式文位置だけが Unit を許す
- 値としての `if`（7.1）は型付けで拒否する。構文で拒否すると 10.7 により型診断そのものが
  出せなくなるため、構文は受理のまま維持する
- 診断の優先順位（共通規則 5 段）は「各ノードで検査を段順に実行し、最初の診断で
  `Poisoned` を返す」ことで実装する。`Poisoned` を受け取った親は型不一致診断を足さない（10.8, 10.9）
- 代入式の型は `Unit` とする（requirements が値を与えていないため。値位置に書けば
  既存の Unit 拒否規則で自然に診断になる。research.md「代入式の型」）

**Contracts**: Service, State

```rust
// semantic/typing.rs（pub(crate)）
pub(crate) enum Expectation<'a> {
    Value(&'a ResolvedType),  // 期待型あり
    AnyValue,                 // 期待型なし（値は要る。Pending を返してよい）
    Statement,                // 式文位置（Unit を許す）
}

pub(crate) enum TypeResult {
    Known(ResolvedType),
    PendingInt { literals: Vec<Span> },    // 接尾辞なし整数リテラルだけから成る
    PendingFloat { literals: Vec<Span> },  // 接尾辞なし浮動小数リテラルだけから成る
    Poisoned,                              // 診断済み。親は派生診断を足さない
}

pub(crate) fn type_expression(
    expr: &Expression,
    expectation: Expectation,
    cx: &mut TypingContext,   // ScopeStack / ResolvedGlobals / DeclarationTypes /
                              // emission 表 / diagnostics への可変借用の束
) -> TypeResult;
```

- Preconditions: 名前解決（P1–P3）が完了している。構文診断は 0 件
- Postconditions: 戻りが `Known` のとき診断は追加されていない。`Poisoned` のとき
  ちょうど 1 件以上の診断が原因ノードに記録済み
- Invariants: 左右のオペランドを独立に解決してから合流する（走査順非依存）。
  同じリテラル Span への emission 記録はちょうど 1 回

#### ConstExprEvaluator

| Field | Detail |
|-------|--------|
| Intent | 整数定数式の値を 1 箇所で評価し、値域・定数 cast・定数ゼロ除算の判定に共有する |
| Requirements | 4.7, 4.8, 4.21, 5.10, 9.1, 9.2, 9.3, 9.4 |

**Responsibilities & Constraints**

- 対象は requirements 用語どおり「整数リテラル・括弧・単項 `-`」のみ。それ以外の形は
  値が定数に定まりそうでも評価しない（9.4。コンパイラの版による受理揺れを防ぐ）
- 値域は `i128`。`-(u64::MAX)` から `u64::MAX` までを損失なく表せる
- 符号込みの値域判定（4.7, 4.21）は「リテラルを含む最大の整数定数式」の値で行う。
  `-128i8` は式全体 `-128` の値で `i8` に収まると判定し、接尾辞単体の検査（4.12）より優先する
- 除算・剰余の右オペランドがこの評価で 0 に定まるとき診断する（9.1）。評価できない式は
  0 になり得ても拒否しない（9.2）。浮動小数は評価対象外（9.3）

**Contracts**: Service

```rust
pub(crate) fn eval_integer_const(expr: &Expression) -> Option<i128>;
```

#### FloatBoundaryCheck

| Field | Detail |
|-------|--------|
| Intent | 浮動小数リテラルの数学的な絶対値を、f32 / f64 の最大有限値と厳密に比較する |
| Requirements | 4.22 |

**Responsibilities & Constraints**

- **f64 の payload では判定できない**。実測により、数学的に `f64::MAX + 1` にあたる10進リテラルは
  `f64::MAX` と同じ有限値へ丸まり、`f32::MAX + 1` にあたるリテラルの f64 parse も
  `f32::MAX` ちょうどへ丸め戻る（research.md「浮動小数の数学的な値の判定」）。
  したがって権威情報は `Token.literal` の元字句とする
- 比較は10進桁列の厳密比較で行う。字句の正規化は次の手順で固定する（任意精度演算は不要）：
  1. `_` と接尾辞（`f32` / `f64`）を除く
  2. `e` / `E` で仮数部 M と指数部 X（符号付き・任意長の10進桁列）に分ける
  3. M を `.` で整数桁 I と小数桁 F に分け、桁列 D = I ++ F、小数点位置 point = len(I) とする
  4. **ゼロ仮数を最初に判定する**：D がすべて `0` なら値は厳密に 0 であり、指数が
     どれほど大きくても超えない（false）。`0e999999999` をここで確定させる
  5. D の前置ゼロを取り除き、有効桁列 S と基準指数 base = point − 除いた個数を得る
  6. **指数を正規化してから、桁数で飽和させる**：X を符号と絶対値桁列に分け、絶対値側の
     前置ゼロを除く（すべて除かれ空になれば指数 0）。生の桁数で判定すると、前置ゼロ付きの
     `1e+0000000000000000000000000000000000000001`（数学的には 10。現行の字句が受理し
     f64 でも 10.0 に parse される実在の入力）を「巨大な正指数」と誤認して拒否してしまう。
     正規化後の桁数が 18 を超えるなら値の方向は符号だけで決まる（正なら true、負なら
     false。正の側は実際には字句の `NumericLiteralOutOfRange` が先に拒否するが、契約として
     自立させる）。18 桁以下なら i64 として読み、N = base + X を計算する（base はソース長で
     抑えられるため加算は overflow しない）
  7. 境界の桁数 B（f64: 309、f32: 39）と比較する：N > B なら true、N < B なら false、
     N = B なら S と境界桁列を辞書式に比較し、前置が一致するときは S の残余桁に
     0 以外があれば true（厳密に等しい場合は false = 受理）
- 境界の桁列はプログラム内で生成する：`(2^53 − 1)` を 971 回、`(2^24 − 1)` を 104 回、
  10進桁ベクタ上で倍加する（数百桁 × 千回程度の自明な計算。外部 crate 不要）。
  生成結果が厳密値と一致することは検証済み
- 字句層との分担：f64 の parse が無限大になるリテラル（数学値が `MAX + ulp/2` 以上）は
  既存の字句診断 `NumericLiteralOutOfRange` が先に拒否する。本検査が受け持つのは
  parse が有限に丸まる隠れ帯（`(MAX, MAX + ulp/2)`）と、f32 が解決先の場合の全域である
- payload の `f64` 値は生成用にそのまま残す（値域内の丸め規則は `c-target-fidelity` の管轄）

**Contracts**: Service

```rust
pub(crate) fn float_literal_exceeds(literal_text: &str, target: FloatWidth) -> bool;
```

- Preconditions: `literal_text` は字句が受理した浮動小数リテラルの元字面
- Postconditions: 数学的な絶対値が対象幅の最大有限値を厳密に超えるときに限り true

#### TypeDisplay

| Field | Detail |
|-------|--------|
| Intent | 診断メッセージに書く型名を 1 箇所で描画する |
| Requirements | 1.4, 2.2 ほか型不一致診断全般の文面品質 |

- `ResolvedType` → `"i32"` / `"bool"` / `"[i32; 3]"` / 構造体名。構造体名は
  `ResolvedGlobals` のスキーマから引く。`Unknown` は診断文面に出さない
  （`Unknown` に至った時点で親診断は抑止されるため）

### 文検査層（semantic.rs）

#### StatementChecker

| Field | Detail |
|-------|--------|
| Intent | 文の形ごとに期待型を供給し、型整合と型推論を実行する |
| Requirements | 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.9, 2.10, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 6.6, 6.7, 6.8 |

**Responsibilities & Constraints**

- 注釈付き `let`：注釈の型を `Expectation::Value` として初期値へ供給（2.1, 2.2）。
  注釈が配列型なら配列リテラルの要素へ要素型を供給し、要素数を照合（6.6–6.8）
- 注釈なし `let`：`Expectation::AnyValue` で解決し、Pending は既定型で確定（3.1–3.6）。
  結果が `Unit` なら診断（3.5）。決まった型を `DeclarationTypes` と `ScopeStack` へ登録し、
  以降の参照はその型（3.6）。`infer_unannotated_let` はこの実装に置き換わり消える
- `return`：関数の戻り値型を供給（2.4）。Unit 関数の値付き return は診断（2.5）
- 代入：左辺を型付けし、その型を右辺へ供給（2.6）。左辺が `Poisoned` なら右辺は
  `AnyValue` で走査だけ行い、派生診断を足さない
- 条件式：`bool` を供給（2.9）
- 式文：`Expectation::Statement`（Unit 許容、2.10 の非拒否保証）
- 実引数：先行仕様の arity 検査に加え、対応する仮引数の型を各引数へ供給（2.3）

**Contracts**: Service（`analyze_statements` の拡張。署名は semantic 内部のため非公開のまま）

#### ReturnPathAnalyzer

| Field | Detail |
|-------|--------|
| Intent | 非 Unit 関数のすべての実行経路が値を返すことを検査する |
| Requirements | 8.1, 8.2, 8.3, 8.4 |

**Responsibilities & Constraints**

- 判定は保守的な構文規則のみ：ブロックは「`return` 文を含む」か「if と else の両分岐が
  値を返す if 文を含む」とき値を返す（8.3）。`while` は条件が定数でも経路に数えない
- 戻り値型が Unit の関数は対象外（8.4）。診断は関数名の位置（8.1）
- 型付けと独立した純粋な構文走査なので、`typing.rs` ではなく専用 submodule に置く

**Contracts**: Service

```rust
// semantic/returns.rs
pub(crate) fn function_always_returns(body: &BlockStatement) -> bool;
```

#### EmissionTable

| Field | Detail |
|-------|--------|
| Intent | リテラル span → 出力形の表を SemanticModel が所有し、numeric_context の役目を引き継ぐ |
| Requirements | 10.2, 10.3, 10.4 |

**Responsibilities & Constraints**

- 確定した整数リテラルごとに記録する：型が `u64` かつ値が `i64::MAX` を超えるとき
  `Uint64Constant`、それ以外は `LegacyDecimal`（10.2, 10.3）
- `IntegerEmission` は `types.rs` へ移設する（numeric_context 削除後の置き場所。
  semantic と codegen の両方から見える必要があり、依存方向上 types が唯一の共有点）
- `SemanticModel::emission_for(span)` は未登録 Span で panic する（既存の
  `resolved_type_at` と同じ不変条件の主張方法）

**Contracts**: State

```rust
// semantic.rs
impl SemanticModel {
    pub(crate) fn emission_for(&self, literal: Span) -> IntegerEmission;
}
```

#### CastPlanTable

| Field | Detail |
|-------|--------|
| Intent | cast の変換元・先の型を型検査の結果として記録し、codegen が型検査を再実装せずに済むようにする |
| Requirements | 5.9, 5.11, 5.14, 5.18 |

**Responsibilities & Constraints**

- `Expression::Cast` は変換先しか持たず、変換元（`f() as u8` の `f()` の型、
  `(a + b) as u8` の式の型）は型検査だけが知っている。記録しないと codegen が
  式の型付けをもう一度実装することになる
- 型検査が cast を受理した時点で、cast 式全体の Span（`Expression::span()`。R5.19 の
  診断位置と同じ鍵）に `CastPlan { source, target }` を記録する。両型は整数型に限る
  （それ以外は受理前に診断済み）
- 使用された `(source, target)` 組の集合は決定的な順序（型の全順序でソート・重複除去）で
  公開し、codegen のヘルパ出力順を入力の書き方に依存させない

**Contracts**: State

```rust
// semantic.rs
pub(crate) struct CastPlan {
    pub(crate) source: ResolvedType,   // 整数型に限る
    pub(crate) target: ResolvedType,   // 整数型に限る
}

impl SemanticModel {
    /// cast 式全体の Span を鍵に引く。未登録 Span では panic する（既存 accessor と同じ不変条件）
    pub(crate) fn cast_plan_at(&self, cast: Span) -> &CastPlan;
    /// 使用された変換組。決定的順序。空なら cast は 1 つも無い
    pub(crate) fn integer_cast_pairs(&self) -> &[CastPlan];
}
```

### 境界と生成層

#### GateSimplification（validated.rs）

| Field | Detail |
|-------|--------|
| Intent | 供給源が semantic 1 つになった gate から numeric 依存を撤去する |
| Requirements | 10.5, 10.6, 10.7, 10.10 |

**Responsibilities & Constraints**

- `validate_program(program) -> Result<ValidatedProgram, Vec<Diagnostic>>` の署名は不変。
  既存 accessor（`program` / `emission_for` / `resolved_type_at` / struct 系）も
  名前・型とも不変で、`lib.rs` は変更不要
- cast 用の passthrough accessor `cast_plan_at(span)` と `integer_cast_pairs()` を追加する。
  codegen が cast の変換元型とヘルパ集合を知る唯一の経路であり、`SemanticModel` を
  直接参照しない規則（Dependency Direction）を保ったまま情報を渡す
- `ValidatedNumericProgram` フィールドと `DiagnosticMerger` を撤去し、`program` への参照を
  直接保持する。診断のソース順は semantic が返す時点で保証済み（先行仕様のソート）
- 構築条件「診断 0 件のときだけ」は不変。公開 constructor を置かない封印も不変

#### CastEmitter（codegen.rs）

| Field | Detail |
|-------|--------|
| Intent | 整数間 cast を、範囲検査に成功した値だけ C の変換へ渡す形で生成する |
| Requirements | 5.9, 5.11, 5.12, 5.13, 5.14, 5.15, 5.18 |

**Responsibilities & Constraints**

- 変換式は (元の型, 先の型) の組ごとの静的ヘルパ関数の呼び出しとして生成する。
  変換元の型は gate の `cast_plan_at(cast 式の Span)` から引く。codegen は式の型付けを
  一切行わない（CastPlanTable 参照）。ヘルパの名前は HelperNamer が決めた表から引く
- ヘルパは引数で値を 1 回だけ受け取る。C の関数呼び出しは実引数をちょうど 1 回評価するため、
  **5.15 は言語仕様レベルで構造的に保証される**（実行時の評価回数を数える oracle は
  現在の Cyan では書けない — 可変な大域状態も出力手段も無い — ため、oracle は
  「生成 C にオペランド式がちょうど 1 回現れる」ことを主張する単体テストとする）
- ヘルパは範囲検査に失敗すると `abort()` を呼ぶ（後続の副作用なし・復帰なし・hosted で
  異常終了を観測可能。5.11–5.13）。成功時のみ C の cast を実行する（5.9。
  C の implementation-defined へ値を渡さない）
- `integer_cast_pairs()` が空でないときに限り、`#include <stdlib.h>`（`abort` の宣言。
  無いと E2E の `-Werror=implicit-function-declaration` が gcc / clang とも エラーにする）と
  ヘルパ群を prelude へ出力する。空のとき生成 C は従来と 1 バイトも変わらない
  （10.1 の保護）。ヘルパ集合は生成開始前に gate から得られる（AST を型のために
  再走査することはない。HelperNamer の識別子字面の走査は型と無関係）
- **範囲検査の比較は、C の usual arithmetic conversions を経由させない**。
  「変換先の MIN/MAX と比較」を素朴に生成すると符号混在で壊れる。実測により、
  `u64` の値 5 に対する `value < (i64)INT64_MIN` は `INT64_MIN` が `u64` へ変換されて
  `2^63` になり、正常な小さい値まで範囲外と判定される（research.md「符号混在比較の
  C 変換規則」）。比較は次の 4 分類の表から**必要なものだけ**を生成する。
  すべての比較は変換元の型 S どうしで行い、境界定数には `(S)` の明示 cast を付ける

| 分類 | 幅の関係 | 下限検査 | 上限検査 |
|------|----------|----------|----------|
| signed → signed | Wt ≥ Ws | なし | なし |
| signed → signed | Wt < Ws | `value < (S)Tmin` | `value > (S)Tmax` |
| unsigned → unsigned | Wt ≥ Ws | なし | なし |
| unsigned → unsigned | Wt < Ws | なし | `value > (S)Tmax` |
| signed → unsigned | Wt ≥ Ws | `value < (S)0` | なし |
| signed → unsigned | Wt < Ws | `value < (S)0` | `value > (S)Tmax` |
| unsigned → signed | Wt > Ws | なし | なし |
| unsigned → signed | Wt ≤ Ws | なし | `value > (S)Tmax` |

  （S = 変換元、T = 変換先、Ws / Wt はビット幅。Tmin / Tmax は T の最小・最大値）

  各行の境界定数が S で表現可能なことは行ごとに証明できる（例: unsigned→signed で
  Wt ≤ Ws のとき Tmax = 2^(Wt−1)−1 < 2^Ws−1）。したがって `(S)` cast は値を変えず、
  両オペランドが同じ型になるので変換は一切起きない。unsigned 変換元に下限検査が
  生成されないことが、上記の実測した誤判定を構造的に排除する。必要な定数の最大は
  `9223372036854775807` で、すべて C の10進定数として直接書ける
- 検査が両方「なし」の分類（拡大方向）もヘルパ自体は生成する（本体は変換のみ。
  生成形を 1 つに保ち、5.15 の構造的保証を全 cast で一様にする）。この選択により
  範囲検査の有無は分類表だけが決める（5.14, 5.18。ビルド profile・C 処理系・
  最適化設定に依存する要素は無い）
- 整数定数式から範囲内と判定済みの cast も同じヘルパ経路で生成してよい（検査は恒真になる。
  出力の単純さより一貫性を優先する）
- **完了範囲の明示**: 現在のコンパイラが生成できる C は hosted 前提のみ（prelude は常に
  `<stdio.h>` を含む）。したがって 5.11–5.12 の環境非依存な意味は、現在生成し得る
  すべての環境で `abort()` により満たされる。freestanding profile が導入されるとき
  （roadmap Phase 3）、停止機構の差し替えだけが同 profile の作業になる

**Contracts**: Service（codegen 内部 private。生成される C の形が外部契約）

```c
/* 生成例: u64 → i64 が使用された場合のみ出力される。
   unsigned 変換元に下限検査は生成されない */
static inline i64 cyan_cast_u64_to_i64(u64 value) {
    if (value > (u64)9223372036854775807) { abort(); }
    return (i64)value;
}
```

#### HelperNamer（codegen.rs）

| Field | Detail |
|-------|--------|
| Intent | cast ヘルパの C 識別子を、ソース由来の全識別子と衝突しない形で決定的に選ぶ |
| Requirements | 5.9, 5.11, 5.18 |

**Responsibilities & Constraints**

- `cyan_cast_i32_to_u8` のような基本名は**通常の Cyan 識別子として書ける**。ユーザーが
  同名の関数を定義すれば C で再定義になり、同名の仮引数・ローカル変数はヘルパ呼び出しを
  shadow して「整数を関数として呼ぶ」不正な C になる。固定名は使えない
- prelude 出力より前に、C の ordinary identifier namespace へ出る名前の集合を作る：
  プログラム中に現れる**全識別子の字面**（関数名・仮引数・ローカル・構造体名を含む
  保守的な上位集合）と、prelude の固定 typedef 名。フィールド名のように ordinary
  namespace に入らない名前まで含む過剰さは、無害かつ決定的なので許容する
- 変換組ごとに基本名 `cyan_cast_<src>_to_<dst>` から始め、集合と衝突するあいだ `_` を
  末尾へ付す。決定した名前は集合へ加える（ヘルパどうしの衝突も防ぐ）。
  入力ソースだけから決まるため、同じ入力からは常に同じ名前が出る
- 名前表は 1 箇所で作り、ヘルパ定義の出力と各 cast 式の呼び出し生成が同じ表を引く

**Contracts**: Service（codegen 内部 private）

```rust
// codegen.rs 内部
fn helper_names(pairs: &[CastPlan], program: &Program) -> HelperNameTable;
```

- Postconditions: 返る名前はどの入力識別子とも prelude 固定名とも互いとも重複しない。
  同じ入力に対して常に同じ表を返す

#### ValueIfRemoval（codegen.rs）

- 型検査が値位置の `if` を拒否する（7.1）ため、codegen の `/* if (...) ... */` を出力する
  腕は到達不能になる。型検査の合流が実経路で確認された後、この腕を物理削除する（7.2 の
  「コンパイルできない C の出力経路を撤去する」）。削除は `unreachable!` への置き換えとし、
  gate の不変条件（診断ゼロの入力しか来ない）を実行時に主張する

## Data Models

### Domain Model

- **TypeResult** — 式の型付け結果。`Known` / `PendingInt` / `PendingFloat` / `Poisoned` の
  4 値。Pending が保持する Span 集合は「まだ型が確定していない接尾辞なし数値リテラル」の
  位置で、確定時にまとめて `DeclarationTypes`（リテラル型）と emission 表へ書かれる
- **Expectation** — 期待型の供給。requirements 共通規則の「供給する位置」を `Value`、
  「供給しない位置」を `AnyValue`、式文だけを `Statement` として型で区別する
- **ConstValue (i128)** — 整数定数式の評価値。`u64::MAX` の符号反転まで損失なく表現
- **IntegerSuffix / FloatSuffix** — 字句が読み切った接尾辞の綴り。型付けが Cyan の型へ
  写像し、`Isize` / `Usize` は写像先が無いので診断になる
- **EmissionTable** — `Vec<(Span, IntegerEmission)>`。SemanticModel の非公開フィールド
- **CastPlan** — cast 式ごとの変換元・先（整数型に限る）。鍵は cast 式全体の Span。
  codegen へは gate の accessor 経由でのみ渡る
- **浮動小数リテラルの権威情報** — 数学的な値の比較（4.22）は `Token.literal` の元字面が
  権威。payload の `f64` は丸め済みの生成用の値であり、境界判定には使わない
- **HelperNameTable** — 変換組 → 衝突回避済みヘルパ名。codegen 内部でヘルパ定義と
  呼び出し生成が共有する

### 診断優先順位の実行モデル

requirements 共通規則の 5 段は、各構文要素での検査実行順として実装する。

| 段 | 検査 | 実行位置 |
|----|------|----------|
| 1 | 接尾辞形式（isize/usize、字句形との不整合）、未対応の変換元・先、演算子が受理しない型領域 | リテラル確定・cast 検査・演算子規則の冒頭 |
| 2 | 接尾辞型・変換先の値域、整数定数式のゼロ除算 | ConstExprEvaluator の結果判定 |
| 3 | 接尾辞なしリテラルの値域 | Pending 確定時 |
| 4 | 直接比較する型どうしの不一致（左右、接尾辞と期待型） | 演算子規則・リテラル確定 |
| 5 | 受け手との型不一致（初期値・引数・戻り値・右辺） | StatementChecker |

各段で診断を出したら `Poisoned` を返して下段と親の検査を打ち切る。異なる子要素の独立した
原因はそれぞれ主診断になり、ソース位置順は最終ソート（先行仕様の機構）が保証する。

## Error Handling

### Error Strategy

すべて既存の `Diagnostic`（メッセージ + Span）に載せる。新しいエラー表現は導入しない。
型不一致の文面は「expected `T1`, found `T2`」の形を基本family とし、型名は TypeDisplay が
描画する。診断の位置は requirements が基準ごとに定めた位置（オペランド / 演算子 / 初期値 /
変換式全体など）を `Expression::span()` で供給する。

### Error Categories and Responses

- **型の不一致**（1.x, 2.x, 4.11, 6.7）— expected/found 形。位置は不一致が起きた式
- **型領域の違反**（1.3, 1.5, 1.9, 1.10, 1.12, 1.14, 6.2, 6.3, 6.4）— 「この演算子/操作は
  T を受理しない」形。位置は違反したオペランド
- **値域の違反**（4.8, 4.12, 4.22, 5.10）— 値と型を文面に含める。接尾辞なしは
  「型注釈が必要」の形（4.8）
- **未対応**（5.16, 7.1）— 対象機能を指す語 + unsupported（7.2。先行仕様の R5.5 と同じ形式）
- **経路の欠落**（8.1）— 関数名の位置に「値を返さない経路がある」形

### Monitoring

コンパイラのため実行時監視は無い。診断の 5 行構成・ソース順・stdout 空・非ゼロ終了
（10.5, 10.6）は既存の CLI 契約に載り、tests/cli.rs が oracle になる。

## Testing Strategy

### Unit Tests（semantic/typing, semantic/returns, parser, numeric）

- **演算子の型規則マトリクス**（1.1–1.14）：受理される型 × 演算子、拒否される型 × 演算子。
  特に `f64 % f64` / `struct == struct` / `bool < bool` / `-u32` の拒否と診断位置
- **リテラル型付けマトリクス**（4.1–4.24）：期待型あり/なし × 整数/浮動小数 × 接尾辞
  あり/なし × 基数。`-128i8`、`let x: i8 = -128`、`0b1f32` 拒否、`42usize` 拒否、
  `0xFFf32` が整数 `0xFFF32` のままであること
- **浮動小数の境界**（4.22）：境界値は**浮動小数の字句**として書く。309 桁・39 桁の
  数字列単体は整数トークンになり、R4.22 の実経路を通らないため oracle にならない。
  f64 は 309 桁展開に `.0` を付けた形と仮数+指数形（`1.7976931…e308`）の両方で
  「ちょうどが受理・+1 が拒否」を固定する。f32 は
  `340282346638528859811704183484516925440.0` が受理され `…441.0` が拒否されること、
  および `3.40282346638528859811704183484516925440e38` の指数形。
  正規化の縁も固定する：`0e999999999` と `0.0e309` の受理（ゼロ仮数）、
  `1e-99999999999999999999` の受理（巨大負指数。桁数で飽和し整数 overflow しない）、
  **指数の前置ゼロ**として `1e0000000000000000000`（指数 0 → 値 1）と
  `1e+0000000000000000001`（数学的には 10）と `1e-0000000000000000001`（0.1）の受理、
  ゼロ埋め指数で書いた境界値 `3.40282346638528859811704183484516925440e+000038` の
  受理とその +1 版の拒否、仮数の前置ゼロ `0003.4e38`、underscore 入り、接尾辞付きの各形。
  境界桁列の生成（倍加）自体の単体テストを含む
- **期待型伝播の対称性**（共通規則）：`1 + 2u64` と `1u64 + 2` が同じ結果、
  `1 + (2 + 3u64)` の全リテラルが u64、期待型なし `1 + 2` が i32
- **診断の優先順位**（10.9）：`1.0f32 % 2i32` が剰余の型領域を、`let x: i16 = 300i8` が
  値域を主診断にし、いずれも 1 件
- **カスケード抑止**（10.8）：`missing_a + missing_b` は名前解決 2 件のみ、親の型不一致なし
- **cast**（5.x）：優先順位の解釈例 6 形、定数範囲外の診断、`as` 予約語化の拒否位置、
  cast オペランドへ期待型が伝播しないこと（`-1 as u8` が範囲外 cast になる）
- **cast ヘルパの生成形**（5.9, 5.14, 5.18）：4 分類 × 幅の関係ごとに、分類表どおりの
  比較だけが生成されること。特に unsigned 変換元へ下限検査が生成されないこと
  （`u64 → i64` のヘルパに `INT64_MIN` が現れない）。拡大方向のヘルパが検査なしの
  本体になること
- **ヘルパ名の衝突回避**：ユーザーが `cyan_cast_i32_to_u8` という関数・仮引数・ローカルを
  定義した入力で、ヘルパ名が決定的に改名され（`_` 付加）、定義と呼び出しが同じ名前を
  使うこと。関数名の衝突は fixture（snapshot / E2E）、仮引数・ローカルは単体テストで固定する
- **全経路 return**（8.x）：if-else 両分岐 return / 片分岐のみ / while 内 return /
  Unit 関数の非対象
- **定数ゼロ除算**（9.x）：`a / 0` 拒否、`a / n` 非拒否、`a / (0)` と `a / -0` の扱い、
  `1.0 / 0.0` 非対象

### Integration Tests（tests/diagnostics.rs, tests/cli.rs）

- 型診断の 5 行構成・ソース出現順・stdout 空・非ゼロ終了（10.5, 10.6）
- 構文誤り時に型診断が足されないこと（10.7）
- 独立した複数の型誤りが 1 回の実行で全部出ること（10.10）

### Emission / 互換性（R10 全般）

- **emission 規則の単体テスト**（10.2, 10.3）：u64 型の wide リテラルが `UINT64_C`、
  境界 `i64::MAX` ちょうどが素の 10 進
- **numeric spec 16 ケース表の再実行**（10.4、Revalidation Trigger）：
  `numeric-literal-and-terminal-fidelity/validation-2026-08-20.md` の表を実バイナリで再確認
- **19 snapshot / E2E 文字単位不変**（10.1）：既存 runner をそのまま oracle にする。
  cast 非使用時に prelude が 1 バイトも変わらないことは snapshot 全件一致が証明する

### E2E（追加分）

- `20_cast.cyan`：範囲内の整数 cast を snapshot / E2E 両 corpus へ追加。4 分類それぞれの
  境界ちょうど（`u64 → i64` の `INT64_MAX`、縮小の `Tmin` / `Tmax`、`signed → unsigned` の 0）と、
  **小さい正常値の `u64 → i64`**（素朴な下限比較なら誤って trap する回帰ケース。
  research.md の実測）を含み、決定的な終了コードを返す
- `23_cast_name_collision.cyan`：`cyan_cast_i32_to_u8` という名前のユーザー関数と実際の
  `i32 → u8` cast が共存する fixture。改名されたヘルパで正しくコンパイル・実行できることを
  snapshot / E2E 両 corpus で固定する
- **trap 経路の実行時 oracle**：`run_e2e.ps1` を拡張し、`// expect: trap` 注釈の fixture は
  「終了コードが 0 以外」を合格条件にする。`abort()` の終了コードは Linux（134）と
  Windows（3）で異なるため具体値は固定しないが、trap fixture は**成功経路が exit 0 になる**
  形で書く。これにより 1 つの判定で「trap が発火した」（0 以外）と「cast より後の文へ
  到達していない」（sentinel の 0 で終了していない）の両方が示せる（5.11, 5.13）
  - `21_cast_trap.cyan`：main 内の動的範囲外 cast。`u64 → i64` で `INT64_MAX + 1` を渡す
    （符号混在比較の実測した危険分類そのもの）。cast の後に `return 0;`
  - `22_cast_trap_no_return.cyan`：範囲外 cast（別分類: `i32 → u8` に −1）を含む関数を
    main が呼び、戻り値が返れば exit 0 になる形。trap が呼び出し元へ復帰しないこと
    （5.12）を示す
- gcc / clang の両方で trap fixture を実行する（既存 runner の両 lane に乗る）

## Migration Strategy

1. **接尾辞の受理変更** — `42usize` / `42isize` / `0xFFusize` は現在「接尾辞を無視した値」で
   通るが、本設計後は R4.13–14 の診断になる。corpus に該当は無い
2. **wide リテラルの受理拡大** — `return` / 実引数 / フィールドなどの u64 文脈で
   `i64::MAX` 超のリテラルが受理されるようになる（現在は unsupported wide context で拒否）。
   R4.1 の意図した帰結。既存 corpus の wide リテラルは直接 let 注釈のみで影響なし
3. **既存単体テストの fixture 移行** — 型が検査されなかった時代の型不整合な fixture
   （`return 0` for 構造体戻り値など）を型整合な形へ移行する専用タスクを置く。
   移行は診断の期待値を弱めない（検査対象の性質を保ったまま型だけ揃える）
4. **numeric_context の撤去順序** — (a) typing が emission 表を作る → (b) gate の出所を
   差し替え、全 oracle 緑 → (c) `numeric_context.rs` とその統合テストを物理削除。
   旧経路を先に消さない（先行仕様の一時経路パターンと同じ）
5. **examples/array_test.cyan** — ローカル配列だけの形へ書き換える（research.md の決定）
6. **診断文言の移動** — 「unsupported wide integer context」系の文言は numeric_context と
   ともに消え、値域・型注釈系の診断（4.8）が引き継ぐ。対応する統合テストは
   モジュール削除と同じ変更単位で置き換える
