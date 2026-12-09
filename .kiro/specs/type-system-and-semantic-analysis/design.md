# Technical Design

## Overview

**Purpose**: 本機能は、型注釈を4つの位置で同じ規則として読み、名前とシグネチャを解決する意味解析
フェーズを、Cyanコンパイラへ導入する。誤りをCコンパイラの行番号ではなくCyanソースの位置で受け取れる
ようにする。

**Users**: Cyanを書く開発者は、未定義の名前・引数個数の不一致・構造体リテラルの不整合を、位置付きの
診断として受け取る。コンパイラ実装者は、配列引数・Option/Result・境界チェック・ジェネリクスが前提と
する型の内部表現を得る。

**Impact**: 現在の `Lexer → Parser → numeric_context → CodeGenerator` という4段構成へ、意味解析パスを
加えて5段にする。ASTの型注釈を `String` から `TypeSyntax` へ置き換え、`codegen.rs` が `"[i32; 3]"` を
文字列として再パースしている経路を、解決済み型からC宣言子を組み立てる1つの関数へ置き換える。

### Goals

- 型注釈を受理する規則を、変数宣言・パラメータ・構造体フィールド・戻り値の4位置で一致させる
- 名前・シグネチャ・構造体フィールドの解決を意味解析として実装し、位置付き診断で拒否する
- 解決できない入力がCodegenへ到達しない封じられた入力境界を維持する
- 既存19 fixtureの生成Cを文字単位で維持する

### Non-Goals

- 型の整合判定と型推論。型注釈の無い `let` は現行Codegenのフォールバックを移すだけに留める
- `numeric_context` の撤去。本仕様は型構文比較へ適応させるだけで、撤去は後続specが行う
- 値としてのif式のサポート、およびその拒否
- 束縛の可変性、`let mut`、再代入の可否
- 固定長配列引数の意味とCでのポインタ変換。本仕様は未対応診断で拒否するに留める
- Cの予約語との衝突、`f32` リテラルのC表現

## Boundary Commitments

### This Spec Owns

- 型注釈の構文表現 `TypeSyntax` と、解決済み型 `ResolvedType` の定義
- 4位置が共有する再帰的な型構文の入口
- 名前解決（スコープ、shadowing、初期化前使用、型名と値名の衝突）
- 宣言の一意性（構造体・関数・仮引数・フィールド）と呼び出しの引数個数
- 構造体の値依存グラフ、循環検出、Cへの安定した出力順
- 解決済み型と名前からC宣言子を組み立てる規則
- semanticとnumericの診断を集約し、Codegen可能な入力を封じるgate

### Out of Boundary

- 型の整合判定、型推論、値としてのif式の拒否 → `core-type-checking-and-inference`
- 非Unit関数のreturn欠落と全経路解析 → `core-type-checking-and-inference`
- 束縛の可変性と `const` 出力 → `binding-mutability-and-assignment`
- 固定長配列引数の意味とポインタ変換 → `array-parameter-semantics`
- Cの予約語との衝突、`f32` リテラルのC表現、prelude の `typedef void Unit;` 削除 → `c-target-fidelity`
- `numeric_context` の撤去。本仕様は型構文比較へ適応させるのみ
- 診断の値表現・位置情報・表示・回復。`structured-error-reporting` が提供済み

### Allowed Dependencies

- `src/diagnostic.rs` の `Span`、`Diagnostic`、`CompileFailure`、5行render
- `src/numeric.rs` の `IntegerMagnitude`（配列長の保持に使う）
- `src/numeric_context.rs` の `ValidatedNumericProgram`、`IntegerEmission`
- `src/token.rs` の `Token`、`TokenType`
- 外部crateを追加しない（steering `tech.md`）
- 依存方向は後述の Dependency Direction に従い、逆流を禁止する

### Revalidation Triggers

- `TypeSyntax` または `ResolvedType` の形が変わる
- `SemanticModel` が公開するside tableのkeyが変わる（現在は宣言のIdentifier Span）
- `ValidatedProgram` の構築条件、またはCodegenが受け取る入力の形が変わる
- 診断の連結順、ソートkey、カスケード抑止の規則が変わる
- 型注釈の表現変更は `numeric-literal-and-terminal-fidelity` のRevalidation Triggerに該当する。
  同specの受入基準を同じoracleで再確認する

## Architecture

### Existing Architecture Analysis

現在の `compile()` は次の順で処理し、意味解析パスを持たない。

- 字句・構文診断が1件でもあれば `span.start` で安定ソートして `CompileFailure` を返す
- `validate_numeric_contexts` が整数リテラルの出力文脈だけを検証する
- `CodeGenerator::new` は `ValidatedNumericProgram` しか受け取らない

維持すべき既存の契約は2つある。**診断がある入力をCodegenへ渡さない**ことと、**検証済みview以外から
Codegenを構築できない**ことである。`ValidatedNumericProgram` はfieldを非公開にし、`program()` と
`emission_for(span)` だけを公開してこれを実現している。`emission_for` は未解決Spanでpanicし、
検証済みviewの不変条件を実行時に主張する。

型注釈は4位置で `String` / `Option<String>` として保持され、型の構造と型字句のSpanが失われる。
型文字列の再パースは `codegen.rs` の `let` 1箇所だけで、残る3位置は型文字列をCへ直結している。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    Source[Cyan source]
    Lexer[Lexer]
    Parser[Parser with shared type entry]
    Ast[AST with TypeSyntax]

    subgraph Validation
        Semantic[Semantic Analyzer]
        Numeric[Numeric Context Validator]
    end

    Merger[Diagnostic Merger]
    Gate[ValidatedProgram sealed gate]
    Codegen[Code Generator with C declarator]
    Cfile[C source]
    Diags[CompileFailure]

    Source --> Lexer --> Parser --> Ast
    Ast --> Semantic
    Ast --> Numeric
    Semantic --> Merger
    Numeric --> Merger
    Merger --> Diags
    Semantic --> Gate
    Numeric --> Gate
    Gate --> Codegen --> Cfile
