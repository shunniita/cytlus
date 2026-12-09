# Technical Design: bitwise-logic-operators

## Overview

Cyanの固定幅整数に `&`、`|`、`^`、`~` を追加し、マスク・合成・反転を言語内で表現可能にする。承認済み要件59項目を対象とし、現在これらを未知文字として拒否する経路を拡張する。

既存のAST、整数型推論、検証済みプログラム境界、C命名レジストリを使い、非停止のビット演算計画とC helperを追加する。本書は設計生成物であり、ユーザーによる設計承認は別工程とする。

### Goals

- 同一整数型だけを受理し、8整数型それぞれの幅で定義された結果を生成する。
- 承認済みの優先順位と、左から右への一回評価・非短絡を守る。
- ビット演算のない入力に対する診断・実行結果・生成Cを維持する。

### Non-Goals

複合代入、bool／floatへのビット演算、定数畳み込みの拡張、128bit整数、shiftやchecked算術の意味変更、比較・実引数等の評価順序全体の改修、対象C処理系への新しい制限は導入しない。

## Boundary Commitments

### This Spec Owns

- 4トークンの認識、構文順位、整数型検査、ビット演算siteの型確定と計画記録。
- ビット演算計画から幅を保存する非停止helperと評価順序を保存するC式への変換。
- 新しいhelper・一時変数の既存命名基盤への接続、および要件に対応するテストと実行入口。

### Out of Boundary

- リテラルの値域・既定型・暗黙変換禁止は既存型推論が所有する。ビット演算側に独自の推論器を置かない。
- 算術の停止、shift量の診断・実行時検査、castの停止、float helperは各既存機能が所有する。
- Cの予約名、preludeのincludeとtypedef、診断の共通形式は既存基盤が所有する。
- `expression-evaluation-order` に委譲されている比較・実引数等の内部順序は変更しない。本仕様の各ビット演算nodeでの順序を保証する。

### Allowed Dependencies

- `core-type-checking-and-inference` と `tech.md` のリテラル型規則・EO-POLICY。
- `integer-shift-semantics` の既存の型制約と符号復元手法、`checked-integer-arithmetic` のオペランド評価機構。
- `c-target-name-safety` の `NameRegistry`、`c-target-fidelity` のCExprと括弧契約。
- 既存Rust標準ライブラリ、C99以上と既存 `<stdint.h>` の固定幅型・限界マクロ、PowerShellの既存CapturedCommand。新規crateやruntimeライブラリは追加しない。

### Revalidation Triggers

- 型未確定グループの確定順序・負数リテラル処理を変更した場合は、既存整数算術・shift・castの型推論を再検証する。
- 演算siteのキー、名前の割当て順序、CExprの文脈を変更した場合は、名前安全性・括弧・既存snapshotを再検証する。
- helperの中間型・符号復元式・固定幅型の前提を変更した場合は、C規格上の範囲証明と8整数型の値検証を再実施する。
- 検証runnerの追加・集計変更時は出力契約とCI接続を再検証する。

## Architecture

### Existing Architecture Analysis

現在はLexer → Parser → SemanticModel → ValidatedProgram → CodeGeneratorの一方向の処理である。Prefix/Infix ASTは演算子文字列を保持できるため変更しない。型検査の `ArithmeticTable` は既にchecked整数とfloatの計画を分けて保持している。

ビット演算を同じownerの独立した計画列へ加えるハイブリッド方式を採る。`CheckedOp` の意味を拡張せず、停止入口の要否判定を維持する。別の型推論器や汎用演算IRは作らない。

### Architecture Pattern & Boundary Map

```mermaid
graph LR
    Lexer --> Parser
    Parser --> Typing
    Typing --> ValidatedProgram
    ValidatedProgram --> CNames
    ValidatedProgram --> CodeGenerator
    CNames --> CodeGenerator
    CodeGenerator --> BitwiseHelper
    BitwiseHelper --> CSource
    CodeGenerator --> CSource
```

図はデータの流れを表す。コードの依存は共有 `types`／AST／diagnosticを下位とし、semantic → validated → cnames／codegenの向きに限定する。`codegen/bitwise.rs` は共有型と命名結果だけを受け取り、semantic内部へ戻らない。helper文字列の生成に新しいtraitや登録機構は置かない。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler | 既存Rust、edition 2024 | トークン・型・計画・C生成 | Cargo依存変更なし |
| Target | 既存標準C99以上 | 固定幅型、static inline helper、comma式 | 固定幅typedefは既存preludeを使用 |
| Validation | 既存PowerShell 7、gcc／clang | Cコンパイル・実行・ログ保存 | CIのGCC14／Clang18構成を継続 |

