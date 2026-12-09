# Technical Design: explicit-wrapping-operations

## Overview

Cyanに `wrapping_add`、`wrapping_sub`、`wrapping_mul`、`wrapping_neg`、`wrapping_div`、`wrapping_rem` を組み込み演算として追加し、桁あふれを意図する計算を、bareな演算の停止規則を変えずに書けるようにする。対象は承認済み要件43項目である。本書は [workflow-delegation.md](workflow-delegation.md) の委任に基づいて作成した設計書で、人間による設計レビューと承認は後で行う。

構文は追加しない。既存の関数呼び出しのうち、呼び出し先が6つの演算名に解決されたものを意味解析が組み込み演算として型付けし、演算計画を記録する。C生成では、計画に基づいてCyanの型の幅で折り返すhelperを出力し、元の呼び出しをhelperの呼び出しへ置き換える。実引数の評価順序は既存の評価順序計画に乗せる。

### Goals

- 6演算を8整数型（`wrapping_neg` は符号付き4型）で受理し、ビルドprofile・C処理系・最適化設定・Cの規格の版によらない結果を返す。
- 実引数を記述順に各1回評価し、ゼロ除数による停止は両引数の評価後、演算の前に起こす。
- `wrapping_*` を含まないソースの受理・拒否・生成C・実行結果を変えない。

### Non-Goals

`checked_*`、`saturating_*`、`wrapping_shl`／`wrapping_shr`、浮動小数への適用、メソッド構文、ジェネリクス、複合代入、`wrapping_*` 呼び出しの定数畳み込み、ビルドprofileのフラグは導入しない。CIの規格行列、compactの段構成、既存helperの本文（既存のshift helperが同じ整数拡張の前提に立つ点を含む）も変更しない。

## Boundary Commitments

### This Spec Owns

- 呼び出し位置での6演算名の認識と、その引数個数・型の規則、診断、結果型の決め方。
- `WrappingPlan` の記録と、検証済みプログラムを通した公開。
- 組み込み呼び出しの評価順序候補（`ValueCandidate::WrappingCall`）。
- 折り返しhelperのC本文、名前の割り当て、呼び出しのC表現、停止入口を要求する条件への追加。
- 要件に対応するテスト、`docs/LANGUAGE_SPEC.md` と steering `tech.md` の現行仕様、roadmapの所有の読み替え。

### Out of Boundary

- 予約接頭辞の宣言名規則（`validate_reserved_name`）。本仕様は変更せず、その上に演算を載せる。
- 整数リテラルの型付け・値域検査・暗黙変換の禁止。既存の保留グループと `finalize` を使い、独自の推論器を置かない。
- 評価順序のplannerの規則と `intrinsic_sensitive` の分類。候補を1種類足すだけで、順序の決め方は変えない。
- 停止入口 `cyan_trap` の本文、bareな演算・shift・cast・浮動小数のhelperと診断。
- 名前の割り当て規則（`NameRegistry`）、preludeのinclude・typedef、診断の共通形式。
- `wrapping_shl`／`wrapping_shr` の送り先の決定。

### Allowed Dependencies

- `core-type-checking-and-inference` の保留グループ（`TypeResult::PendingInt`、`finalize`、`finalize_operand`）と `eval_integer_const`。
- `checked-integer-arithmetic` の停止入口とゼロ除数の診断（`report_zero_divisor` の文面）。
- `expression-evaluation-order` の値候補、plannerのCall分岐、`OrderedValues` による実引数の順序化。
- `c-target-name-safety` の `NameRegistry`、`bitwise-logic-operators` の符号復元の式とarith harnessの集約行。
- 既存Rust標準ライブラリ、C99以降の `<stdint.h>` の固定幅型と限界マクロ、既存のPowerShell runner。新しいcrate、ヘッダ、runtimeライブラリは追加しない。

依存の向きは types → semantic（typing → evaluation）→ validated → cnames → codegen に限る。codegenとcnamesはsemanticの内部を直接参照せず、`ValidatedProgram` の公開メソッドだけを使う。

### Revalidation Triggers

- `finalize` の検査順（リテラル→shift量→演算の検査→記録）を変える場合は、`wrapping_neg` の診断件数と位置を再検証する。
- `ValueCandidate` の消費規則やplannerの件数検査を変える場合は、組み込み呼び出しの候補が1件であることを再検証する。
- 名前の割り当て順や `needs_trap` の条件を変える場合は、既存91 snapshotの一致と、停止しない演算だけのプログラムに停止入口が出ないことを再検証する。
- helperの符号復元の式、u64の前提、符号なし演算の強制を変える場合は、C規格上の範囲証明と8整数型の値検証をやり直す。

## Architecture

### Existing Architecture Analysis

処理は Lexer → Parser → 意味解析（型付け→評価順序計画）→ `ValidatedProgram` → `CNames` → `CodeGenerator` の一方向である。`ident(args)` は既に `Expression::Call` になり、`type_call` が `resolve_callee` で呼び出し先を引く。`ArithmeticTable` は式全体のspanをkeyに、checked・float・bitwiseの計画を別々の列で持つ。評価順序のplannerは呼び出しspanの値候補を引いて実引数を順序化し、codegenは式の種類で分岐する前にその計画を消費する。

本設計は `~` と二項bitwiseと同じハイブリッド方式を採る。既存の型付け・計画表・命名・helper出力の仕組みへ、組み込み呼び出し専用の分岐と計画列を足す。`CheckedOp` の意味は拡張しない。

### Architecture Pattern & Boundary Map