```

**Architecture Integration**:

- **Selected pattern**: 検証済みviewによる封じられた入力境界（sealed gate）。既存の
  `ValidatedNumericProgram` が確立したパターンを、semanticを含めた `ValidatedProgram` へ広げる。
- **Domain boundaries**: 型の表現（`types.rs`）、意味の解決（`semantic.rs`、`struct_graph.rs`）、
  Codegen可能性の保証（`validated.rs`）、C表記（`codegen.rs`）を分ける。
- **Existing patterns preserved**: Span-keyedのside table、非公開fieldとaccessorだけの検証済みview、
  `span.start` の安定ソート、診断があればCodegenを実行しないgate。
- **New components rationale**: 型構文と解決済み型は4位置とCodegenが共有するため独立させる。
  構造体グラフは入力と出力が閉じた自己完結のアルゴリズムなので、単体検証できる単位として分ける。
- **Steering compliance**: 外部crateを追加しない。生成Cの可読性を維持する。Cの未定義動作へ
  依存しない。ジェネリクスの単相化を見越し、型を構造として保持する。

**Key decision**: semanticとnumericは**並列で独立に実行する**。直列にすると先行段が診断を出した
時点で後段の独立診断が失われ、6.8に反する。両者は互いのモデルを参照しない。

### Dependency Direction

```
diagnostic → numeric → token → types → ast → numeric_context → struct_graph → semantic → validated → codegen
```

各層は左側の層だけをimportする。上位方向のimportは違反として扱う。特に次を禁止する。

- `numeric_context.rs` が `semantic.rs` をimportすること（並列実行の前提を壊す）
- `codegen.rs` が `semantic.rs` を直接importすること（gateを迂回する）
- `types.rs` が `semantic.rs` をimportすること（型表現が解決結果へ依存する）
- `types.rs` が `ast.rs` をimportすること。`ast.rs` が `TypeSyntax` を保持するため依存は
  `types → ast` の一方向であり、逆流させると循環する
- `struct_graph.rs` が `semantic.rs` をimportすること。`semantic.rs` が `struct_graph` を
  呼ぶため、`StructSchema` は `types.rs` に置いて双方から見えるようにする
- `codegen.rs` が `semantic.rs` をimportすること。Codegenが必要とするものは
  `ValidatedProgram` のaccessor経由でのみ渡す

この順序は現行の `use crate::` と一致する。`diagnostic.rs` と `numeric.rs` はcrate内依存を
持たない基底層で、`token.rs` が両方へ依存する（`Span` と `ParsedIntegerLiteral`）。
`numeric.rs`（`IntegerMagnitude`）と `numeric_context.rs`（検証pass）は別層である。
`types.rs` の `ArrayLengthSyntax` が `IntegerMagnitude` を、`TypeSyntax` が `Span` を保持するため、
`types.rs` は両基底層より後に来る。`numeric_context.rs` は `ast.rs` を消費する検証passなので
さらに後ろに来る。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|-------|------------------|-----------------|-------|
| Compiler implementation | Rust edition 2024、依存crateゼロ | 型表現、意味解析、C宣言子生成 | 外部crate追加は禁止 |
| Generated target | Standard C99以上 | 構造体定義順、配列宣言子、`void` 戻り値 | 複合リテラルと指示付き初期化子を使用 |
| Test oracle | 19 snapshot、gcc / clang E2E 各19 | 正常系の文字単位一致と実行結果 | E2Eは `-std=c11` |

## File Structure Plan

### Directory Structure

```
src/
├── types.rs           # 新規: TypeSyntax, ResolvedType, StructSchema, ResolvedStructField
├── struct_graph.rs    # 新規: StructGraph
├── semantic.rs        # 新規: GlobalCollector, TypeResolver, ScopeStack, BodyAnalyzer, SemanticModel
├── validated.rs       # 新規: ValidatedProgram, DiagnosticMerger
├── ast.rs             # 変更: 型注釈4箇所を String から TypeSyntax へ
├── parser.rs          # 変更: TypeSyntaxParser を追加
├── numeric_context.rs # 変更: NumericContextAdapter
├── codegen.rs         # 変更: CDeclaratorBuilder を追加し、入力を ValidatedProgram へ
└── lib.rs             # 変更: parse から validate_program、codegen への接続
```

| Component | File | 責務 |
|-----------|------|------|
| TypeSyntax, ResolvedType, StructSchema, ResolvedStructField | `src/types.rs` | 書かれた型、解決済みの型、構造体スキーマ。AST非依存の純粋なデータ表現 |
| TypeSyntaxParser | `src/parser.rs` | 4位置が共有する再帰型構文入口 |
| GlobalCollector | `src/semantic.rs` | global宣言の収集と一意性検査 |
| TypeResolver | `src/semantic.rs` | TypeSyntax から ResolvedType への解決 |
| ScopeStack | `src/semantic.rs` | 束縛の登録・解決・可視性、local宣言名の検査 |
| BodyAnalyzer | `src/semantic.rs` | 関数本体の走査と検査 |
| SemanticModel | `src/semantic.rs` | 解決結果のside table |
| StructGraph | `src/struct_graph.rs` | 値依存の循環検出と安定出力順 |
| ValidatedProgram | `src/validated.rs` | Codegen可能性を封じるgate |
| CDeclaratorBuilder | `src/codegen.rs` | 解決済み型と名前からC宣言子。private helper |
| DiagnosticMerger | `src/validated.rs` | 両validatorの診断集約。`validate_program` の内部段 |
| NumericContextAdapter | `src/numeric_context.rs` | 型文字列比較を型構文比較へ適応 |

`semantic.rs` が5つのcomponentを持つのは、いずれも同じpass列の内部段であり、境界を跨いで
公開されるのは `SemanticModel` だけだからである。`StructGraph` を分けるのは、入力と出力が
閉じた自己完結のアルゴリズムであり、単体で検証・実装できるためである。
`CDeclaratorBuilder` を独立moduleにしないのは、消費者が `codegen.rs` の4箇所しか無く、
間接層を増やす理由が現時点で無いためである。
`StructSchema` を `semantic.rs` ではなく `types.rs` に置くのは、`struct_graph.rs` と
`semantic.rs` の両方から見える必要があり、`semantic.rs` に置くと
`semantic → struct_graph → semantic` の循環になるためである。

### Modified Files

- `src/ast.rs` — `StructField.field_type`、`Parameter.param_type`、`FunctionDef.return_type`、
  `Statement::Let.value_type` を `TypeSyntax` / `Option<TypeSyntax>` へ変更する。戻り値型は
  省略を表現するため `Option<TypeSyntax>` にし、パーサが文字列 `"void"` を入れる現行実装を除去する。
- `src/parser.rs` — `parse_type_syntax` を追加し、`expect_type_token` を使う4箇所を差し替える。
  入れ子配列とパラメータ位置の配列型を構文として受理する。型として解釈できない字句はここで診断する。
- `src/numeric_context.rs` — `value_type.as_deref() == Some("u64")` を
  `TypeSyntax::Named { name: "u64" }` の照合へ置き換える。判定内容と受理・拒否は変えない。
- `src/codegen.rs` — 入力を `ValidatedProgram` へ変更する。型文字列の連結と `let` の文字列分割を
  除去し、private helper `c_declarator` へ集約する。構造体を `SemanticModel` の出力順で出す。
- `src/lib.rs` — 構文診断が無い場合に `validate_program` を呼び、成功時だけCodegenへ進む。
  両validatorの実行と診断の集約は `validated.rs` が持つため、`lib.rs` は段の接続だけを担う。

## System Flows

### コンパイル経路と診断ゲート

```mermaid
flowchart TB
    Parse[Parse]
    HasSyntax{構文診断あり}
    RunBoth[Semantic と Numeric を両方実行]
    Merge[numeric 診断を先に連結し span.start で安定ソート]
    HasAny{診断あり}
    Build[ValidatedProgram を構築]
    Emit[C を出力]
    Fail[CompileFailure]

    Parse --> HasSyntax
    HasSyntax -- はい --> Fail
    HasSyntax -- いいえ --> RunBoth
    RunBoth --> Merge --> HasAny
    HasAny -- はい --> Fail
    HasAny -- いいえ --> Build --> Emit
```

構文診断がある場合に意味解析を実行しないのは6.7の要求である。構文が通った後に両validatorを実行し、
片方の診断を理由に他方を省略しないのが6.8の要求である。numericを先に連結してから安定ソートすることで、
同位置に複数診断がある既存入力の順序を保つ。

### 意味解析のpass構成

```mermaid
flowchart LR
    P1[Pass1 RawGlobalIndex]
    P2[Pass2 ResolvedGlobals]
    P3[Pass3 StructGraph]
    P4[Pass4 body走査]
    Model[SemanticModel]

    P1 --> P2 --> P3 --> P4 --> Model