## File Structure Plan

### Directory Structure

```text
src/codegen/bitwise.rs                 # 新規: 非停止helperのC生成
tests/bitwise_checks.rs                # 新規: compile APIの受理・診断・生成C契約
tests/e2e/cases/74_bitwise_operators.cyan # 新規: 利用者のマスク・合成・反転経路
tests/snapshot/expected/74_bitwise_operators.c # 新規: 対応する生成C
tests/e2e/cases/75_bitwise_left_trap_precedes_right_spin.cyan # 新規: 左停止時の右辺非評価
tests/e2e/cases/76_bitwise_nested_left_trap_precedes_right_spin.cyan # 新規: 入れ子の順序
tests/e2e/cases/77_bitwise_zero_and_right_trap.cyan # 新規: 非短絡
tests/snapshot/expected/75_bitwise_left_trap_precedes_right_spin.c # 新規: 対応する生成C
tests/snapshot/expected/76_bitwise_nested_left_trap_precedes_right_spin.c # 新規: 対応する生成C
tests/snapshot/expected/77_bitwise_zero_and_right_trap.c # 新規: 対応する生成C
```

新規fixtureの番号は基準版での予定名。実装時に同名が存在する場合のみ次の未使用番号を使う。

### Modified Files

| Path | Component | 責務と変更 |
|---|---|---|
| `src/token.rs`, `src/lexer.rs` | BitwiseSyntax | 4トークンと2文字論理トークンの共存 |
| `src/parser.rs` | BitwiseSyntax | 3順位・前置分岐・二項分岐・ASTテスト |
| `src/types.rs` | BitwiseTyping | 整数以外を表せないBitwisePlanと演算種別 |
| `src/semantic/typing.rs` | BitwiseTyping | 整数専用判定、PendingIntと計画列の接続、浮動小数の保留除外と定数式範囲の回帰テスト |
| `src/semantic.rs`, `src/validated.rs` | BitwiseTyping | 確定計画の読出し境界と不変条件テスト |
| `src/cnames.rs` | BitwiseNames | 使用計画のhelper名・局所名と二項site一時変数 |
| `src/codegen.rs` | BitwiseLowering | helper出力、Prefix/Infixの計画分岐、CExprの再利用 |
| `src/codegen/tests.rs` | BitwiseValidation | 4系統×8型のhelper本文固定・構造テスト、既存arith harnessへ32 helperと値oracle・全入力対の一括検査行を追加 |
| `tests/type_diagnostics.rs` | BitwiseSyntax, BitwiseValidation | 4演算子を未知文字とする旧テストを受理テストへ置換。非整数・未対応文字・複合代入の診断を保持 |
| `tests/e2e/run_e2e.ps1` | BitwiseValidation | 全fixtureの既存コンパイル引数へ `-Werror=parentheses` を追加。実行・timeout・集計は既存処理を使用 |
| `.kiro/steering/tech.md` | BitwiseValidation | 実装時にarithのhelper数・ケース数と新演算の説明を同期。標準step数は維持 |
| `docs/LANGUAGE_SPEC.md` | BitwiseSyntax | 実装時に利用者向け優先順位表を同期。既存cast・shiftと新しい4演算子、左結合・整数専用・非短絡を記載 |

`src/ast.rs`、`src/codegen/arithmetic.rs`、`src/creserved.rs` と既存73 snapshotは変更対象にしない。既存helperを共通化するための書換えも行わない。これらが必要になった場合は責務と出力互換性を再評価する。

## System Flows

```mermaid
flowchart TD
    OperandTyping --> KnownInteger
    OperandTyping --> PendingInteger
    OperandTyping --> InvalidType
    PendingInteger --> OuterContext
    OuterContext --> FinalizeGroup
    KnownInteger --> RecordBitwisePlan
    FinalizeGroup --> RecordBitwisePlan
    InvalidType --> Diagnostic
    RecordBitwisePlan --> ValidationGate
    Diagnostic --> NoCOutput
    ValidationGate --> NamesAndHelpers
```