```mermaid
graph LR
    Parser --> Recognition
    Recognition --> WrappingTyping
    WrappingTyping --> PendingGroup
    PendingGroup --> PlanTable
    WrappingTyping --> PlanTable
    WrappingTyping --> OrderCandidate
    PlanTable --> ValidatedProgram
    OrderCandidate --> Planner
    Planner --> ValidatedProgram
    ValidatedProgram --> WrappingNames
    ValidatedProgram --> WrappingLowering
    WrappingNames --> WrappingLowering
    WrappingLowering --> WrappingHelper
    WrappingHelper --> CSource
    WrappingLowering --> CSource
```

図はデータの流れを表す。`Recognition`、`WrappingTyping`、`PendingGroup` は `src/semantic/typing.rs`、`OrderCandidate` と `Planner` は `src/semantic/evaluation.rs`、`WrappingNames` は `src/cnames.rs`、`WrappingLowering` は `src/codegen.rs`、`WrappingHelper` は新しい `src/codegen/wrapping.rs` にある。

- 選んだ方式: 組み込み呼び出し＋独立した計画列。理由は [research.md](research.md) の Architecture Pattern Evaluation。
- 維持する既存の仕組み: 呼び出し先の解決順、保留グループ、`finalize` による一括記録、plannerのCall分岐、`OrderedValues`、使用計画だけの名前割り当てとhelper出力。
- 新しい構成要素: 組み込み呼び出しの型付け関数1つ、計画型2つ、値候補1種類、helper生成関数1つ、名前の束1種類。それ以外の抽象化は置かない。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler | 既存Rust、edition 2024 | 認識・型付け・計画・C生成 | Cargoの依存は変えない |
| Target | 既存の標準C99以上 | `static inline` helper、`<stdint.h>` の固定幅型と限界マクロ | preludeは変えない |
| Validation | 既存のPowerShell 7、gcc／clang | E2E、snapshot、arith harness、規格別の追加確認 | ローカルはgcc 16.2.0／clang 22.1.8、CIはGCC 14／Clang 18 |

## File Structure Plan

### Directory Structure

```text
src/codegen/wrapping.rs                                         # 新規: 折り返しhelperのC本文の生成
tests/wrapping_checks.rs                                        # 新規: compile APIでの受理・診断・生成形・名前の衝突
tests/e2e/cases/87_wrapping_operations.cyan                     # 新規: 6演算の値、型の決まり方、MIN / -1
tests/e2e/cases/88_wrapping_div_zero_trap.cyan                  # 新規: wrapping_divのゼロ除数で停止
tests/e2e/cases/89_wrapping_rem_zero_trap.cyan                  # 新規: wrapping_remのゼロ除数で停止
tests/e2e/cases/90_wrapping_left_trap_precedes_right_spin.cyan  # 新規: 入れ子を含む左→右の評価
tests/snapshot/expected/87_wrapping_operations.c                # 新規: 対応する期待C（88〜90も同じ）
.kiro/specs/explicit-wrapping-operations/verification/          # 新規: 規格別の追加確認とfeature検証の記録
```

fixtureの番号は基準版での予定である。実装時に同じ番号があれば次の未使用番号を使う。

### Modified Files

| Path | Component | 責務と変更 |
|---|---|---|
| `src/types.rs` | PlanTable | `WrappingOp` と `WrappingPlan` を追加する |
| `src/semantic/typing.rs` | Recognition, WrappingTyping, PendingGroup, PlanTable | `resolve_callee` の戻り値を `Callee` にし、6演算名の分岐を置く。`type_call` へ期待型を渡す。`type_wrapping_call` を追加する。`PendingIntOp`／`FinalizedIntOp` に変種を足し、`finalize` に `wrapping_neg` の検査と記録を加える。`ArithmeticTable` に計画列と整合性検査を足す。単体テストを追加する |
| `src/semantic/evaluation.rs` | OrderCandidate | `ValueCandidate::WrappingCall` と `value_operands` の分岐を追加する。plannerのCall分岐と `intrinsic_sensitive` は変えない |
| `src/semantic.rs`, `src/validated.rs` | PlanTable | 計画の読み出し口と、整合性検査の `debug_assert` を追加する |
| `src/cnames.rs` | WrappingNames | 使用計画のhelper名と共有の仮引数名を、既存の割り当てを全て終えた後に割り当てる |
| `src/codegen.rs` | WrappingLowering | 呼び出し分岐で計画があればhelper名を出す。`// Wrapping Helpers` 節を出力し、div/remの計画を `needs_trap` に加える |
| `src/codegen/tests.rs` | WrappingValidation | helper本文の完全一致と構造検査、負の対照、arith harnessの44 helperと値・停止の行 |
| `.gitattributes` | WrappingValidation | `verification/` 配下をLFに固定する |
| `docs/LANGUAGE_SPEC.md` | Documentation | 「宣言名の予約」の未実装の記述を更新し、演算子の節に折り返し演算の小節を加える |
| `.kiro/steering/tech.md` | Documentation | Reserved Overflow Operations と Integer Overflow を実装済みの状態へ更新し、arith harness・E2E・snapshotの件数を同期する |
| `.kiro/steering/roadmap.md` | Documentation | Specs節へ本仕様を加え、Superseded Ownership の2行を更新し、`wrapping_shl`／`wrapping_shr` の読み替え行を加える |

`src/lexer.rs`、`src/parser.rs`、`src/ast.rs`、`src/creserved.rs`、`src/codegen/arithmetic.rs`、`src/codegen/bitwise.rs`、`tests/reserved_overflow_names.rs`、既存の91 snapshot、`tests/run_compact.ps1`、`.github/workflows/ci.yml` は変更しない。これらの変更が必要になった場合は、責務と出力の互換性を評価し直す。

