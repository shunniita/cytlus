# Design Document

## Overview

本機能は、C生成の外部契約と生成結果を変えずに、unit test、整数変換helper、検査付き整数演算helper、hosted停止入口を別々のsource fileへ移す。保守者は変更理由ごとに狭い差分をレビューでき、後続のC target fidelityとshift演算が一つの巨大な変更単位へ集中することを避けられる。

`src/codegen.rs`は引き続き`CodeGenerator`、出力順序、出力buffer、`CNames`、整数型の共有補助関数を所有する。新しい子moduleは既存の純粋な文字列生成処理だけを所有し、公開API、意味判断、名前割当、将来用backend抽象は追加しない。

### Goals

- 生成C、診断、CLI/library契約、実行結果を基準実装と一致させる。
- test、cast、checked arithmetic、hosted runtimeを個別にレビューできるsource fileへ分ける。
- 各段階を既存の検証入口で確認し、回帰の混入箇所を限定する。

### Non-Goals

- Cyanの構文、型検査、数値意味論、build profileを変更しない。
- freestanding handler、shift、C target fidelityを実装しない。
- 宣言子、式、文を追加分割せず、外部crateや公開拡張点も追加しない。

## Boundary Commitments

### This Spec Owns

- `codegen`内部の物理的なsource file境界。
- test module pathと既存private test利用経路の維持。
- cast、checked arithmetic、hosted trapの文字列生成実装の配置。
- code変更前の基準commit・基準検証集合・完全ログと、段階的な検証記録。

### Out of Boundary

- semanticが所有する`ArithmeticPlan`、`CastPlan`、受理・拒否判断。
- `CNames`が所有するC識別子の割当規則。
- build profile、freestanding環境、shift演算、C target fidelityの挙動。
- declarator、expression、statement生成の追加分割。

### Allowed Dependencies

- 親`codegen`は既存のsemantic、`cnames`、`creserved`、AST契約をそのまま利用する。
- `casts`は`CastPlan`、`integer_name`、親の整数幅・符号補助だけを利用する。
- `arithmetic`は`ArithmeticPlan`、`CheckedOp`、`integer_name`、親の整数幅・符号補助だけを利用する。
- `runtime`は`creserved::RUNTIME_DEPENDENCIES`だけを利用する。
- `tests`は親moduleで従来見えていたprivate項目と標準libraryだけを利用する。

### Revalidation Triggers

- `CodeGenerator::new`または`generate`のsignatureや出力順序を変える場合。
- helper引数、helper名の割当、`ValidatedProgram`からの依存方向を変える場合。
- trapの依存関数、停止方法、hosted/freestanding選択を変える場合。
- arithmetic runnerが指定するtest pathまたは標準検証入口を変える場合。

## Architecture

### Existing Architecture Analysis

semanticが型と演算計画を確定し、`ValidatedProgram`を通じてcodegenへ渡す。`CodeGenerator`は一つの`CNames`と出力bufferを持ち、必要性を判定してtrap、cast helper、arithmetic helperを決定的な順序で出力する。今回移す4つの責務のうちproduction helperは状態を持たず、入力からC文字列を返すため、所有状態を新設せずに子module化できる。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    L[compiler library] -->|ValidatedProgram| P[codegen.rs\nCodeGenerator / order / CNames]
    P --> C[casts.rs\nrange checks / cast helper]
    P --> A[arithmetic.rs\nchecked helper]
    P --> R[runtime.rs\nhosted trap entry]
    T[codegen/tests.rs] -. private test access .-> P
    T -. helper verification .-> C
    T -. helper verification .-> A
    T -. helper verification .-> R
    P --> O[generated C]
```

- **Selected pattern**: private child modulesと親orchestrator。
- **Boundaries**: 子はhelper文字列だけ、親は順序・状態・共有規則だけを所有する。
- **Existing patterns preserved**: `ValidatedProgram`境界、`CNames`の単一所有、private helper、inline unit testの論理path。
- **New components rationale**: 既に別の変更理由を持つ4責務にだけsource fileを与える。
- **Steering compliance**: portable/readable C、明示的な依存、外部依存なし、逐次検証を維持する。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler | Rust / Cargo | private module分割 | 新規crateなし |
| Target | C99以降 | 生成物 | byte-for-byte不変 |
| Validation | Cargo, PowerShell, gcc, clang | 既存oracle | commandと判定を不変にする |

## File Structure Plan

### Directory Structure

```text
src/
├── codegen.rs             # CodeGenerator、生成順序、共有整数補助、子module配線
└── codegen/
    ├── tests.rs           # 既存unit testとemit_arith_harness
    ├── casts.rs           # range_checksとcast_helper
    ├── arithmetic.rs      # checked_helper
    └── runtime.rs         # trap_entry
```

### Modified Files

- `src/codegen.rs` — inline実装を子module宣言とprivate importへ置き換える。親から呼ばれる子関数だけを`pub(super)`にし、子から使う親補助は親module内のprivate itemのままにする。
- `src/codegen/tests.rs` — 既存のinline testを内容変更なしで収容し、test専用の型importもこのfileに置いて論理pathを維持する。
- `src/codegen/casts.rs` — castの検査式とhelper本文だけを収容する。
- `src/codegen/arithmetic.rs` — checked arithmetic helper本文だけを収容する。
- `src/codegen/runtime.rs` — 現行hosted trap本文だけを収容する。

## System Flows

```mermaid
sequenceDiagram
    participant Caller as compiler library
    participant Parent as CodeGenerator
    participant Child as private helper module
    participant Output as output buffer
    Caller->>Parent: new(validated).generate()
    Parent->>Parent: 必要性と既存名を確定
    Parent->>Child: planと確定済み名称を渡す
    Child-->>Parent: C文字列を返す
    Parent->>Output: 既存順序で追加
    Parent-->>Caller: 完成したC文字列