型が判明した演算はその場で記録し、未確定の演算は外側の文脈または既存の既定型への確定時に記録する。診断があれば部分計画をC生成へ渡さない。構文上のbitwise nodeがありながら計画がない状態は、成功したValidatedProgramでは許容しない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1, 1.2 | 4演算子の導入 | BitwiseSyntax | TokenType, Prefix/Infix | 字句・構文 |
| 1.3, 1.4, 1.5, 1.9 | 整数専用・同型・bool拒否 | BitwiseTyping | type_expression, type_prefix | 診断→C出力なし |
| 1.6, 1.7, 1.8 | 結果型・幅の維持 | BitwiseTyping, BitwiseLowering | BitwisePlan | 型確定→helper |
| 1.10 | bool論理演算の維持 | BitwiseSyntax, BitwiseTyping | 既存論理トークン・型検査 | 既存経路 |
| 2.1, 2.2, 2.3, 2.4 | 順位・結合方向 | BitwiseSyntax | Precedence | Pratt解析 |
| 2.5, 2.6, 2.7, 2.8, 2.9, 2.10, 2.11, 2.12, 2.13, 2.14 | 順位の具体例 | BitwiseSyntax, BitwiseValidation | AST, compile | 構文→実行値 |
| 2.15 | 左結合AST | BitwiseSyntax, BitwiseValidation | expression_shape | AST検査 |
| 3.1, 3.2, 3.3, 3.4 | ビットごとの結果 | BitwiseHelper | bitwise_helper | 正規化→演算 |
| 3.5, 3.6, 3.7 | 幅・符号・8整数型 | BitwiseHelper | BitwisePlan | 縮約→符号復元 |
| 3.8, 3.9, 3.10 | 処理系・表現への非依存 | BitwiseHelper, BitwiseValidation | 範囲証明・helper本文固定・C行列 | 生成構造検査→helper実行 |
| 4.1, 4.2, 4.3, 4.4 | 値による停止・拒否なし | BitwiseTyping, BitwiseHelper | 非停止計画 | 既存リテラル検査→演算 |
| 4.5, 4.6, 4.7 | 定数式範囲とshift型境界 | BitwiseTyping, BitwiseValidation | eval_integer_const維持 | shift・除算／剰余・castの診断境界 |
| 4.8, 4.9 | 既存停止の維持 | BitwiseLowering, BitwiseValidation | checked計画を維持 | オペランド評価 |
| 5.1, 5.2, 5.3, 5.4, 5.5 | 左→右・一回・非短絡 | BitwiseLowering, BitwiseNames | temp_at, Comma | 左辺完了→右辺 |
| 5.6 | 前置の一回評価 | BitwiseLowering | Postfix | 単一引数helper |
| 5.7, 5.8 | 入れ子・最適化非依存 | BitwiseLowering, BitwiseValidation | site別temp | 内側と外側で同じ契約 |
| 5.9 | 論理短絡維持 | BitwiseLowering, BitwiseValidation | 既存CBinaryOp | 既存経路 |
| 6.1, 6.2, 6.3 | 既存挙動・生成C維持 | BitwiseTyping, BitwiseNames, BitwiseValidation | 空計画時の既存経路 | 回帰検証 |
| 6.4, 6.5, 6.6 | 括弧・警告・値 | BitwiseLowering, BitwiseValidation | CExprContext | 文脈別生成→C実行 |

## Components and Interfaces

| Component | Domain | Intent | Requirements | Key Dependencies | Contracts |
|---|---|---|---|---|---|
| BitwiseSyntax | Frontend | 演算子と構文木 | 1.1, 1.2, 1.10, 2.1, 2.15 | 既存AST・parser P0 | Service |
| BitwiseTyping | Semantic | 型確定と演算計画の唯一のwriter | 1.3, 1.6, 4.5, 6.3 | 既存整数推論 P0 | Service, State |
| BitwiseNames | C target | 導入名とsite別一時変数 | 5.4, 6.2 | NameRegistry P0 | Service |
| BitwiseLowering | Codegen | 一回評価と文脈別C式 | 5.1, 5.6, 6.4 | ValidatedProgram・CNames P0 | Service |
| BitwiseHelper | Codegen | 固定幅の非停止演算 | 3.1, 3.5, 3.9, 4.1 | BitwisePlan・stdint P0 | Service |
| BitwiseValidation | Test | 契約・値・順序・互換性の証拠 | 2.15, 3.8, 5.8, 6.1, 6.5 | compile API・CapturedCommand P0、gcc／clang P1 | Batch |

### BitwiseSyntax

**Service contract:** TokenTypeに `BitAnd`, `BitOr`, `BitXor`, `BitNot` を追加する。`&&` と `||` は引き続き1トークン。ASTは既存Prefix/Infixを使い、tokenの位置情報を保持する。