```

前方参照を許すため、global宣言をすべて収集してからbodyを解析する。各passが受け渡す値を分けて、
型解決の循環を断つ。

| Pass | 入力 | 出力 | 型の状態 |
|------|------|------|---------|
| P1 | `Program` | `RawGlobalIndex` | 構造体名と関数名は確定。field型とsignatureは `TypeSyntax` のまま |
| P2 | `RawGlobalIndex` | `ResolvedGlobals` | field型とsignatureを `ResolvedType` へ解決 |
| P3 | `ResolvedGlobals` | 出力順または循環診断 | 変化なし |
| P4 | `ResolvedGlobals` | `SemanticModel` | 宣言位置の型を追加 |

semantic全体の入口は次の1つである。

```rust
pub fn analyze_semantics(program: &Program) -> Result<SemanticModel, Vec<Diagnostic>>;
```

**pass継続規則**: P1からP4は途中で短絡しない。あるpassが診断を出しても後続passを実行する。
`SemanticModel` を確定するのは、P4までの診断が合計0件のときだけである。診断が1件でもあれば
`Err` を返し、モデルは構築しない。

短絡しないのは、P2の未知field型とP4の未定義変数のような独立した誤りを同時に報告するためである。
一方で、解決に失敗した型は `Unknown` として後続passへ流れるので、各passは `Unknown` を
「検査できない」印として扱い、派生診断を出さない。具体的には次のとおり。

| pass | `Unknown` に出会ったときの扱い |
|------|------------------------------|
| P3 | 要素型が `Unknown` の依存辺を張らない。含有関係が判定できない以上、循環も出力順も主張しない |
| P4 | `Unknown` を受け手とする検査（member access、arity、field照合）を行わず、診断も出さない |

この規則により、P3の事前条件は「すべてのfield型が解決済み」ではなく「すべてのfield型が
`ResolvedType` に評価済みで、`Unknown` を含みうる」になる。

P2が構造体のfield型と関数signatureを**同時に**解決する。どちらも解決に必要なのは
P1が作る**構造体名表だけ**であり、解決済みのfield型やsignatureは要らない。P1が解決済み
signatureを持つ設計にすると、signatureの解決がP1自身を必要として循環する。

### 束縛の可視化と初期化前使用

```mermaid
stateDiagram-v2
    [*] --> Initializing: 名前をscopeへ登録
    Initializing --> Initialized: initializer解析成功
    Initializing --> Invalid: initializer解析失敗
    Initializing --> Invalid: 自身の名前を参照
```

`let` の宣言名はinitializerを解析する**前**にscopeへ登録する。initializer内でその名前を参照した場合、
外側の同名束縛へfallbackせず初期化前使用の診断を出す。Cは宣言子の時点で新しい束縛のscopeが始まる
ため、外側へ解決する規則にするとCyanと生成Cの意味が食い違う。`Invalid` になった束縛は
`ResolvedType::Unknown` を持ち、以降の派生診断を抑止する。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|-------------|---------|------------|------------|-------|
| 1.1 | 4位置で同じ型名集合 | TypeSyntaxParser, TypeResolver | `parse_type_syntax` | pass構成 |
| 1.2, 1.3, 1.4 | 配列型のC宣言と要素型・次元順の保持 | CDeclaratorBuilder | `c_declarator` | — |
| 1.5, 1.6 | 明示 `Unit` と戻り値省略を同じ型として解釈 | TypeResolver | `resolve_return_type` | pass構成 |
| 1.7 | 値位置の `Unit` を拒否 | TypeResolver | `resolve_type` | — |
| 1.8 | 宣言名の `Unit` を予約 | GlobalCollector, ScopeStack | `collect_globals`, `declare_binding` | pass構成 |
| 1.9 | `void` は型名でない | TypeResolver | `resolve_type` | — |
| 1.10 | 型として解釈できない字句 | TypeSyntaxParser | `parse_type_syntax` | — |
| 1.11, 1.12 | 配列長0と要素型 `Unit` を拒否 | TypeResolver | `resolve_type` | — |
| 1.13 | `Unit` 戻り値は常にCの `void` | CDeclaratorBuilder, SemanticModel | `c_declarator` | — |
| 2.1, 2.2 | 未定義の変数名と関数名 | BodyAnalyzer | `resolve_name` | 束縛の可視化 |
| 2.3 | 関数の前方呼び出しを許可 | GlobalCollector | `collect_globals` | pass構成 |
| 2.4 | 初期化前使用 | BodyAnalyzer, ScopeStack | `declare_binding` | 束縛の可視化 |
| 2.5, 2.10 | 宣言前参照とスコープ脱出後の参照 | BodyAnalyzer, ScopeStack | `resolve_name` | 束縛の可視化 |
| 2.6 | 仮引数の参照を許可 | BodyAnalyzer | `enter_function_scope` | — |
| 2.7, 2.8 | 同一スコープ再宣言と仮引数との衝突 | ScopeStack | `declare_binding` | — |
| 2.9 | 内側スコープのshadowing | ScopeStack | `resolve_name` | 束縛の可視化 |
| 2.11 | 型名と値名の衝突 | GlobalCollector, ScopeStack | `collect_globals`, `declare_binding` | pass構成 |
| 3.1 | 未定義構造体のリテラル | BodyAnalyzer | `check_struct_literal` | — |
| 3.2 | 型注釈の未定義構造体 | TypeResolver | `resolve_type` | — |
| 3.3 | 構造体の前方参照を許可 | GlobalCollector | `collect_globals` | pass構成 |
| 3.4 | 値としての再帰的構造体 | StructGraph | `detect_cycles` | pass構成 |
| 3.5 | フィールド名の重複宣言 | GlobalCollector | `collect_globals` | — |
| 3.6, 3.7, 3.8 | リテラルの未知・欠落・重複フィールド | BodyAnalyzer | `check_struct_literal` | — |
| 3.9 | 確定型への未知メンバアクセス | BodyAnalyzer | `check_member_access` | — |
| 3.10 | 構造体の重複定義 | GlobalCollector | `collect_globals` | — |
| 3.11 | 完全なリテラルは従来と同じ複合リテラル | CodeGenerator | `generate_expression` | — |
| 3.12 | 含まれる側を先に出力、同順位はソース順 | StructGraph, SemanticModel | `emission_order` | pass構成 |
| 4.1, 4.2 | 呼び出しの引数個数 | BodyAnalyzer | `check_call_arity` | — |
| 4.3, 4.4 | 関数と仮引数の重複宣言 | GlobalCollector | `collect_globals` | — |
| 5.1, 5.2 | 配列パラメータと配列戻り値の未対応診断 | GlobalCollector | `collect_globals` | pass構成 |
| 5.3, 5.4 | 型注釈の無い宣言の扱い | BodyAnalyzer | `infer_let_type` | — |
| 5.5 | 未対応診断の文面規約 | 全guard | `unsupported_diagnostic` | — |
| 6.1 | 既存E2E入力の文字単位一致 | ValidatedProgram, CodeGenerator | `c_declarator` | コンパイル経路 |
| 6.2 | 整数リテラルの受理・拒否を維持。配列長の上限guardは共有のまま新経路も通す | NumericContextAdapter, TypeSyntaxParser | `validate_numeric_contexts`, `parse_type_syntax` | コンパイル経路 |
| 6.3, 6.4 | CLI出力契約と5行構成・ソース順 | DiagnosticMerger | `merge_diagnostics` | コンパイル経路 |
| 6.5 | 未知フィールドと欠落を両方報告 | BodyAnalyzer | `check_struct_literal` | — |
| 6.6 | カスケード抑止 | BodyAnalyzer, ResolvedType | `ResolvedType::Unknown` | 束縛の可視化 |
| 6.7 | 構文誤り時は意味診断を出さない | compile pipeline | `compile` | コンパイル経路 |
| 6.8 | 両validatorの独立診断を両方報告 | DiagnosticMerger | `merge_diagnostics` | コンパイル経路 |

## Components and Interfaces

| Component | Domain/Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|-----------|--------------|--------|--------------|------------------|-----------|
| TypeSyntax | types | 書かれた型注釈をSpan付きの木で保持 | 1.1, 1.10 | Span (P0) | State |
| ResolvedType | types | 解決済みの型を再帰enumで表現 | 1.5, 1.6, 6.6 | StructId (P0) | State |
| TypeSyntaxParser | parser | 4位置が共有する再帰型構文入口 | 1.1, 1.10 | TypeSyntax (P0) | Service |
| GlobalCollector | semantic | global宣言の収集と一意性検査 | 1.8, 2.3, 2.11, 3.3, 3.5, 3.10, 4.3, 4.4, 5.1, 5.2 | TypeSyntax (P0) | Service |
| ScopeStack | semantic | 束縛の登録・解決・可視性、local宣言名の検査 | 1.8, 2.4, 2.5, 2.7–2.11 | ResolvedGlobals (P0) | State |
| TypeResolver | semantic | TypeSyntax を ResolvedType へ解決 | 1.5, 1.6, 1.7, 1.9, 1.11, 1.12, 3.2 | GlobalCollector (P0) | Service |
| StructGraph | struct_graph | 値依存の循環検出と安定出力順 | 3.4, 3.12 | ResolvedType (P0) | Service |
| BodyAnalyzer | semantic | 関数本体の走査と検査 | 2.1, 2.2, 2.6, 3.1, 3.6–3.9, 4.1, 4.2, 5.3, 5.4, 6.5, 6.6 | ScopeStack (P0), TypeResolver (P0) | Service |
| SemanticModel | semantic | 解決結果のside table | 1.13, 3.12 | ResolvedType (P0) | State |
| ValidatedProgram | validated | 両validatorを実行しCodegen可能性を封じるgate | 6.1, 6.3, 6.7 | SemanticModel (P0), ValidatedNumericProgram (P0) | Service, State |
| CDeclaratorBuilder | codegen | 解決済み型と名前からC宣言子 | 1.2, 1.3, 1.4, 1.13 | ResolvedType (P0) | Service |
| DiagnosticMerger | validated | 両validatorの診断を集約 | 6.4, 6.8 | Diagnostic (P0) | Service |
| NumericContextAdapter | numeric_context | 型文字列比較を型構文比較へ適応 | 6.2 | TypeSyntax (P0) | Service |

### types

#### TypeSyntax / ResolvedType

| Field | Detail |
|-------|--------|
| Intent | 書かれた型と解決済みの型を、別々の値として表す |
| Requirements | 1.1, 1.5, 1.6, 1.10, 6.6 |

**Responsibilities & Constraints**

- `TypeSyntax` は診断に必要なSpanを保持する。意味の解釈を持たない
- `ResolvedType` は意味だけを持ち、Spanを持たない
- `ResolvedType::Unknown` は解決失敗を表すpoisonであり、派生診断の抑止に使う
- 両者は `semantic.rs` へ依存しない

**Contracts**: State

##### State Management

```rust
pub enum TypeSyntax {
    Named { name: String, span: Span },
    Array { element: Box<TypeSyntax>, length: ArrayLengthSyntax, span: Span },
}