## System Flows

```mermaid
flowchart TD
    Call --> Resolve
    Resolve --> LocalBinding
    Resolve --> RejectedDecl
    Resolve --> BuiltinName
    Resolve --> Missing
    BuiltinName --> ArityCheck
    ArityCheck --> TypeArguments
    TypeArguments --> Lift
    TypeArguments --> Finalize
    Lift --> ZeroDivisor
    ZeroDivisor --> PushPendingOp
    Finalize --> IntegerCheck
    IntegerCheck --> ZeroDivisor2
    ZeroDivisor2 --> SameType
    SameType --> RecordPlan
    PushPendingOp --> Candidate
    RecordPlan --> Candidate
    Candidate --> GroupFinalize
    GroupFinalize --> RecordPlan
```

- 局所束縛・拒否済み宣言・未定義の扱いは既存のまま。組み込み名は拒否済み宣言の後、未定義の前で判定する。
- `Lift` は、期待型が無く、全ての実引数が保留整数の場合だけ通る。ゼロ除数は持ち上げる前に検査する。
- 持ち上げた演算は外側の文脈で確定するとき（`GroupFinalize`）に計画が記録される。それ以外はその場で記録する。
- 候補は、型付けが成功した呼び出しにつき1件だけ積む。診断があれば評価順序の計画とC生成へ進まない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1 | 6演算を関数呼び出しの構文で受理 | Recognition, WrappingTyping | `Callee`, `type_wrapping_call` | 解決→型付け |
| 1.2 | 8整数型、`wrapping_neg` は符号付き4型 | WrappingTyping | `WrappingPlan` | 型付け→記録 |
| 1.3, 1.4 | 同じ整数型の引数、結果はその型 | WrappingTyping | `type_wrapping_call` | 型付け |
| 1.5 | リテラルは文脈、もう一方の引数、`i32` の順 | WrappingTyping, PendingGroup | 期待型の供給、持ち上げ、`finalize` | Lift／Finalize |
| 1.6, 1.7, 1.8 | 整数以外・異なる型・引数個数の診断 | Recognition, WrappingTyping | 診断表 | IntegerCheck, SameType, ArityCheck |
| 1.9 | 符号なしの `wrapping_neg` の診断 | WrappingTyping, PendingGroup | `finalize` の演算検査 | Finalize／GroupFinalize |
| 1.10 | 値としての参照の診断 | 既存の名前解決 | ``undefined variable`` | 既存経路 |
| 1.11, 1.12 | 他の `wrapping_*` と `checked_*`・`saturating_*` は未定義 | Recognition | 6名との完全一致 | Missing |
| 2.1, 2.2, 2.3 | 加算・減算・乗算・符号反転の値 | WrappingHelper | `wrapping_helper` | 符号なし演算→縮約→符号復元 |
| 2.4, 2.5 | 2の補数と剰余としての折り返し | WrappingHelper, WrappingValidation | helper本文、値oracle | 同上 |
| 2.6 | 桁あふれで停止しない | WrappingHelper, WrappingLowering | `needs_trap` の条件 | 停止入口なし |
| 2.7 | profile・処理系・最適化・規格に依存しない | WrappingHelper, WrappingValidation | 範囲証明、規格別の追加確認 | 生成C→実行 |
| 3.1, 3.2, 3.3, 3.6 | 除算・剰余の値 | WrappingHelper | `wrapping_helper` | 停止検査→`MIN / -1`→C除算 |
| 3.4 | ゼロ除数で既存の停止入口から停止 | WrappingHelper, WrappingLowering | `cyan_trap`, `needs_trap` | 停止 |
| 3.5 | 定数のゼロ除数はbareと同じ診断だけ | WrappingTyping | `report_zero_divisor` の文面 | ZeroDivisor |
| 4.1, 4.2, 4.4 | 左から右へ各1回、停止後は進まない、入れ子でも同じ | OrderCandidate, WrappingLowering | `ValueCandidate::WrappingCall`, `OrderedValues` | 候補→planner→C式 |
| 4.3 | ゼロ除数の停止は両引数の評価後 | WrappingHelper, WrappingLowering | helper先頭の検査 | 引数評価→helper呼び出し→停止 |
| 4.5 | 順序と回数が処理系・最適化に依存しない | WrappingLowering, WrappingValidation | コンマ式と関数呼び出しの順序点 | 生成形→実行 |
| 5.1, 5.2, 5.3 | 未定義動作・処理系定義の変換に依存しない、Cyanの幅 | WrappingHelper, WrappingValidation | 範囲証明、本文固定、構造検査 | 生成構造検査 |
| 5.4 | C99以降に適合し、4規格で同じ結果 | WrappingHelper, WrappingValidation | 規格別の追加確認 | E2E／harness × 4規格 |
| 5.5 | `wrapping_*` を含まないソースの生成Cを変えない | WrappingNames, WrappingLowering | 空の計画で割り当て・出力なし | 既存snapshot |
| 6.1, 6.4, 6.5 | bareな演算・リテラル・定数式・構文を変えない | Recognition, WrappingTyping | 既存関数の不変 | 回帰検証 |
| 6.2 | 予約名の規則を変えない | Recognition | `Rejected` を先に判定 | 既存テスト |
| 6.3 | 既存E2Eを同じ結果で受理 | WrappingValidation | 既存E2E・snapshot | 回帰検証 |
| 7.1, 7.2, 7.3 | 言語仕様書とsteeringの更新 | Documentation | `LANGUAGE_SPEC.md`, `tech.md` | 実装の最後 |