Precedenceは弱い順に `Lowest < Assign < LogicalOr < LogicalAnd < Equals < LessGreater < BitOr < BitXor < BitAnd < Shift < Sum < Product < Cast < Prefix < Call`。`~` はPrefix。二項は現在の順位で右辺を読む既存Pratt処理により左結合とする。`get_precedence`、`has_infix_parse_fn`、`parse_infix` の全受理集合を一致させる。複合代入トークンは作らない。

### BitwiseTyping

**Dependencies:** Inbound: parserのAST（P0）。Outbound: 既存の整数リテラルグループ、型不一致診断、ArithmeticTable（P0）。C名前・helperの知識を持たない。

**Service / State contracts:** 共有型と読出しインターフェースは次を追加する。既存の `ArithmeticPlan` や `CheckedOp` は維持する。

```rust
pub enum BitwiseOp { And, Or, Xor, Not }
pub struct BitwisePlan {
    pub op: BitwiseOp,
    pub width: IntWidth,
    pub signed: bool,
}
// ArithmeticTable -> SemanticModel -> ValidatedProgramで同じ読出し契約
fn bitwise_plan_at(&self, site: Span) -> Option<&BitwisePlan>;
fn bitwise_operation_sites(&self) -> &[(Span, BitwisePlan)];
```

C型が必要なreaderは幅・符号から `ResolvedType::Int` を組み立てる。計画に非整数型やUnknownを格納できない。helperの重複除去は読取り側のCNamesが行い、semanticへ第三の一覧APIを追加しない。

`ArithmeticTable` に `bitwise_entries: Vec<(Span, BitwisePlan)>` を加える。新しい表ownerは作らない。内部の `PendingIntOp` に `Bitwise(BitwiseOp)` を追加し、確定時に既存checked記録かbitwise記録へ分岐する。

- 二項では既存の期待型伝播・左右グループ統合を使う。両辺同型の整数だけを受理し、結果は同じ型。整数からfloatへの許可経路へbitwiseを入れない。
- `BinaryKind::Bitwise` を整数専用種別として追加する。`type_infix` の期待型供給・結果型の分類と `accepts` を整合させ、`lift_pending` の `Remainder | Shift` による除外へ `Bitwise` を加える。左右がともにPendingIntの場合だけ持ち上げる。除外しないと `1.0 & 2.0` がPendingFloatとして合流し、`float_op_of` の `unreachable!` へ到達する。
- `type_infix` の既知floatを拒否する `Remainder | Shift` 分岐にも `Bitwise` を加える。保留・既知の片側だけがfloatの場合も含め、float演算計画を作らず診断する。PendingIntへの演算追加は `pending_int_op_of` と確定処理でBitwise専用計画へ接続し、`checked_op_of`／`float_op_of` へ渡さない。
- `~` は子を `type_expression` で検査する。整数期待型がなければPendingIntを保持し、Notの演算siteだけをoperationsへ追加する。既存単項 `-` の `operand_type` による既定型への早期確定を流用しない。
- 整数の期待型だけを子へ渡し、その期待型があるPendingIntは既存 `finalize_operand` で確定する。既知型を期待型で上書きしない。Unitの値使用は既存診断、PendingFloatは非整数として拒否、Poisonedは追加診断なしとする。
- 持ち上げるPendingIntのliteral値、token、spanは変更しない。既存の `span != token` による負数リテラル判別を汚染しない。`~1` を負数リテラルへ書き換えない。
- 文脈がない最終境界では既存どおりi32に確定する。suffix・周辺整数型が判明すればグループへ伝播する。確定時には全literalの既存値域検査も通す。
- `eval_integer_const`、負数リテラルの認識範囲を変えない。`~` 自体の定数計算は行わない。

`eval_integer_const` と `innermost_numeric_literal` の単項 `-` 分岐に `~` を加えない。前者を利用するshift量（既知型と保留型の両経路）、ゼロ除算／剰余、castの事前診断は、`~` を含む式を定数として扱わない。具体的な受理・拒否対照をIntegration Testsに置く。

事後条件: 成功したValidatedProgramでは各bitwise node全体のSpanに計画がちょうど1件存在し、同じsiteはchecked／float計画に属さない。保留演算は残らず、失敗時は既存の `Result<ValidatedProgram, Vec<Diagnostic>>` 境界でC生成へ進まない。

### BitwiseNames

**Dependencies:** Inbound: 確定した計画とsite（P0）。Outbound: NameRegistry（P0）。**Service contract:** `CNames` に計画別のhelper名群と読出しを追加する。

```rust
pub(crate) struct BitwiseHelperNames {
    pub function: String,
    pub value: String,
    pub right: Option<String>,
    pub bits: String,
}
fn bitwise_helper_names(&self, plan: &BitwisePlan) -> &BitwiseHelperNames;
```