pub struct ArrayLengthSyntax {
    pub magnitude: IntegerMagnitude,
    pub span: Span,
}
// magnitude は 0..=i64::MAX。上限はParserが弾く。0はTypeResolverが弾く

pub enum ResolvedType {
    Unit,
    Bool,
    Int { width: IntWidth, signed: bool },
    Float(FloatWidth),
    Struct(StructId),
    Array { element: Box<ResolvedType>, length: u64 },
    Unknown,
}

pub enum IntWidth { W8, W16, W32, W64 }
pub enum FloatWidth { F32, F64 }
pub struct StructId(pub usize);

/// 解決済みの構造体フィールド。`ast::Identifier` を持たない。
pub struct ResolvedStructField {
    pub name: String,
    pub name_span: Span,
    pub ty: ResolvedType,
}

pub struct StructSchema {
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<ResolvedStructField>,
}
```

`StructSchema` が `ast::Identifier` ではなく `ResolvedStructField` を持つのは、依存方向を
守るためである。`Identifier` は `ast.rs` の型であり、`ast.rs` は `TypeSyntax` のために
`types.rs` へ依存する。`types.rs` が `Identifier` を持つと `types → ast → types` の循環になる。
`Identifier` から `ResolvedStructField` への変換はP2が行う。名前の位置診断に必要な情報は
`name_span` として引き継ぐので、診断の質は落ちない。

- Invariants: `ArrayLengthSyntax.magnitude` は `0..=i64::MAX`。`ResolvedType::Array.length` は
  `1..=i64::MAX`。`Unknown` は診断が既に1件報告済みの位置にだけ現れる

配列長の検査は段階ごとに所有者を1つに定める。同じ値を2箇所で弾かない。

| 段階 | 値域 | 拒否するもの | 診断 |
|------|------|------------|------|
| Parser (`parse_type_syntax`) | `0..=i64::MAX` を通す | `i64::MAX` 超過 | 字面全体のSpanで `NumericLiteralOutOfRange` を1件 |
| TypeResolver | `1..=i64::MAX` を通す | `0` | 要素数0の配列は宣言できない旨（1.11） |
| `ResolvedType::Array` | `1..=i64::MAX` | — | 不変条件として保持 |

配列長は値だけを保持し、書かれた基数は保持しない。現在は配列長だけが型**文字列**をそのままCへ
流す経路にあるため `let a: [i32; 0x03]` が `i32 a[0x03]` を生むが、式の整数リテラルは既に
`IntegerEmission` が10進へ正規化しており `0x2A` は `42` になる。本仕様では配列長も10進へ正規化し、
両者の表記を揃える。値は変わらないので `numeric-literal-and-terminal-fidelity` R2.4 には抵触しない。
基数を残すには `ResolvedType` へ表記情報を持ち込むことになり、「解決済みの型は意味だけを持つ」
という区分に反するため採らない。19 fixtureに基数接頭辞付きの配列長は無く、この変更を捉える
oracleが無いので、5.2の受入条件で直接確認する。

上限をParserが持つのは、現行 `Parser::expect_peek_integer` がそこで弾いており、テストが
字面全体のSpanと診断1件を固定しているためである。`parse_type_syntax` はその呼び出し元を
置き換えるので、同じ範囲oracleを引き継がないと `[i32; 9223372036854775808]` が現在の拒否から
受理へ変わり6.2に反する。**入れ子のすべての次元へ適用する**。現行は `let` の1次元だけが
この経路に到達するが、本仕様で4位置と入れ子が表現可能になるため対象が広がる。

0をTypeResolverが持つのは、`[i32; 0]` が現在は受理される（0はlegacy範囲に収まる）ため、
拒否が本仕様の新しい規則だからである。したがって `TypeSyntax` は0を表現できる必要があり、
不変条件を `1..` から始めてはならない。

`i64::MAX` は言語上の恒久的な制限ではない。target依存の真の上限（`size_t` とオブジェクト
サイズの表現可能性）は `c-target-fidelity` が扱う。

**Implementation Notes**

- Integration: 再帰enumを選び、arenaと `TypeId` は導入しない。型引数の置換を木の書き換えとして
  表現できるため、単相化前提のsteering制約を満たす。消費者が1つしか無い間接層は増やさない
- Risks: 深い入れ子で `Box` の割り当てが増えるが、型注釈の深さは実用上小さい

### parser

#### TypeSyntaxParser

| Field | Detail |
|-------|--------|
| Intent | 4つの型注釈位置が共有する再帰的な構文入口 |
| Requirements | 1.1, 1.10 |

**Responsibilities & Constraints**

- 型名と固定長配列型、およびその入れ子を構文として受理する
- 配列パラメータと配列戻り値も**構文としては受理する**。未対応の判断は意味解析が持つ
- 型として解釈できない字句をこの層で診断する
- 配列長の上限（`i64::MAX`）をこの層で検査する。現行 `expect_peek_integer` のlegacy境界を
  引き継ぐもので、字面全体のSpanで診断1件を出す
- 型の意味（未知の構造体名か、`Unit` が置ける位置か）は判定しない

**Dependencies**

- Outbound: TypeSyntax — 構文木の構築 (P0)

**Contracts**: Service

##### Service Interface

```rust
fn parse_type_syntax(&mut self, what: &str) -> PResult<TypeSyntax>;
```

- Preconditions: `peek_token` が型の開始位置にある
- Postconditions: 成功時は型字面の最後のトークンが `cur_token` になり、Spanが型字面全体を覆う。
  失敗時は診断を1件報告済み
- Invariants: 4つの呼び出し位置すべてが同じ関数を使う

`cur_token` ではなく `peek_token` から読むのは、置き換え対象の `expect_type_token` が同じ契約を
持つためである。契約を揃えておくと、4つの呼び出し位置は呼び方を変えずに差し替えられる。
`what` は診断文面へ入れる「何を期待したか」であり、これも既存ヘルパと同じ形にしてある。

配列長の範囲境界は `expect_peek_integer` を再利用する。境界を新経路へ複製せず1箇所に保つため、
再帰する各次元が同じヘルパを通る。

**Implementation Notes**

- Integration: `expect_type_token` を使う4箇所を置き換える。戻り値型の省略は
  `Option<TypeSyntax>` の `None` で表し、文字列 `"void"` を入れる現行実装を除去する
- Validation: 既存のエラー回復（`ParseAbort`、`synchronize`）に載せ、字句チャネルが記録済みの
  位置に構文エラーを重ねない契約を維持する
- Risks: 配列型を受理できる位置が増えるため、従来パースエラーだった入力が意味診断へ移る。
  対象は配列パラメータと配列戻り値に限られ、いずれも5.1と5.2が明示診断で拒否する

### semantic

#### GlobalCollector

| Field | Detail |
|-------|--------|
| Intent | global宣言を収集し、一意性と予約名を検査する |
| Requirements | 1.8, 2.3, 2.11, 3.3, 3.5, 3.10, 4.3, 4.4, 5.1, 5.2 |

**Responsibilities & Constraints**

- 構造体名表と関数signature表を、body解析より前に完成させる。これが前方参照を許す根拠になる
- 構造体・関数・仮引数・フィールドの重複を検査する
- `Unit` を宣言名に使う入力を拒否する。生成Cが常に `typedef void Unit;` を出すため、
  値側で `Unit` を許すとCのordinary identifier namespaceでtypedef名と衝突する
- 構造体名と同名の関数・仮引数・変数の宣言を拒否する。理由は同じ
- パラメータ型と戻り値型が配列型として解釈できる場合、未対応診断で拒否する

**Dependencies**

- Inbound: SemanticAnalyzer — pass1として呼ばれる (P0)
- Outbound: TypeSyntax — 型注釈の形の判定 (P0)

**Contracts**: Service

##### Service Interface

```rust
fn collect_globals(program: &Program, sink: &mut DiagnosticSink) -> RawGlobalIndex;