```

子moduleはbufferへ書き込まず、名前を割り当てず、planを再解釈しない。このため移動後も生成順序と評価順序の制御点は親に一つだけ残る。

## Requirements Traceability

| Requirement | Design element |
|---|---|
| 1.1 | byte-for-byte snapshot契約、親orchestrator |
| 1.2 | 基準ログ、test module |
| 1.3 | 既存標準検証入口 |
| 1.4 | `CodeGenerator` service contract |
| 1.5 | `src/lib.rs::compile`が診断時にcodegenへ進まずCを返さない既存契約 |
| 1.6 | snapshot無更新方針 |
| 2.1 | E2E基準ログと最終標準検証 |
| 2.2 | 親expression loweringによる左operandの一時代入とhelper呼出順 |
| 2.3 | 親expression loweringのcomma列による左から右への順序付け |
| 2.4 | 親の再帰的expression lowering、trap経路、算術実行oracle |
| 2.5 | 親による各operandの一度だけの生成と算術実行oracle |
| 2.6 | 親の再帰的expression loweringとarithmetic harnessのpath・内容維持 |
| 2.7 | trap entryとhelper呼出順の維持 |
| 2.8 | hosted runtime moduleの文字列不変 |
| 2.9 | casts moduleの引数単一評価契約 |
| 2.10 | arithmetic/E2Eのgcc・clang、O0・O2検証 |
| 3.1 | `CodeGenerator` service contract |
| 3.2 | `ValidatedProgram`だけを入力にする親境界 |
| 3.3 | 親による単一`CNames`所有 |
| 3.4 | `codegen::tests::emit_arith_harness`契約 |
| 3.5 | 既存runnerを変更しない検証計画 |
| 3.6 | private child module、子entryだけの`pub(super)`、privateな親補助 |
| 4.1 | `tests.rs`境界 |
| 4.2 | `casts.rs`境界 |
| 4.3 | `arithmetic.rs`境界 |
| 4.4 | `runtime.rs`境界 |
| 4.5 | 親orchestratorと単一`CNames` |
| 4.6 | backend trait・差し替え機構を作らない方針 |
| 5.1 | production変更前の基準記録 |
| 5.2 | test→casts→arithmetic→runtimeの逐次移動 |
| 5.3 | compact標準検証による最終gate |
| 5.4 | 各段階の停止条件 |
| 5.5 | Cargo依存不変 |
| 5.6 | Out of Boundary |
| 5.7 | 親に残すdeclarator/expression/statement |

## Components and Interfaces

| Component | Intent | Requirements | Dependencies | Contract |
|---|---|---|---|---|
| Compiler Entry | 診断がある場合にcodegenを呼ばずCを返さない | 1.5 | parser, validator, CodeGenerator | Existing Service |
| Parent Orchestrator | 状態、生成順序、operand評価、共有規則を一元管理 | 1.1–1.4, 1.6, 2.2–2.7, 3.1–3.3, 4.5 | semantic, CNames, child modules | Service |
| Test Module | 既存unit testとharness pathを維持 | 2.6, 3.4–3.5, 4.1 | parent/private children | Test |
| Cast Helper Module | 整数変換のC文字列を生成 | 2.7, 2.9, 4.2 | CastPlan, integer metadata | Service |
| Arithmetic Helper Module | 検査付き演算のC文字列を生成 | 2.7, 4.3 | ArithmeticPlan, integer metadata | Service |
| Hosted Runtime Module | `abort()`を呼ぶtrap文字列を生成 | 2.7–2.8, 4.4, 4.6 | RUNTIME_DEPENDENCIES | Service |

### Parent Orchestrator

**Contract**: `CodeGenerator::new(&ValidatedProgram).generate() -> String`を変更しない。preconditionは検証済みprogramであること、postconditionは基準実装と同一のC文字列を既存順序で返すこと。不変条件は出力bufferと`CNames`を親だけが所有することである。

### Private Helper Modules

**Contract**: 親から渡されたplan、確定済みhelper名・変数名・trap名からC文字列を返す。子moduleは外部へ公開せず、状態を保持せず、semantic判断や名前割当を行わない。親から呼ぶ子関数だけを`pub(super)`とする。子moduleはancestorのprivate itemへアクセスできるため、親の共有補助に追加visibilityを付けない。

### Test Module

**Contract**: `#[cfg(test)] mod tests;`により論理module pathを変えない。既存test本文、期待値、算術harnessの出力先と内容を変更しない。

## Error Handling

本仕様は新しいerror経路を追加しない。semantic診断、C非出力条件、生成Cのtrap到達時点、`abort()`による非正常終了を基準実装と一致させる。段階検証で差分が出た場合は次の抽出へ進まず、その段階の構造変更だけを修正する。

## Testing Strategy

- **Baseline**: planning変更をcommitした後、最初のproduction code変更前にHEADと`tests/run_compact.ps1`の成功ログdirectoryを記録する。
- **Test extraction**: `cargo test --all-targets`と完全修飾した`emit_arith_harness` testを実行する。
- **Cast extraction**: Rust testとsnapshotを実行し、期待Cを更新しない。
- **Arithmetic extraction**: Rust testと`tests/arith/run_arith.ps1`を実行する。
- **Runtime extraction**: Rust test、snapshot、arithmeticを実行し、trap有無と順序を確認する。
- **Final**: `pwsh -NoProfile -File tests/run_compact.ps1`を逐次実行し、全stepの完全ログを保存する。失敗またはtimeoutを成功と扱わない。