Notだけは `right: None`、二項は `Some`。値引数・結果bits・二項右引数もレジストリから受け取り、helperが識別子規則を複製しない。基底名は `cyan_bitwise_{op}_{type}` 等とし、可搬長・衝突回避は既存allocatorが担う。

既存名の割当て順は保ち、新helper名群は既存の割当て完了後に使用計画分だけ追加する。二項bitwise siteは既存の関数内一時変数収集へ加え、checked・float除算と併せて `(start, Reverse(end))` で整列する。Notはsite用一時変数を要求しない。空のbitwise計画は名前の追加も順序変更も起こさない。

CNamesはsite一覧から使用計画を重複除去し、And／Or／Xor／Not、符号付き／符号なし、幅8／16／32／64の順に整列して名前を割り当てる。codegenへのhelper一覧もこの順序で提供する。

### BitwiseLowering

**Dependencies:** Inbound: ValidatedProgramとCNames（P0）。Outbound: BitwiseHelperと既存CExprContext（P0）。**Service contract:** 既存 `render_expression` に計画付きPrefix/Infixの分岐を加える。未登録のビット演算をraw Cへのfallbackに流さない。

| Cyan node | C式の形 | CExprForm |
|---|---|---|
| 二項 | `temp = lhs, helper(temp, rhs)` | Comma |
| 前置 | `helper(value)` | Postfix |

左右の部分式はAssignmentValue文脈で生成する。Cのcommaの左側が完了してからhelper呼出しへ進むため、左側で停止すれば右側は実行されない。helper引数の `temp` は単なる読出しであり、右辺から変更されない専用site名なので、Cの引数順序の未規定性は観測結果へ影響しない。入れ子はsiteごとに別tempを持つ。右辺の値による省略や短絡は導入しない。

Commaの括弧は既存 `in_context` が呼出し引数・代入値・他の演算子のoperandに必要なときだけ付ける。条件全体の括弧はC構文に必要な1組を保つ。`CBinaryOp` にbitwiseを加えず、Cyanの順位をC側へ転用しない。helper内のcast・二項式は後述の固定形を使う。

使用されたhelperだけを既存helper群の後、ユーザー関数の前へ出力する。空なら見出し・空行も追加しない。`needs_trap` は既存条件のままで、bitwise計画は条件に含めない。オペランド内にchecked算術・shift・castの停止があれば、その既存条件が停止入口を要求する。

### BitwiseHelper

**Dependencies:** Inbound: BitwisePlanと割当て済み名称（P0）。External: 既存stdint型・限界マクロ（P0）。**Service contract:**

```rust
pub(super) fn bitwise_helper(
    plan: &BitwisePlan,
    names: &BitwiseHelperNames,
) -> String;
```

出力は型付き `static inline` 関数。停止入口や診断引数を受け取らない。helperへの入力と戻り値は同じCyan整数型Tである。以下のUはTと同幅の符号なしtypedef、Sは符号付きT、Wは幅を表す。式中のvalue／rhs／bitsは説明用で、実出力は割当て済み名称を使う。

| 演算 | W bitの結果bitsを得るC式 |
|---|---|
| And | `(U)((u64)value & (u64)rhs)` |
| Or | `(U)((u64)value \| (u64)rhs)` |
| Xor | `(U)((u64)value ^ (u64)rhs)` |
| Not | `(U)(UINT64_MAX ^ (u64)value)` |

符号なしTはbitsを返す。符号付きSは `bits <= (U)INTW_MAX` なら範囲内cast `(S)bits` を返す。それ以外は `(S)(bits - (U)INTW_MAX - 1) + INTW_MIN` を返す。この分岐は符号復元であり、停止検査ではない。

**値とC規格上の不変条件:**

1. 負の入力からu64への変換は法2^64の変換であり、低W bitがCyanの2の補数モデルに一致する。符号付き値を直接bitwise演算しない。
2. u64がunsignedのままならビット演算はunsigned上で定義される。native intが64bit超でu64を整数拡張できる場合も、両入力と結果は0から2^64−1までの非負値であり、signed intの符号bitに触れない。
3. Notを全64bitの1とのXorで表すことで、Cの `~` による拡張後の符号bit反転や負のゼロを避ける。最後のUへの変換は法2^Wであり、8／16／32bitの幅も保存する。
4. 符号復元の負側では `bits - (U)INTW_MAX - 1` が0からINTW_MAXまでなのでSへのcastは範囲内。INTW_MINとの和はINTW_MINから−1の範囲内。正側も範囲内castのみとなる。
   Sがinteger promotionを受ける場合も、同符号・高rankのintはSの範囲を包含するためsigned intに収まる。復元の加算がunsignedへ転じることはない。