## Components and Interfaces

| Component | Domain | Intent | Requirements | Key Dependencies | Contracts |
|---|---|---|---|---|---|
| Recognition | Semantic | 呼び出し先を組み込み演算として認識する | 1.1, 1.8, 1.11, 1.12, 6.2 | 既存の名前解決 P0 | Service |
| WrappingTyping | Semantic | 引数と結果の型を決め、計画と候補を記録する唯一の書き手 | 1.2–1.9, 3.5, 6.4 | 保留グループ P0 | Service, State |
| PlanTable | Semantic | 計画を保持し、検証済みプログラムへ公開する | 1.2, 2.x, 3.x | `ArithmeticTable` P0 | State |
| OrderCandidate | Semantic | 実引数の評価順序を既存plannerへ渡す | 4.1, 4.2, 4.4 | planner P0 | Service |
| WrappingNames | C target | helper名と仮引数名を割り当てる | 5.5 | `NameRegistry` P0 | Service |
| WrappingLowering | Codegen | 呼び出しをhelper呼び出しに置き換え、helperを出力する | 2.6, 3.4, 4.x, 5.5 | `ValidatedProgram`、`CNames` P0 | Service |
| WrappingHelper | Codegen | Cyanの幅で折り返すC本文を作る | 2.x, 3.x, 5.1–5.4 | `<stdint.h>` P0 | Service |
| WrappingValidation | Test | 契約・値・順序・互換性の証拠を作る | 2.7, 4.5, 5.x, 6.x | 既存runner P0、gcc／clang P1 | Batch |
| Documentation | Docs | 現行仕様と所有の読み替えを記す | 7.1–7.3 | なし | なし |

### Semantic

#### Recognition

| Field | Detail |
|---|---|
| Intent | 呼び出し先の解決に6演算名の分岐を加える |
| Requirements | 1.1, 1.8, 1.11, 1.12, 6.2 |

**Responsibilities & Constraints**
- 解決順は、局所束縛、拒否済み宣言（`GlobalLookup::Rejected`、診断なし）、組み込み演算名、未定義（``undefined function `{name}` ``）、利用者関数。`tests/reserved_overflow_names.rs:87-110` は、この順序のもとで診断が1件になることを確かめている。
- 組み込み演算名は `wrapping_add`、`wrapping_sub`、`wrapping_mul`、`wrapping_neg`、`wrapping_div`、`wrapping_rem` との完全一致で判定する。接頭辞では判定しない。他の `wrapping_*`、`checked_*`、`saturating_*` は今までどおり未定義の関数になる。
- 演算名と `WrappingOp` の対応表は意味解析の1か所だけが持つ。
- 引数個数が違えば利用者関数と同じ文面を呼び出し名の位置に報告し、`Callee::Unresolved` を返す。実引数は既存の未解決経路と同じく期待型なしで型付けし、内部の誤りを報告する。

**Contracts**: Service [x]

```rust
enum Callee {
    Function(FunctionSignature),
    Wrapping(WrappingOp),
    /// 診断済みの呼び出し先、または診断を出さない拒否済み宣言
    Unresolved,
}

fn resolve_callee(name: &Identifier, argument_count: usize, cx: &mut TypingContext<'_>) -> Callee;

fn type_call(
    call: Span,
    function: &Expression,
    arguments: &[Expression],
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult;
```

- `Callee::Wrapping(op)` の場合、`type_call` は実引数の型付けを含めて `type_wrapping_call` へ委ね、仮引数の型を期待型として渡す既存の実引数の処理は通らない。
- 事後条件: `Callee::Function` と `Callee::Unresolved` の扱いは変えない。`type_call` に加えた期待型は `Callee::Wrapping` の経路だけが使う。

#### WrappingTyping

| Field | Detail |
|---|---|
| Intent | 組み込み呼び出しの型を決め、計画・保留演算・評価順序候補を記録する |
| Requirements | 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.9, 3.5, 6.4 |

**Contracts**: Service [x] / State [x]

```rust
fn type_wrapping_call(
    call: Span,
    callee: &Identifier,
    op: WrappingOp,
    arguments: &[Expression],
    expectation: Expectation<'_>,
    cx: &mut TypingContext<'_>,
) -> TypeResult;
```

二項（add・sub・mul・div・rem）の手順:

1. 期待型が整数型なら、それを両方の実引数へ供給する。それ以外は供給しない。
2. 両方の実引数を `type_expression` で型付けする。どちらかが `Poisoned` なら診断を重ねずに `Poisoned` を返す。
3. 供給が無く、両方が保留整数なら持ち上げる。div・remで右引数が整数定数式の0なら、bareな `/`・`%` と同じ文面（`division by zero`／`remainder by zero`）を右引数の位置に報告して `Poisoned` を返す。そうでなければ両グループを合流し、演算 `(call, PendingIntOp::Wrapping(op))` を保留グループに加え、評価順序の候補を記録して保留整数を返す。
4. それ以外は、保留側の引数を、もう一方の引数の既知の整数型、無ければ供給された型、無ければ `i32` で確定させる。もう一方の引数の型が整数でなければ、その型は使わない。
5. 実引数を左から順に検査し、整数型でなければ ``{name}` does not accept `{ty}` `` をその引数の位置に報告する。1件でもあれば `Poisoned`。`Unit`、`bool`、浮動小数、構造体、配列のいずれもここで拒否する。
6. div・remのゼロ除数を手順3と同じ文面・位置で検査する。
7. 両方の型が違えば ``expected `{left}`, found `{right}` `` を右引数の位置に報告する。暗黙変換はしない。
8. 計画 `WrappingPlan{op, width, signed}` を呼び出しspanに記録し、評価順序の候補を記録して、その整数型を返す。

単項（`wrapping_neg`）の手順:

1. 供給は二項と同じ。実引数を `type_expression` で型付けし、`Poisoned` なら `Poisoned`。
2. 供給が無く保留整数なら、`(call, PendingIntOp::WrappingNeg{operand: 実引数のspan})` を保留グループに加え、評価順序の候補を記録して保留整数を返す。
3. それ以外は `finalize_operand` で確定させる。値域の診断が出れば `Poisoned`。
4. 整数型でない、または符号なし整数型なら ``wrapping_neg` does not accept `{ty}` `` を実引数の位置に報告して `Poisoned`。
5. 計画と評価順序の候補を記録し、その型を返す。