pub struct RawGlobalIndex {
    struct_names: Vec<(String, StructId)>,
    struct_name_spans: Vec<Span>,
    struct_fields: Vec<Vec<(Identifier, TypeSyntax)>>,
    function_names: Vec<(String, FunctionId)>,
    raw_signatures: Vec<RawSignature>,
}

pub struct RawSignature {
    params: Vec<(Identifier, TypeSyntax)>,
    return_type: Option<TypeSyntax>,
}
```

- Preconditions: 構文診断が0件である
- Postconditions: 重複、予約名、globalな型名と値名の衝突、配列パラメータと配列戻り値の
  未対応診断をすべて報告済み。表は診断があっても部分的に構築される
- Invariants: 同名の構造体・関数は表に1件だけ入る。2件目以降は診断のうえ捨てる。
  型はいずれも `TypeSyntax` のままで、このpassでは解決しない

#### TypeResolver

| Field | Detail |
|-------|--------|
| Intent | `TypeSyntax` を `ResolvedType` へ解決する |
| Requirements | 1.5, 1.6, 1.7, 1.9, 1.11, 1.12, 3.2 |

**Responsibilities & Constraints**

- 位置ごとに許される型を判定する。`Unit` は戻り値型だけに置ける
- `void` はCyanの型名ではないとして拒否する
- 配列長0を拒否する。入れ子のすべての次元へ適用する。`i64::MAX` 超過はParserが既に弾いており、
  ここでは重ねて検査しない
- 入れ子のいずれかの段の要素型が `Unit` である配列を拒否する
- 未定義の構造体名を拒否する
- 解決に失敗した位置は `ResolvedType::Unknown` を返し、診断は1件だけ出す

**Dependencies**

- Inbound: GlobalCollector — 構造体名表 (P0)

**Contracts**: Service

##### Service Interface

```rust
fn resolve_globals(raw: &RawGlobalIndex, sink: &mut DiagnosticSink) -> ResolvedGlobals;

fn resolve_type(syntax: &TypeSyntax, position: TypePosition, names: &StructNameTable,
                sink: &mut DiagnosticSink) -> ResolvedType;

fn resolve_return_type(syntax: Option<&TypeSyntax>, names: &StructNameTable,
                       sink: &mut DiagnosticSink) -> ResolvedType;

pub struct ResolvedGlobals {
    structs: Vec<StructSchema>,
    struct_names: StructNameTable,
    function_names: Vec<(String, FunctionId)>,
    signatures: Vec<FunctionSignature>,
}

impl ResolvedGlobals {
    fn signature_of(&self, name: &str) -> Option<&FunctionSignature>;
}