5. 固定幅 `intN_t` 自体と、演算時のnative intの表現は区別する。既存の固定幅型提供を前提とし、native signed型の2の補数表現・負のゼロ支持を新しく要求しない。

根拠はWG14 N1570の6.2.5、6.2.6.2、6.3.1.1、6.3.1.3、6.5.10–12、7.20.1.1。符号復元は既存shiftと同じ範囲内計算であり、既存helperの出力を変える共通化は行わない。

### BitwiseValidation

**Dependencies:** Inbound: compile API、実際のbitwise_helper（P0）。Outbound: 既存arith／E2E runnerとCapturedCommand（P0）、gcc／clang（P1）。**Batch contract:** 既存 `tests/arith/run_arith.ps1` と `tests/e2e/run_e2e.ps1` の引数・終了コード・集計契約を維持する。

検証は既存arith harness、compile APIの生成形アサーション、既存E2E runnerに分担させる。専用runner・test子module・環境変数・manifest・compact stepを新設しない。

**Helper構造検査（3.9, 3.10）:** `src/codegen/tests.rs` にAnd／Or／Xor／Notの4系統×8型の本文完全一致テストを置く。既存 `signed_right_shift_uses_only_nonnegative_shift_operands` と同様に、productionの式生成関数を期待値生成へ流用せず、本書の固定形を期待する。割当て済み名称を渡し、u64への入力変換、同幅Uへの縮約、符号付き型だけの範囲内復元まで固定する。併せてhelper本文にCの `~` が存在しないこと、二項の両オペランドが演算前に `(u64)` へ変換されること、Notが `UINT64_MAX ^ (u64)value` の形であることをassertする。

負の対照は、NotをCの `~value` へ置換した本文、および二項のu64 castを外した本文。これらは2の補数の実機で値テストを通り得るが、本文完全一致・構造assertでは落ちなければならない。範囲証明と構造検査が表現非依存の根拠であり、gcc／clangの規格版を切り替える値テストだけでは3.9／3.10の証拠にしない。

**Helper値検査:** `build_arith_harness` と `emit_arith_harness` を拡張し、既存60組に非停止32組を加える。32組それぞれに直接の代表値・境界値行を置く。既存60組の停止／非停止両方の存在検査は維持し、新32組は非停止行のみを要求する。helper数と描画後の `static inline` 数のassertは92へ更新する。

8bit全入力対は、期待値表とC内ループを持つ集約検査関数を通常の `HarnessRow` から呼び、成功0・不一致1を返す。集約関数は `static inline` helperの92件や直接呼出し先の網羅性検査とは別に数える。各入力対をHarnessRowへ展開しない。runnerは現在行ごとに別プロセスを起動するため、この集約により起動数を境界値行と少数の集約行に抑える。

既存 `target/arith_harness.c`、`--count`、古いartifact削除、Case集計とログ保存をそのまま使う。実helper単体の検査には既存のテスト用trapを使うが、コンパイラが出力したCの停止入口を書き換えない。実行入口は `tests/arith/run_arith.ps1`、既定C11の4構成、既存CIはC11／C23の8構成。追加のC99／C17確認も既存 `-Std` 引数で行う。runner・compact・CIの新設や配線変更は不要。

**生成形と順序:** `tests/bitwise_checks.rs` で実際のcompile結果の関数本文を検査し、左右の呼出し各1回、commaの左側への左辺配置、入れ子の別temp、Notの単一呼出しを固定する。実行検証はCyanで記述した `boom() & spin()`、入れ子、および `0 & boom()` を既存E2Eに加える。`boom` はchecked算術またはshiftの停止、`spin` は無限ループ。前2者は右辺に到達せずtrap、最後は右辺を省略せずtrapすることを確認する。既存5秒timeoutは失敗扱いを維持する。boolの短絡は `false && ...`／`true || ...` の対照ケースで確認する。

spin実測だけではすべての一回評価を証明できないため、生成形アサーションとCのcommaによる順序保証を併用する。生成Cへ追跡用出力の挿入や停止コード置換は行わない。