**保留グループの確定（`TypeResult::finalize`）**

既存の検査（負リテラル・値域の検査、リテラルが全て収まる場合だけのshift量の検査）の後、記録の前に、積んだ順に全ての `WrappingNeg` を調べる。確定先が符号なし型なら、各 `WrappingNeg` について ``wrapping_neg` does not accept `{ty}` `` をその `operand` の位置に報告する。ただし、この確定で既に出した診断（値域や負リテラルの診断、先に報告した内側の `WrappingNeg`）がその `operand` の内側にあれば、重ねて報告しない。診断が1件でもあれば何も記録せずに確定を失敗させる。成功した場合は `FinalizedIntOp::Wrapping(op)` を `WrappingPlan` として記録する。

この規則で、保留の経路の診断は即時の経路と一致する。

| 式（確定先 `u8`） | 診断 |
|---|---|
| `wrapping_neg(1)` | `wrapping_neg` の1件 |
| `wrapping_add(wrapping_neg(1), wrapping_neg(2))` | 各 `wrapping_neg` の2件 |
| `wrapping_neg(wrapping_neg(1))` | 内側の1件 |
| `wrapping_neg(300)` | 値域の1件 |
| `wrapping_add(wrapping_neg(300), wrapping_neg(2))` | 値域の1件と、2番目の `wrapping_neg` の1件 |

```rust
pub(crate) enum PendingIntOp {
    // 既存の変種は変更しない
    Wrapping(WrappingOp),          // add・sub・mul・div・rem
    WrappingNeg { operand: Span }, // 符号なしへ確定したときの診断位置
}

enum FinalizedIntOp {
    // 既存の変種は変更しない
    Wrapping(WrappingOp),
}
```

- 事前条件: 呼び出し先が `Callee::Wrapping(op)` に解決され、引数の個数が `op` の引数個数と一致する。
- 事後条件: 成功したプログラムでは、組み込み呼び出しのspanごとに `WrappingPlan` がちょうど1件あり、そのspanは checked・float・bitwise の計画に属さない。値候補もちょうど1件ある。持ち上げる経路は保留グループに演算を加えるだけで、計画を記録しない。
- 不変条件: `eval_integer_const` と `innermost_numeric_literal` は変えない。組み込み呼び出しは整数定数式にならないため、`1 / wrapping_sub(1, 1)` や `1i8 << wrapping_add(4i8, 4i8)` は受理され、既存の実行時検査に進む。
- 結果型の決まり方はbareな演算と同じになる。`wrapping_add(1, 2) + 3u64` はu64、`wrapping_add(wrapping_add(1, 2), x)` と `wrapping_add(1, 2) == x`（x: u8）はu8、`let w = wrapping_add(1, 2);` はi32。期待型がある場合は持ち上げず、`let z: u64 = wrapping_add(1, 2) + 3u8;` はbareな `(1 + 2) + 3u8` と同じく型の不一致になる。

#### PlanTable

**Contracts**: State [x]

```rust
// src/types.rs
pub enum WrappingOp { Add, Sub, Mul, Neg, Div, Rem }

pub struct WrappingPlan {
    pub op: WrappingOp,
    pub width: IntWidth,
    pub signed: bool,
}

// ArithmeticTable -> SemanticModel -> ValidatedProgram で同じ読み出し契約
fn wrapping_plan_at(&self, site: Span) -> Option<&WrappingPlan>;
fn wrapping_operation_sites(&self) -> &[(Span, WrappingPlan)];
fn wrapping_sites_are_well_formed(&self) -> bool; // ArithmeticTableだけ
```

- `ArithmeticTable` に `wrapping_entries: Vec<(Span, WrappingPlan)>` を加える。新しい表のownerは作らない。書き手は意味解析だけで、確定後は読み取り専用。
- `WrappingPlan` は整数以外の型を表せない。`Neg` と `signed: false` の組は作られない（型付けが拒否する）。
- 整合性検査は、同じspanの重複と、checked・float・bitwiseの列との重なりが無いことを確かめる。`semantic.rs` の既存の `debug_assert` の隣で呼ぶ。

#### OrderCandidate

**Contracts**: Service [x]

```rust
pub(super) enum ValueCandidate {
    // 既存の変種は変更しない
    /// 実引数の型は、親siteのWrappingPlanから引き直す
    WrappingCall { arguments: Vec<Span> },
}
```

- `value_operands` は `wrapping_plan_at(site)` の型で、全ての実引数の `TypedOperand` を作る。計画が無ければ意味解析の事後条件違反としてpanicする。
- plannerのCall分岐は候補の種類を区別せず、`values()` から実引数を得る。`intrinsic_sensitive` は全ての呼び出しを停止しうるものとして扱ったままにする。停止しない演算の呼び出しにも一時変数が付きうるが、順序は保たれる。
- 診断があれば計画を作らないため、持ち上げた呼び出しの候補が確定に失敗した呼び出しを指すことはない。

### C target

#### WrappingNames

**Contracts**: Service [x]

```rust
pub(crate) struct WrappingHelperNames {
    pub function: String,
    pub value: String,         // 二項の左引数、wrapping_negの唯一の引数
    pub right: Option<String>, // wrapping_negだけNone
    pub bits: String,
}