pub enum TypePosition { LetAnnotation, Parameter, StructField, ReturnType, ArrayElement }
```

`function_names` を解決後も引き継ぐのは、P4の呼び出し検査が名前しか持たないためである。
名前から `FunctionId` へ、そこから同じ添字のシグネチャへ辿れないと引数個数を照合できず、
前方呼び出しは解決できたのに arity だけ検査できない状態になる。

`struct_name_spans` を生の索引が持つのは、解決済みスキーマが名前の位置診断に使う位置を、
構造体定義を見ている収集passでしか採れないためである。

- Preconditions: `RawGlobalIndex` の構造体**名**表が完成している。field型とsignatureは
  未解決でよい。解決に必要なのは名前だけである
- Postconditions: 戻り値が `Unknown` のとき、対応する診断が1件報告済み
- Invariants: `resolve_return_type(None)` は `ResolvedType::Unit` を返す。1.5と1.6が同じ型へ
  正規化されることをここで保証する

#### ScopeStack / BodyAnalyzer

| Field | Detail |
|-------|--------|
| Intent | 関数本体を走査し、名前・引数個数・構造体リテラル・メンバアクセスを検査する |
| Requirements | 2.1, 2.2, 2.4–2.10, 3.1, 3.6–3.9, 4.1, 4.2, 5.3, 5.4, 6.5, 6.6 |

**Responsibilities & Constraints**

- 仮引数と関数直下ブロックを同一スコープとして扱う
- local変数の宣言名について、`Unit` の予約と構造体名との衝突を検査する。関数名と仮引数名は
  `GlobalCollector` が担い、local変数名だけがここに残る
- 内側ブロックのshadowingを許し、参照を最も内側の宣言へ解決する
- `let` の宣言名をinitializer解析の前に `Initializing` として登録する
- `Initializing` の束縛への参照は初期化前使用として診断し、外側へfallbackしない
- 型注釈の無い `let` は、初期値が構造体リテラルならその構造体型、それ以外は `i32` とする。
  これは現行Codegenのフォールバックの移設であり、一般の型推論ではない
- メンバアクセスの検査は、型注釈または構造体リテラルの初期値から型が決まる場合に限る
- 解決できない名前は診断を1件だけ出し、`Unknown` を伝播して派生診断を抑止する。
  同じ構造体リテラルに残る欠落フィールドのような独立した誤りは抑止しない

**Dependencies**

- Inbound: SemanticAnalyzer — pass4として呼ばれる (P0)
- Outbound: TypeResolver — 型注釈の解決 (P0)、ResolvedGlobals — signatureとstruct schemaの参照 (P0)

**Contracts**: Service, State

##### Service Interface

```rust
fn declare_binding(&mut self, name: &Identifier, globals: &ResolvedGlobals,
                   sink: &mut DiagnosticSink) -> BindingId;
fn complete_binding(&mut self, id: BindingId, ty: ResolvedType);
fn resolve_name(&self, name: &Identifier, sink: &mut DiagnosticSink) -> ResolvedType;

enum BindingState { Initializing, Initialized(ResolvedType), Invalid }
```

- Preconditions: `declare_binding` は同一スコープの重複を検査してから登録する
- `declare_binding` は次も検査する。local変数名は `GlobalCollector` からは観測できないため、
  1.8と2.11のlocal側はここが担う
  - 名前が `Unit` である（1.8）
  - 名前が定義済みの構造体名と衝突する（2.11）
- Postconditions: `resolve_name` が `Unknown` を返すとき、診断が1件報告済み
- Invariants: `Initializing` 状態の束縛は `resolve_name` から見えるが、必ず診断になる

##### State Management

- State model: スコープのスタック。各スコープは名前から `BindingState` への表を持つ
- Concurrency strategy: 単一スレッド。並行性なし

#### SemanticModel

| Field | Detail |
|-------|--------|
| Intent | Codegenが必要とする解決結果だけを公開する |
| Requirements | 1.13, 3.12 |

**Responsibilities & Constraints**

- 宣言のIdentifier Spanをkeyに、解決済み型を引ける
- 構造体の出力順を保持する。ASTの `program.structs` は並べ替えない
- 式単位の型表を持たない。Codegenが要るのは宣言位置の型と出力順だけである

**Contracts**: State

##### State Management

```rust
pub struct SemanticModel {
    structs: Vec<StructSchema>,
    struct_emission_order: Vec<StructId>,
    declaration_types: Vec<(Span, ResolvedType)>,
}

impl SemanticModel {
    pub fn resolved_type_at(&self, declaration: Span) -> &ResolvedType;
    pub fn struct_emission_order(&self) -> &[StructId];
    pub fn struct_schema(&self, id: StructId) -> &StructSchema;
}
```

- Invariants: `resolved_type_at` は未登録Spanでpanicする。`ValidatedProgram` を経由する限り
  すべての宣言が登録済みである。既存の `emission_for` と同じ不変条件の主張方法を採る
- Persistence: なし。1回のコンパイル内でのみ生存する

### struct_graph

#### StructGraph

| Field | Detail |
|-------|--------|
| Intent | 値依存の循環を検出し、Cで出力可能な安定順序を決める |
| Requirements | 3.4, 3.12 |

**Responsibilities & Constraints**

- 辺は**含まれる側から包含する側へ**張る（`Contained → Container`）。配列は剥がして要素型を辿る
- 要素型が `ResolvedType::Unknown` のfieldからは辺を張らない。P2が既に診断を出しているため、
  ここで重ねて報告しない
- 直接・他構造体経由・配列経由の循環をすべて検出する
- 非循環なら、含まれる側が先に来る順序を返す。同順位はソース出現順で安定させる

辺の向きは実装が分岐しやすいので明示する。Kahn法はindegree 0の節点から取り出すため、
`A` が `B` を値として含むとき `Contained → Container`（`B → A`）と張れば indegree 0 の `B` が
先に出る。Cは `B` の完全型が先に必要なのでこれが正しい。逆向き（`A → B`）に張ると `A` が
先に出て3.12に反するため、その向きを採るなら出力を反転させる必要がある。本設計は
`Contained → Container` に統一し、反転処理を持たない。

**Dependencies**

- Inbound: SemanticAnalyzer — pass3として呼ばれる (P0)
- Outbound: ResolvedType — フィールド型の走査 (P0)

**Contracts**: Service

##### Service Interface

```rust
fn build(schemas: &[StructSchema]) -> Result<Vec<StructId>, Vec<Diagnostic>>;
```

- Preconditions: すべてのフィールド型が `ResolvedType` に評価済みである。`Unknown` を含んでよい
- Postconditions: 成功時の戻り値は全 `StructId` の順列。`Unknown` のfieldは辺を持たないため、
  そのstructは含有制約の無い節点として順序付けられる
- Invariants: 同じ入力に対して常に同じ順序を返す。`Unknown` を理由に診断を出さない
  （その診断はP2が既に1件出している）

**Implementation Notes**

- Integration: Kahn法にソース順のtie-breakを入れる。循環検出はDFSで到達経路を保持し、
  診断に循環の起点を示す
- Validation: 既存fixtureには値として他構造体を含む構造体が無いため、topological orderは
  ソース順と一致する。6.1の文字単位一致は追加の防御なしに満たされる
- Risks: 順序が一意でない入力でtie-breakが不安定だとsnapshotが揺れる。ソース順の
  tie-breakを単体テストで固定する

### validated

#### ValidatedProgram

| Field | Detail |
|-------|--------|
| Intent | semanticとnumericの両方が成功したことを型で表す入力境界 |
| Requirements | 6.1, 6.3 |

**Responsibilities & Constraints**

- fieldを非公開にし、accessorだけを公開する。公開constructorを持たない
- `validate_program` が唯一の構築経路であり、両validatorをこの関数の中で実行する。
  外部が別々に得たsemantic結果とnumeric結果を後から結合することはできない
- 診断が1件でもある経路からは構築できない
- Codegenは本型からのみ入力を受け取る。`SemanticModel` をCodegenへ直接渡さない

公開constructorを置かないのは、異なる `Program` に由来するsemantic結果とnumeric結果を
結合できてしまう抜け道を塞ぐためである。既存の `validate_numeric_contexts` が
`ValidatedNumericProgram` に対して取っている形と同じである。

**Contracts**: Service, State

##### Service Interface

```rust
pub fn validate_program(program: &Program) -> Result<ValidatedProgram<'_>, Vec<Diagnostic>>;
```

- Preconditions: 構文診断が0件である
- Postconditions: 成功時は両validatorが診断0件だった。失敗時の診断は `span.start` の昇順で、
  同位置ではnumericが先
- Invariants: semantic結果とnumeric結果は必ず同一の `Program` に由来する

##### State Management

```rust
pub struct ValidatedProgram<'a> {
    program: &'a Program,
    semantic: SemanticModel,
    numeric: ValidatedNumericProgram<'a>,
}