**括弧警告:** helper単体はarithの既存 `-Wall -Wextra -Werror` で検証する。実コンパイラの生成Cは、既存E2E runnerの全fixtureに `-Werror=parentheses` を適用する。既存のimplicit-function-declaration／unused-function用引数は保持する。括弧以外の警告を一括で有効化・エラー化せず、Cyanとして正当な `a < 0u8` を `-Wtype-limits` で拒否しない。ファイル名による適用分岐やメタデータを追加しない。clangでは同フラグがparentheses-equalityも含めて検出することを負の対照で確認する。

値・条件・左右の入れ子（`a & (b & c)` を含む）・実引数・前置・代入値・論理演算右辺・添字 `arr[i & 3]` を74のfixtureと生成形テストへ含める。C99／C11／C17／C23×gcc／clang×O0／O2を下記のようにコンパイラを明示して別々に呼び出し、16構成で検証する。下記Filterは確認対象を絞るためのもので、警告の適用条件ではない。C11／C23は既存CI全件実行に含まれ、C99／C17は実装時の追加確認として記録する。実装時には既存全fixtureにも追加フラグを適用して回帰を確認する。

```powershell
foreach ($compiler in @('gcc', 'clang')) {
    foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
        foreach ($optimization in @('O0', 'O2')) {
            & ./tests/e2e/run_e2e.ps1 -Compiler $compiler -Filter '*_bitwise_*' -Std $standard -Opt $optimization
            if ($LASTEXITCODE -ne 0) { throw "E2E failed: $compiler $standard $optimization" }
        }
    }
}
```

## Data Models

### Domain Model

`BitwisePlan` は演算・幅・符号だけを持つ値オブジェクト。式のidentityは既存 `Span`。同じ計画は複数siteに属せるが、helperは計画ごとに1個、一時変数は二項siteごとに1個とする。literal自身の位置と外側演算の位置を混同しない。

### Logical Data Model

`ArithmeticTable.bitwise_entries` はsemanticだけが追記し、確定後は読取り専用。同一siteの重複登録を不変条件テストで検出する。PendingIntは既存の型確定単位を使い、ビット演算専用の第二のunionやキャッシュを設けない。永続化・外部API・データ移行はない。

## Error Handling

非整数、左右異型、suffixと文脈の不一致、literal値域外は既存Diagnostic形式で拒否し、Cを出力しない。ビット演算の結果値・符号変化・最小値を理由に新しい診断を出さない。Unknownからの派生診断を既存方針どおり抑える。

`1i8 << (8 & 15)` は型検査を通り、shiftの実行時停止へ進む。`1i8 << (1u8 & 1u8)` は左右異型として拒否する。bitwise nodeの計画欠落はcompiler内部の不変条件違反であり、C演算子の無検証出力で回復しない。

## Testing Strategy

### Unit Tests

- **BitwiseSyntax（1.1, 1.2, 1.10, 2.1–2.15）**: 4トークン、連続した `&&`／`||`、Prefix・cast・call境界、要件の具体例10件をASTで確認する。各二項の左結合は構文木で検証する。
- **BitwiseTyping（1.3–1.9, 4.5–4.7）**: 全8型、bool／float等の拒否、異幅・符号混在、`(~1) & 3u8`、`~(1 | 2) & 3u8`、二重反転、期待型なしi32、suffix不一致を確認する。各siteの計画型と重複なしも検査する。
- **保留floatの失敗保証（1.3, 1.4）**: `1.0 & 2.0`、`1.0 | 2`、`1 ^ 2.0`、`~1.0` を期待型なしで検査し、panicなし・型診断あり・C出力なしをassertする。二項の各演算について接尾辞なしfloatどうし、float／整数の両方向、既知f32／f64との組合せも確認する。`1.0 << 2.0` と `1.0 % 2.0` は既存経路の対照とする。
- **BitwiseNames／Lowering（5.1–5.7, 6.2, 6.4）**: helper・temp・typedefに似たユーザー名との衝突、入れ子別temp、helper使用分だけの出力、bitwiseだけならtrapなし、commaが関数引数・代入値・条件・外側演算の文脈で正しく囲まれることを検査する。
- **BitwiseHelper（3.1–3.10, 4.1–4.3）**: Rustのu128を使う独立したW bit oracleから期待値を作る。二項3演算は8bit全入力対、広い型はゼロ・全1・最小値・最大値・符号bit・交互bitとその組合せ、Notは8bit全入力と広い型の境界を検査する。oracleは生成Cの符号復元式を複製しない。
- **BitwiseHelperの表現非依存（3.9, 3.10）**: BitwiseValidationの本文完全一致・構造assertを32組へ適用する。値oracleの成功と独立に、Cの `~` および符号付き直接演算へ置き換える負の対照を拒否する。