fn wrapping_helper_names(&self, plan: &WrappingPlan) -> &WrappingHelperNames;
fn wrapping_helpers(&self) -> impl Iterator<Item = (&WrappingPlan, &WrappingHelperNames)>;
```

- 既存の名前（bitwiseを含む）を全て割り当てた後に、使用計画がある場合だけ割り当てる。計画が空ならレジストリを一度も呼ばない。
- 共有の仮引数名 `cyan_wrapping_value`、`cyan_wrapping_rhs`、`cyan_wrapping_bits` を1回ずつ受け取り、全helperで共有する。bitwiseと同じ規約である。
- 計画は重複を除き、演算（Add、Sub、Mul、Neg、Div、Rem）、符号付き→符号なし、幅8→16→32→64の順に並べ、基底名 `cyan_wrapping_{op}_{type}`（例: `cyan_wrapping_add_i32`）で関数名を割り当てる。名前の衝突の回避と、移植できる識別子の長さの制限は、既存のallocatorが担う。codegenへのhelper一覧もこの順で渡す。
- 組み込み呼び出しのsite用一時変数は作らない。順序化は評価順序計画が担い、legacyの二項site一時変数の収集へは加えない。

### Codegen

#### WrappingLowering

**Contracts**: Service [x]

- 呼び出し分岐: 呼び出しspanに `WrappingPlan` があれば、利用者関数名の代わりにhelper名を出し、`helper(args)`（`CExprForm::Postfix`）とする。実引数は既存の呼び出しと同じく `AssignmentValue` 文脈で、評価順序計画の置換を通して出力する。`OrderedValues` の消費位置は変えない。
- helperの出力: 使われたhelperだけを `// Wrapping Helpers` 見出しの下に、`// Bitwise Helpers` の後、構造体定義の前へ出す。空なら見出しも空行も出さない。
- 停止入口: `needs_trap` の既存条件に「div・remの計画がある」を加える。add・sub・mul・negだけのプログラムには停止入口を出さない（使われない `static` 関数は `-Werror=unused-function` で失敗するため）。

#### WrappingHelper

**Contracts**: Service [x]

```rust
pub(super) fn wrapping_helper(
    plan: &WrappingPlan,
    names: &WrappingHelperNames,
    trap: Option<&str>, // div・remだけSome
) -> String;
```

出力は型付きの `static inline` 関数で、入力と戻り値はCyanの整数型Tである。UはTと同じ幅の符号なしtypedef、Sは符号付きのT、Wは幅を表す。式中の `value`／`rhs`／`bits`／`trap` は説明用で、実際の出力は割り当て済みの名前を使う。

| 演算 | W bitの結果bitsを得るC式 |
|---|---|
| Add | `(U)(0u + (u64)value + (u64)rhs)` |
| Sub | `(U)(0u + (u64)value - (u64)rhs)` |
| Mul | `(U)(1u * (u64)value * (u64)rhs)` |
| Neg | `(U)(0u - (u64)value)` |

符号なしのTはこのbitsを返す。符号付きのSは、bitsを `U bits` に受けてから既存helperと同じ式で符号を戻す。

```c
U bits = (U)(0u + (u64)value + (u64)rhs);
if (bits <= (U)INTW_MAX) { return (S)bits; }
return (S)(bits - (U)INTW_MAX - 1) + INTW_MIN;
```

除算と剰余は次の形にする。符号なしのTには2行目が無い。

```c
if (rhs == 0) { trap(); }
if (value == INTW_MIN && rhs == -1) { return value; }   // 剰余は return 0;
return (T)(value / rhs);                                // 剰余は value % rhs
```

**値とC規格上の不変条件**

1. 符号付きの値からu64への変換は2^64を法とする変換であり、下位W bitはCyanの2の補数モデルに一致する（N1570 6.3.1.3p2）。符号付きの値どうしを直接加減乗算しない。
2. 加算と減算は `0u +`、乗算は `1u *`、符号反転は `0u -` を左端に置くため、u64の値が整数拡張で `int` になった場合でも、通常の算術変換で `unsigned int` へ変換され、演算は符号なしで行われる（6.3.1.1p2、6.3.1.8）。u64が拡張されない場合は `0u`／`1u` がu64へ変換される。いずれの場合も演算は2^P（P ≥ 64）を法として定義され、オーバーフローしない（6.2.5p9）。
3. Uへの変換は2^Wを法とする。2^Wは2^Pを割り切るので、結果は数学的な値と2^Wを法として合同な、Uで表せる唯一の値になる（要件2.2、5.3）。8／16／32bitでも、Cの整数拡張後の幅ではなくCyanの幅で折り返す。`u8`〜`u64` はpreludeで `uint8_t`〜`uint64_t` の別名であり、パディングビットを持たない（7.20.1.1）。
4. 符号の復元は既存helperと同じ範囲内の計算である。負側では `bits - (U)INTW_MAX - 1` が0からINTW_MAXまでなのでSへの変換は範囲内で、INTW_MINとの和はINTW_MINから−1に収まる。Sが整数拡張を受けても、同じ符号でより高いrankの `int` はSの範囲を含む。
5. 除算・剰余は、ゼロ除数を停止させ、符号付きの `MIN / -1` を値で返した後に残る組合せでは、拡張後の型でも商が表現でき、結果はTに収まる。C99以降は0方向への切り捨てを規定する（6.5.5p6）。i8・i16でも `-128 / -1` は `int` で128になり、Tへ戻す変換が範囲外になるため、`MIN / -1` の分岐は全ての符号付き幅に置く。
6. 停止入口は既存の `cyan_trap` で、bareな `/` と `%` と同じである。helperは両引数を値として受け取った後に検査するため、停止は両引数の評価後、演算の前に起こる（要件3.4、4.3）。