impl<'a> ValidatedProgram<'a> {
    pub fn program(&self) -> &'a Program;
    pub fn emission_for(&self, span: Span) -> IntegerEmission;
    pub fn resolved_type_at(&self, declaration: Span) -> &ResolvedType;
    pub fn struct_emission_order(&self) -> &[StructId];
    pub fn struct_name(&self, id: StructId) -> &str;
    pub fn struct_fields(&self, id: StructId) -> &[ResolvedStructField];
}
```

- Invariants: 構築されている時点で、両validatorが診断0件だった

### codegen

#### CDeclaratorBuilder

| Field | Detail |
|-------|--------|
| Intent | 解決済み型と名前からCの宣言を組み立てる唯一の場所 |
| Requirements | 1.2, 1.3, 1.4, 1.13, 3.11 |

**Responsibilities & Constraints**

- Cの宣言子の非対称性（配列は名前の後ろに添字が付く）をこの1関数に閉じ込める
- 入れ子配列は外側の要素数から内側へ向かう順に添字を並べる
- `ResolvedType::Unit` は戻り値位置で `void` を出す。明示 `Unit` と省略を区別しない
- 型文字列の連結と `let` の文字列分割を完全に置き換える

**Dependencies**

- Inbound: CodeGenerator — 4つの宣言位置すべて (P0)
- Outbound: ResolvedType (P0)、ValidatedProgram — 構造体名の引き当て (P0)

**Contracts**: Service

##### Service Interface

```rust
fn c_declarator(ty: &ResolvedType, name: &str, validated: &ValidatedProgram) -> String;
```

`SemanticModel` ではなく `ValidatedProgram` を受け取る。`codegen.rs` は `semantic.rs` を
importしない依存規則があり、構造体名の引き当てはgateのaccessor経由で行う。

- Preconditions: `ty` が `Unknown` でない
- Postconditions: `Array { element: Array { i32, 3 }, length: 2 }` と `"m"` から `i32 m[2][3]` を返す
- Invariants: 同じ型と名前からは常に同じ文字列を返す

**Implementation Notes**

- Integration: 構造体フィールド、パラメータ、`let`、戻り値の4箇所が同じ関数を使う。
  prelude の `typedef void Unit;` は残す。19 snapshot全件が含んでおり、削除は
  `c-target-fidelity` の管轄である
- Risks: 既存出力との差分が出るのは配列宣言と `Unit` 戻り値の経路に限られる。前者は同じ文字列を
  再現し、後者はcorpusに該当入力が無い

### validated (続き)

#### DiagnosticMerger

| Field | Detail |
|-------|--------|
| Intent | 両validatorの診断を、既存の順序契約を保ったまま1つにする |
| Requirements | 6.4, 6.7, 6.8 |

**Responsibilities & Constraints**

- `validate_program` の内部段として動く。単独で公開しない
- 構文診断があるときは `lib.rs` が `validate_program` を呼ばないため、両validatorは実行されない
- 構文診断が無いとき、両validatorを実行し、片方の診断を理由に他方を省略しない
- numericの診断を先に連結してから `span.start` で安定ソートする
- 同じSpanというだけでは重複排除しない

**Contracts**: Service

##### Service Interface

```rust
fn merge_diagnostics(numeric: Vec<Diagnostic>, semantic: Vec<Diagnostic>) -> Vec<Diagnostic>;
```

- Postconditions: 戻り値は `span.start` の昇順。同位置では numeric が先、次に検出順
- Invariants: 入力の診断は1件も失われない

## Data Models

### Domain Model

- **StructSchema**: 構造体1つの名前と `ResolvedStructField` の並び。`StructId` で同定する。
  `struct_graph.rs`、`semantic.rs`、`ValidatedProgram` のaccessorから参照されるため `types.rs` に置く
- **ResolvedStructField**: フィールドの名前、名前のSpan、解決済み型。`ast::Identifier` を持たず、
  `types.rs` が `ast.rs` へ逆依存しないようにする
- **FunctionSignature**: 仮引数の解決済み型の並びと、解決済みの戻り値型
- **BindingState**: 束縛の生存段階。`Initializing` / `Initialized` / `Invalid`
- **不変条件**:
  - 構造体は自分自身を値として含まない（3.4）
  - 配列の要素数は1以上（1.11）
  - 配列の要素型は `Unit` でない（1.12）
  - `Unknown` を持つ位置には、必ず診断が1件対応する（6.6）

### Data Contracts & Integration

`SemanticModel` と `ValidatedNumericProgram` はいずれも `Span` をkeyにしたside tableである。
keyの定義が両者で異なる点に注意する。

| Table | Key | 値 | 用途 |
|-------|-----|-----|------|
| `declaration_types` | 宣言のIdentifier Span | `ResolvedType` | C宣言子の組み立て |
| `resolved_literals` | 整数リテラル字面のSpan | `IntegerEmission` | 整数定数のC表記 |

宣言のIdentifier Spanをkeyにするのは、戻り値型が省略された関数にも一意なkeyが必要だからである。
型注釈のSpanをkeyにすると省略時にkeyを作れない。

## Error Handling

### Error Strategy

すべての誤りは `Diagnostic` として報告し、例外や早期終了で表現しない。診断が1件でもあれば
Cコードを出力しない。この契約は `structured-error-reporting` が確立済みであり、本仕様は
意味診断をその経路へ載せるだけである。

### Error Categories and Responses

| カテゴリ | 例 | 応答 |
|---------|-----|------|
| 名前解決の失敗 | 未定義変数、未定義関数、未定義構造体 | 参照位置に診断1件、`Unknown` を伝播 |
| 宣言の衝突 | 重複定義、再宣言、予約名 `Unit`、型名と値名の衝突 | 宣言位置に診断 |
| 構造の誤り | 値としての再帰的構造体、配列長0、要素型 `Unit` | 該当位置に診断 |
| 契約違反 | 引数個数の不一致、リテラルの未知・欠落・重複フィールド | 該当位置に診断 |
| 未対応構文 | 配列パラメータ、配列戻り値、型注釈の無い配列リテラル | 対象機能を指す語と未対応である旨の両方を文面に含める |

### カスケード抑止

解決に失敗した名前は診断を1件だけ出し、その位置に `ResolvedType::Unknown` を割り当てる。
入力に `Unknown` を含む検査は実行せず、派生診断を出さない。独立した誤りは抑止しない。
同じ構造体リテラルに未知フィールドと欠落フィールドが同時にある場合、両方を報告する。

### Monitoring

コンパイラCLIであり実行時監視はない。観測手段は診断そのものと終了コードである。
標準出力を空に保ち、標準エラーへ5行構成で表示し、0以外の終了コードで終了する契約を維持する。

## Migration Strategy

型注釈の表現をASTごと差し替えるため、`parser.rs`、`numeric_context.rs`、`codegen.rs` が同時に
影響を受ける。全部を一度に切り替えると、19 snapshotの差分が「型表現の移行」と「意味解析の追加」の
どちらに由来するか切り分けられない。次の順で段階を分け、各段でoracleを緑に保つ。

```mermaid
flowchart TB
    S1[S1 types.rs 追加]
    S2[S2 AST を TypeSyntax へ切替]
    S3[S3 struct_graph.rs 追加]
    S4[S4 semantic.rs 追加 診断のみ]
    S5[S5 gate と c_declarator へ切替]
    S6[S6 一時adapter撤去]

    S1 --> S2 --> S3 --> S4 --> S5 --> S6