### Integration Tests

- **compile API（1.3–1.10, 4.4–4.9, 6.3）**: 診断・C出力なし、`~(-128i8)` の受理、literalの既存値域拒否、shiftのliteral量とbitwise式量の診断境界を確認する。
- **字句の移行（1.1, 1.2, 6.3）**: `tests/type_diagnostics.rs` の `bitwise_operators_remain_unknown_characters` を4式のCLI受理テストへ置換する。成功時は終了コード0・診断なし・C出力あり。未知文字の位置診断は未対応文字（例: `@`）で残し、既存 `<<=`／`>>=` と新しい `&=`／`|=`／`^=` の構文拒否も確認する。
- **BitwiseValidation（2.5–2.14, 3.8, 6.5, 6.6）**: 実コンパイラが出したCを警告をエラー扱いしてコンパイルし、型付き・未確定リテラル・算術／shift／比較との混在で要件の値を照合する。
- **評価順序（5.1–5.9）**: 二項3演算それぞれとNot、入れ子の生成形を直接検査する。左停止と右spin、`0 & boom()` の非短絡はCyanのままE2E実行する。bool短絡は対応する対照ケースを置く。生成Cは改変しない。

**定数式範囲の対照（4.5）:** `eval_integer_const` の単体テストで `~0`、`~-1`、`~-9`、`~(-129i16)`、`~~0` がすべてNoneとなることを固定する。`innermost_numeric_literal` も `~` を越えてliteralを認識しない。加えて `tests/bitwise_checks.rs` で次のcompile API境界を検査する。ここで「受理」はC出力に成功することであり、実行時停止の省略を認める意味ではない。

| 利用箇所 | 受理する入力 | 維持する実行時の意味 | コンパイル時に拒否する対照 |
|---|---|---|---|
| 既知型のshift量 | `1i8 << ~-9` | count 8を既存shift helperが検査して停止 | `1i8 << 8` |
| 保留型のshift量 | `let x = (1 << ~-9) & 1i8;` | 内側を期待型なしで持ち上げ、外側の右辺からi8へ確定しても実行時検査 | `let x = (1 << 8) & 1i8;` |
| ゼロ除算／剰余 | `1 / (~-1)`、`1 % (~-1)` | 除数0を既存checked helperが検査して停止 | `1 / 0`、`1 % 0` |
| `~` を単項 `-` と誤認する対照 | `1 / (~0)`、`1 % (~0)` | 除数は-1。値はそれぞれ-1、0で停止しない | 誤実装は除数を0と事前診断してしまう |
| castの値域 | `(~(-129i16)) as i8` | 128を既存cast helperが検査して停止 | `128i16 as i8` |

shift・除算／剰余・castの受理例には対応する既存検査計画とhelper呼出しが残ることもassertする。これにより、`~` の正しい定数計算を追加する変更と、既存の単項 `-` のarmに並べる変更の両方を検出する。

### E2E and Regression Tests

- `74_bitwise_operators.cyan` は8整数型のマスク・合成・反転・比較をCyan→C→実行で確認し、既存E2E行列へ加える。
- 既存73 snapshotを更新せず文字単位一致させる。新snapshotだけを追加する。既存型検査・算術・shift検証を標準入口で再実行する（6.1–6.3, 4.8, 4.9）。
- arithの92 helperと集約行が既存入口で実行されることを確認する。compactのstep順序と出力契約は維持する。`tests/parentheses/` とfloatの資産hash対象は変更しない。
- `docs/LANGUAGE_SPEC.md` の優先順位表を本書BitwiseSyntaxおよび承認済み要件の14段階と照合する。実装前に利用可能と誤記しないよう、利用者向け本文の更新は実装時に行う。

## Implementation Readiness

設計承認後、共有型・frontend／typingの契約を先に確定し、helper本体と検証資産はそれぞれのファイル責務に沿って進める。`src/codegen.rs`、`src/cnames.rs` の接続は所有者を一つにし、同じファイルへの並行編集を避ける。新helperを出さない入力のsnapshot一致を統合時の条件とする。

未解決の要件判断はない。Cの非典型表現は手元のgcc／clang実測だけでは検証できないため、上記範囲証明を保持する。テストの件数や調査prototypeの成功はfeature実装完了・設計承認を意味しない。

## Supporting References

- [requirements.md](requirements.md) — 承認済み要件59項目。
- [research.md](research.md) — gap分析、方式比較、C規格調査、設計review記録。
- [WG14 N1570](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1570.pdf) — 整数変換・表現・ビット演算の一次資料。