根拠はWG14 N1570の6.2.5、6.2.6.2、6.3.1.1、6.3.1.3、6.3.1.8、6.5.5、7.20.1.1。既存helperの出力を変える共通化はしない。

### Test

#### WrappingValidation

**Contracts**: Batch [x]

既存の `cargo test`、arith harness（`tests/arith/run_arith.ps1`）、E2E（`tests/e2e/run_e2e.ps1`）、snapshot（`tests/snapshot/run_snapshot.ps1`）の引数・終了コード・集計の契約を維持する。専用runner、compact段、環境変数、CIの変更は作らない。

- **helperの本文固定（5.1–5.3）**: `src/codegen/tests.rs` に44 helper（add・sub・mul・div・remの5演算×8型と、negの符号付き4型）の本文の完全一致テストを置く。期待値は本書の固定形から組み立て、productionの生成関数や `integer_name` を流用しない。割り当て済みの名前を渡し、その名前だけが使われることも確かめる。
- **構造検査と負の対照（5.1、5.2）**: add・sub・mul・negの本文で、演算がu64への変換と `0u +`／`0u -`／`1u *` から始まること、Tどうしの加減乗算が無いこと、符号付きへの変換が範囲内の復元式だけであることを検査する。`0u +`／`1u *` を外した本文、u64への変換を外した本文、`MIN / -1` の分岐を外した本文を負の対照とし、これらは値テストを通りうるが、構造検査で失敗することを確かめる。
- **値（2.1–2.5、3.1–3.3、3.6）**: arith harnessにhelper 44個を加え、helperは92から136になる。期待値は各幅の原始型に対するRustの `wrapping_add` などから作り、C本文の式を複製しない。代表値・境界値（0、±1、最小値、最大値、符号bit、交互bit）の直接行に加え、i8／u8の全入力対を集約行で検査する。div・remはゼロ除数の停止行（テスト用trap）と、`MIN / -1` を含む非停止行の両方を要求し、add・sub・mul・negは非停止行だけを要求する。helper数と描画後の `static inline` 数、calleeごとの停止・非停止の行の検査、集約関数の数のassertを更新し、`tech.md` のhelper数と行数も同じ変更で揃える。
- **規格と処理系（2.7、4.5、5.4）**: 4規格（C99、C11、C17、C23）× gcc／clang × O0／O2 の16構成で、`*_wrapping_*` のE2Eとarith harnessを既存runnerの `-Std` で実行し、`verification/` に記録する。C11／C23は既存CIの全件行列にも含まれる。

```powershell
foreach ($compiler in @('gcc', 'clang')) {
    foreach ($standard in @('c99', 'c11', 'c17', 'c23')) {
        foreach ($optimization in @('O0', 'O2')) {
            & ./tests/e2e/run_e2e.ps1 -Compiler $compiler -Filter '*_wrapping_*' -Std $standard -Opt $optimization
            if ($LASTEXITCODE -ne 0) { throw "E2E failed: $compiler $standard $optimization" }
        }
    }
}
& ./tests/arith/run_arith.ps1 -Std c99,c11,c17,c23
if ($LASTEXITCODE -ne 0) { throw 'arith harness failed' }
```

## Data Models

### Domain Model

`WrappingPlan` は演算・幅・符号だけを持つ値オブジェクトで、式の同一性は既存の `Span`（呼び出し式の全体）で表す。同じ計画は複数のsiteに属しうる。helperは計画ごとに1個、共有の仮引数名は全helperで1組である。リテラル自身の位置、実引数の位置、呼び出しの位置を混同しない。

### Logical Data Model

`ArithmeticTable.wrapping_entries` は意味解析だけが追記し、確定後は読み取り専用である。同じsiteの重複登録は整合性検査で検出する。保留グループは既存の確定単位を使い、組み込み呼び出し専用の合流やキャッシュを設けない。永続化、外部API、データ移行は無い。

## Error Handling

全ての診断は既存の `Diagnostic{message, span}` で報告し、診断があればCを出力しない。