```

| 段階 | 内容 | この段でのoracle |
|------|------|------------------|
| S1 | `types.rs` を追加する。まだ誰も使わない | 単体テストのみ。既存は全件不変 |
| S2 | `parse_type_syntax` を追加しASTを切り替える。配列長のlegacy範囲guardは共有ヘルパのままで、新経路もそこを通る。Codegenは `TypeSyntax` から従来と同じ型文字列を再構成する一時adapterを持つ | 19 snapshotが文字単位で不変。配列長の範囲診断が同じSpanで出る |
| S3 | `struct_graph.rs` を追加する。まだ誰も使わない | 単体テストのみ |
| S4 | `semantic.rs` を追加し、診断だけを既存経路へ合流させる | 意味診断のRED caseが緑化。正常系は不変 |
| S5 | `validated.rs` を通し、Codegenの一時adapterを `c_declarator` へ置き換える | 19 snapshotが文字単位で不変 |
| S6 | 一時adapterと旧経路を削除する | 全oracle |

### Temporary Path Contract

| 一時経路 | 導入 | 目的 | 撤去条件 |
|---------|------|------|---------|
| Codegenの型文字列再構成adapter | S2 | 型表現の移行を、C出力の変更から切り離す | S5で `c_declarator` が4位置すべてを担い、19 snapshotが文字単位で一致すること |
| 配列長の `i64::MAX` 上限 | `numeric-literal-and-terminal-fidelity` から継承 | 配列sizeが式validatorを迂回して受理範囲が広がるのを防ぐ | `c-target-fidelity` が `size_t` とオブジェクトサイズに基づくtarget依存の上限を定めること |

S2で `parse_type_syntax` が `expect_peek_integer` の呼び出し元を置き換える。guardそのものは移設も
複製もせず、旧経路と新経路が同じヘルパを共有する。**新経路がそのヘルパを通らないと受理範囲が
広がる**ため、既存テスト
`array_size_above_i64_max_is_one_full_span_diagnostic_and_suppresses_codegen` をS2の完了条件に含める。
共有していることの証拠は、ヘルパ側の1行を壊すと新旧両方のテストが同時に落ちることで得られる。

旧経路を先に削除しない。`c_declarator` 側で同じsnapshotを通してから、S6で一時adapterを外す。
これは `numeric-literal-and-terminal-fidelity` が `src/numeric_context.rs` へ適用した手順と同じ形である。

### Rollback Triggers

- S2またはS5で19 snapshotに差分が出て、その差分が本仕様の受入基準で説明できない
- S4で既存E2Eのいずれかが診断を受け取る（正常系が新しい拒否条件に該当してしまっている）
- S2で配列長の範囲診断が消える、またはSpanが字面全体から変わる

いずれもその段階を戻し、原因を特定してから進める。段階をまたいで積み上げない。

## Testing Strategy

### Unit Tests

- `parse_type_syntax` が4位置すべてで同じ型名集合を受理し、入れ子配列のSpanが字面全体を覆う（1.1, 1.10）
- `c_declarator` が `[[i32; 3]; 2]` を `i32 m[2][3]` へ、`Unit` 戻り値を `void` へ写す（1.2, 1.3, 1.4, 1.13）
- `resolve_type` が配列長0、要素型 `Unit`、`void`、未定義構造体名を拒否する（1.9, 1.11, 1.12, 3.2）
- `ScopeStack` が初期化前使用を検出し、外側へfallbackしない。shadowingは最も内側へ解決する（2.4, 2.9）
- `StructGraph` が直接・経由・配列経由の循環を検出する（3.4）
- `StructGraph` が `A` は `B` を値として含み `C` は独立、という入力で `B` を `A` より先に出し、
  順序が一意でない `C` をソース出現順の位置に置く。辺の向きを取り違えると `A` が先に出るため、
  この1件が向きの回帰検出になる（3.12）
- `parse_type_syntax` が `i64::MAX` を超える配列長を、入れ子のどの次元でも字面全体のSpanで拒否する（6.2）
- `resolve_type` が要素数0の配列を、入れ子のどの次元でも拒否する（1.11）

### Integration Tests

- 未知フィールドと欠落フィールドが同時にあるリテラルで、診断が2件出る（6.5）
- 未解決の名前を含む上位式へ派生診断が出ない（6.6）
- 構文誤りのあるソースで意味診断が1件も出ない（6.7）
- P2で未解決のfield型を持つ構造体と、P4で未定義変数を参照する関数を同時に含むソースで、
  診断が2件出る。passを短絡させると後者が失われるため、継続規則の回帰検出になる（6.6, 6.8）
- 要素型が未解決の構造体があっても、循環判定と出力順が別の構造体について正しく決まる（3.4, 3.12）
- `[i32; 0]` が要素数0として拒否され、`[i32; 9223372036854775808]` は字面全体のSpanで
  範囲外として拒否される。前者はTypeResolver、後者はParserが所有し、診断は各1件（1.11, 6.2）
- 整数リテラルの範囲外と未定義変数を同時に含むソースで、両方の診断が出てソース順に並ぶ（6.4, 6.8）
- 配列パラメータと配列戻り値が、構文エラーではなく未対応診断で拒否される（5.1, 5.2, 5.5）
- 型注釈の無い配列リテラルが専用診断で拒否され、非配列は従来と同じ結果でCを生成する（5.3, 5.4）
- 引数個数の不一致と重複定義が、それぞれの位置で診断される（4.1, 4.3, 4.4）

### CLI Tests

- 意味診断が1件以上あるとき、標準出力が空、標準エラーが5行構成、終了コードが0以外（6.3）

### Regression Tests

- 19 snapshotが `e35777d` 時点と文字単位で一致する（6.1）
- gcc / clang E2E 各19ケースが診断なしに受理され、終了コードが期待値と一致する（6.1）
- `numeric-literal-and-terminal-fidelity` のR2受入基準を同じoracleで再確認する（6.2）
- `array_size_above_i64_max_is_one_full_span_diagnostic_and_suppresses_codegen` が、
  新経路が同じ共有guardを通るようになった後も同じSpanと件数で緑のままである（6.2）