| 状況 | 文面 | 位置 | 要件 |
|---|---|---|---|
| 整数でない引数（`bool`、`f32`、`f64`、構造体、配列、`Unit`） | ``wrapping_add` does not accept `f64` `` | その引数 | 1.6 |
| 両引数の整数型が違う | ``expected `i32`, found `u8` `` | 右引数 | 1.7 |
| 引数個数が違う | ``wrapping_add` takes 2 argument(s) but 1 were supplied`` | 呼び出し名 | 1.8 |
| `wrapping_neg` の引数が符号なし | ``wrapping_neg` does not accept `u8` `` | 引数 | 1.9 |
| 演算名を値として参照 | ``undefined variable `wrapping_add` ``（既存） | 識別子 | 1.10 |
| 対象外の `wrapping_*`、`checked_*`、`saturating_*` | ``undefined function `wrapping_shl` ``（既存） | 呼び出し名 | 1.11, 1.12 |
| 定数のゼロ除数 | `division by zero`／`remainder by zero`（既存） | 右引数 | 3.5 |

- 引数の内部で既に診断された場合（`Poisoned`）は、呼び出しの位置で診断を重ねない。
- リテラルの値域の診断は、型の検査より先に出る既存の順序のままにする。`wrapping_add(300, x)`（x: u8）は ``` `300` does not fit in `u8` ``` だけになる。
- 計画の無い組み込み呼び出しがcodegenに届くことは、意味解析の事後条件違反である。値候補の解決でpanicし、Cの未宣言関数の呼び出しへ黙って落とさない。

## Testing Strategy

### Unit Tests

- **Recognition（1.1、1.8、1.11、1.12、6.2）**: 6名の受理、引数個数の診断、`wrapping_shl`・`wrapping_foo`・`checked_add`・`saturating_add` の未定義、拒否済み宣言と、予約名で拒否済みの局所束縛を呼んだときに診断が出ないことを確かめる。
- **WrappingTyping（1.2–1.7、1.9、3.5）**: 8整数型での受理と計画の幅・符号、整数以外の6種の拒否、異なる整数型、WrappingTypingの節の最後の項目にある保留の例、注釈付き `let`・配列リテラルの要素・`return`・利用者関数の実引数での確定、`wrapping_neg` の符号なし拒否（WrappingTypingの表の5例を、即時と保留の両経路で同じ文面・位置・件数になることを含めて）、`wrapping_div(1, 0)` と `wrapping_div(x, 0)` の診断が1件だけであることを確かめる。
- **PlanTable・OrderCandidate（4.1、4.4）**: 呼び出しごとに計画と候補がちょうど1件であること、整合性検査、入れ子の呼び出しで内側から確定することを確かめる。
- **定数式の範囲（6.4）**: `eval_integer_const` が組み込み呼び出しに `None` を返すことと、`1 / wrapping_sub(1, 1)`・`1 % wrapping_sub(1, 1)`・`1i8 << wrapping_add(4i8, 4i8)`・`(wrapping_add(127i16, 1i16)) as i8` が受理され、既存の検査計画が残ることを確かめる。
- **WrappingHelper（5.1–5.3）**: WrappingValidationの本文固定・構造検査・負の対照。

### Integration Tests

- **compile API（`tests/wrapping_checks.rs`）**: 診断の文面と位置、C出力の有無、helperが使われた計画の分だけ出ること、add・sub・mul・negだけなら `cyan_trap` が出ないこと、div・remがあれば出ること、利用者が `cyan_wrapping_add_i32` などを宣言した場合に衝突を避けた名前になること、生成Cの関数本文で実引数が記述順に1回ずつ現れることを確かめる。
- **評価順序（4.1–4.4）**: 生成形を直接検査し、副作用のある実引数がコンマ式で左から順に確定することと、入れ子でも各段で同じであることを固定する。ゼロ除数の検査がhelperの内部にあり、helper呼び出しより前に引数の評価が終わることは、Cの関数呼び出しの順序点とこの生成形で保証する。

### E2E and Regression Tests

- `87_wrapping_operations.cyan`: 6演算を代表的な型で計算し、要件2.4・2.5・5.3の例、`MIN / -1`、0方向への丸め（`-7 / 2`、`-7 % 2`、`7 / -2`、`7 % -2`）、保留の型の決まり方を照合する。全て一致すれば0を返す。
- `88_wrapping_div_zero_trap.cyan`、`89_wrapping_rem_zero_trap.cyan`: 実行時の0（関数の戻り値）で停止する。
- `90_wrapping_left_trap_precedes_right_spin.cyan`: 左引数のbare演算が停止し、右引数の無限ループへ進まないことを、入れ子の呼び出しでも確かめる。順序が逆なら5秒の時間切れで失敗する。
- 既存91 snapshotを更新せずバイト単位で一致させ、新しいsnapshotだけを追加する（5.5、6.3）。標準検証セット（`tests/run_compact.ps1`）で既存の型検査・算術・shift・bitwise・評価順序の検証を再実行する（6.1、6.4）。
- 文書（7.1–7.3）は実装の最後に、本書の診断表・helperの意味と照合して更新する。

## Implementation Readiness

共有型とhelper、計画の公開、名前、C生成を先に用意し、呼び出しの認識と型付けを最後に有効にする。意味解析だけが組み込み呼び出しを受理し、C生成が計画を読まない途中の状態を作らないためである。その後に検証資産と文書を整える。`src/semantic/typing.rs`、`src/cnames.rs`、`src/codegen.rs` は、同じファイルを複数のタスクで同時に編集しない。新しいhelperを出さない入力のsnapshot一致を、統合時の条件とする。

要件の未解決の判断は無い。`int` が64bitを超える処理系はローカルのgcc／clangでは検証できないため、上記の範囲証明と本文固定・構造検査で保持する。テストの件数や試作の成功は、設計の承認やfeatureの完了を意味しない。

## Supporting References

- [requirements.md](requirements.md) — 承認済み要件43項目
- [research.md](research.md) — 調査記録、方式の比較、設計判断、リスク
- [workflow-delegation.md](workflow-delegation.md) — 承認を後回しにして進める委任の範囲
- [WG14 N1570](https://www.open-std.org/JTC1/SC22/WG14/www/docs/n1570.pdf) — 整数の拡張・変換・算術の一次資料
