# Design Document

## Overview

**Purpose**: 整数の桁あふれ・ゼロ除算・ゼロ剰余・`MIN / -1`・`MIN % -1` を実行時に検査し、
失敗した実行経路を停止させる。停止の意味も、検査を挟んだあとの評価順序も、
C 処理系とビルド profile と最適化設定に依存しない。

**Users**: Cyan で書いたプログラムを C へ変換して使う開発者。桁あふれで黙って別の値になる
代わりに停止し、副作用のある式をオペランドに書いても評価の順序と回数が読んで分かる。

**Impact**: 型検査は検査付き算術の位置と型を側表へ記録する。コード生成は算術演算子を出す
代わりに検査付きヘルパ呼び出しを出し、prelude へランタイム群を加える。
`+` や `*` を含むほぼすべての fixture で生成 C が変わる。

### Goals

- 整数演算の未定義動作を Cyan 上で定義済みにし、失敗した経路を停止させる
- 検査を挟んでも、各オペランドの評価が左から右へちょうど 1 回ずつであることを保つ
- 停止の入口を 1 点へ集約し、プログラム中のどの定義でも置き換えられないようにする
- 既存 E2E ケースの受理と終了コードを変えない

### Non-Goals

- 定数式の桁あふれをコンパイル時に拒否すること（受理・拒否を変えないため）
- release profile の wrap 側と、profile を選ぶフラグ
- `wrapping_*` / `checked_*` / `saturating_*` の明示演算
- 浮動小数の演算に対する検査（ゼロ除算を含め `c-target-fidelity`）
- 生成 C の識別子の命名（`c-target-name-safety` が所有）
- freestanding 環境での停止機構

## Boundary Commitments

### This Spec Owns

- **整数演算の実行時検査**とそのヘルパ関数の本体
- **停止の入口**（`cyan_trap`）と、その観測可能な意味。既存の cast ヘルパの停止もここへ集約する
- **検査を挟む式の形**と、それが保つ評価順序・評価回数
- **検査対象の位置と型を記録する側表**（`ArithmeticTable`）

### Out of Boundary

- 生成 C の識別子の命名（`c-target-name-safety` が所有。本仕様は
  `NameRegistry` から名前を受け取り、命名規則を自前で持たない）
- 拒否する名前と改名する名前の集合、prelude の正本（同上）
- 型検査の受理と拒否（`core-type-checking-and-inference`）
- 整数定数式のゼロ除算診断（同上。本仕様は同じ誤りへ 2 件目を足さない）
- 浮動小数の意味、`typedef void Unit;` の削除、配列長の上限（`c-target-fidelity`）
- ビルド profile を選ぶフラグ、freestanding（Phase 3）

### Allowed Dependencies

- **`c-target-name-safety`**（先行仕様）。`creserved::RUNTIME_DEPENDENCIES` と
  `cnames::NameRegistry` を使う。算術ヘルパ・`cyan_trap`・一時変数の名前はすべて
  そのレジストリが割り当てる。
- `src/types.rs` — `CheckedOp` と `ArithmeticPlan` を足す。`CastPlan` と同じ層。
- `src/semantic/typing.rs` の `type_infix` / `type_prefix` — 記録を足す 2 点。
- `ValidatedProgram` — 生成側が側表を引く唯一の経路。
- 外部 crate を追加しない（steering `tech.md`）。生成 C は C99 の範囲に収める。

### Revalidation Triggers

- 新しい二項演算子・単項演算子の追加 — 検査対象と評価順序の契約が広がる
- `TypeResult` の保留群の構造変更 — 演算の型確定経路が変わる
- 停止機構の差し替え（freestanding profile） — `cyan_trap` の契約が変わる
- `RUNTIME_DEPENDENCIES` の増加 — 停止の非置換の不変条件が広がる
- 算術 harness の生成テスト名の変更 — `run_arith.ps1` が名前指定で呼ぶため、
  同時に更新しないと 0 件実行になる（手順 3 の存在検査で落ちる）

## Architecture

### Existing Architecture Analysis

生成側は位置を鍵にした側表で意味解析の結果を引く（`DeclarationTypes`、`LiteralTable`、
`CastTable`）。本仕様が足す `ArithmeticTable` もこの形に揃える。

検査付きの変換は `cast_helper` が既に持っている。`static inline` 関数の中で範囲を比較し、
外れていれば `abort()` を呼ぶ形である。本仕様はこの形をそのまま算術へ広げ、
停止だけを `cyan_trap` へ寄せる。

`type_infix` には**保留の持ち上げ**経路がある。左右とも接尾辞なしリテラルの部分式は
型が確定しないまま返り、外側の期待型で確定する。この経路を通る演算は
`type_infix` の時点では型が決まらない。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    Types[types]
    Typing[semantic typing]
    Validated[validated]
    CNames[cnames]
    CReserved[creserved]
    Codegen[codegen]

    Types --> Typing
    Typing --> Validated
    Validated --> CNames
    Validated --> Codegen
    CNames --> Codegen
    CReserved --> Codegen
```

**Architecture Integration**:

- **Selected pattern**: 既存の側表方式をそのまま延長する。新しい層も新しい pass も足さない。
  型検査は「記録」だけを持ち、生成 C の形の決定はすべて生成側に置く。
- **Domain boundaries**: `typing` が検査対象の位置と型を、`codegen` が生成 C の式の形と
  ヘルパ本体を持つ。名前は `cnames`（先行仕様）が持つ。3 者に重なりは無い。
- **Existing patterns preserved**: 位置を鍵にした側表、`ValidatedProgram` を唯一の
  引き口とする封印、`static inline` ヘルパ、型検査の受理と拒否を変えない規則。
- **Steering compliance**: 外部 crate を足さない。生成 C は C99 の範囲に収める
  （`static inline`、コンマ演算子、`<stdint.h>` の限界マクロはすべて C99）。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|-------|------------------|-----------------|-------|
| Compiler | Rust 2024 edition, 外部 crate なし | 検査計画の側表とヘルパ生成 | 既存スタックのまま |
| Generated C | C99 以上 | 検査付きヘルパ、コンマ演算子による順序付け | `static inline` と限界マクロは C99 |
| C headers | `<stdint.h>` の限界マクロ、`<stdlib.h>` の `abort` | 境界値と停止 | 先行仕様が無条件 include にしている |
| Test oracles | gcc / clang × `-O0` / `-O2`, `-std=c11` | 生成 C の妥当性と停止の観測 | E2E ランナーへ最適化水準の引数を足す |
| Test oracles | gcc / clang, `-Wall -Wextra -Werror` | ランタイム群だけを対象にした警告ゲート | 既存 corpus は同フラグで未監査のため対象外 |

## File Structure Plan

### Directory Structure

```
src/
├── types.rs         # CheckedOp と ArithmeticPlan を追加
├── semantic.rs      # ArithmeticTable の受け渡し
├── semantic/
│   └── typing.rs    # 検査付き算術の記録。保留群が演算も運ぶ
├── validated.rs     # 新しい側表への引き口
├── cnames.rs        # 一時変数表と算術ヘルパ名の割り当てを追加
└── codegen.rs       # 検査付きヘルパの出力、ランタイム群、コンマ形の生成
tests/
├── arithmetic_checks.rs  # 新規。検査・評価順序・生成形の統合テスト
├── arith/harness.rs      # 新規。44通りの検査を実行で確かめる C harness の生成
├── arith/run_arith.ps1   # 新規。生成・4通りのコンパイル・行ごとの実行
├── e2e/run_e2e.ps1       # 最適化水準の引数を追加
├── e2e/cases/            # 新規ケース
└── snapshot/expected/    # 既存の更新と新規分
.github/workflows/
└── ci.yml                # 算術harnessと、E2Eの最適化水準を常設gateへ
```

### Modified Files

- `src/types.rs` — **ArithmeticTable** が使う値の定義。`CheckedOp`（`Add` `Sub` `Mul` `Div`
  `Rem` `Neg`）と `ArithmeticPlan { op, ty }` を追加。意味解析と生成の双方から見えるため、
  `CastPlan` と同じくこの層に置く。
- `src/semantic/typing.rs` — **ArithmeticTable** の構築。`type_infix` と `type_prefix` が
  検査付き算術を記録する。`TypeResult::PendingInt` / `PendingFloat` が確定待ちの演算位置も運ぶ。
- `src/semantic.rs` — `SemanticModel` へ **ArithmeticTable** を追加し、
  `analyze_bodies` の戻り値を 1 つ増やす。
- `src/validated.rs` — **ArithmeticTable** の引き口。`arithmetic_plan_at(span)`、
  `checked_operations()`、`checked_operation_sites()` を公開する。
- `src/cnames.rs` — **TempNames**。先行仕様の `NameRegistry` から算術ヘルパ名・`cyan_trap`・
  一時変数名を確保し、演算の位置を鍵に引ける表を足す。命名規則は先行仕様のものを使う。
- `tests/arith/harness.rs` と `tests/arith/run_arith.ps1`（新規） — **ArithHarness**。
  テスト用 trap を差し込んだ 44 通りのヘルパを C として組み立て、行ごとに実行して
  終了コードで判定する。検査の意味を実行で確かめる唯一の経路。
- `.github/workflows/ci.yml` — 常設 gate への接続。算術 harness の step を足し、
  既存の E2E 2 step を gcc / clang × `-O0` / `-O2` の 4 step へ広げる。
  ローカルで回せても CI が呼ばなければ、壊れたまま緑になる。
- `src/codegen.rs` — **CheckedHelpers**、**TrapEntry**、**CheckedCallEmitter**。
  算術演算子の出力を検査付きヘルパ呼び出しへ変え、prelude へランタイム群を追加し、
  cast ヘルパの `abort()` 直接呼び出しを `cyan_trap` へ移す。

## System Flows

### 検査付き算術の生成

```mermaid
flowchart TB
    Op[算術演算] --> Plan{側表に検査計画があるか}
    Plan -->|No| Plain[C の演算子をそのまま出す]
    Plan -->|Yes| Arity{単項か}
    Arity -->|Yes| Unary[helper オペランド を出す]
    Arity -->|No| Binary[一時変数へ左を代入しコンマで前置してから helper を出す]
    Unary --> Helper[ヘルパ本体が検査してから演算する]
    Binary --> Helper
    Helper --> Fail{検査に失敗したか}
    Fail -->|Yes| Trap[cyan_trap を呼び復帰しない]
    Fail -->|No| Value[演算の結果を返す]
```

二項演算に例外を設けないのは、C が実引数どうしの評価順序を順序付けないためである。
オペランドが単純に見えても、添字アクセスのように評価そのものが失敗しうる形がある。
浮動小数の演算と比較・論理演算には計画が付かないため、生成は従来のままである。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|-------------|---------|------------|------------|-------|
| 1.1, 1.2, 1.4, 1.5 | 加減乗の桁あふれで停止し、それ以外は素通し | ArithmeticTable, CheckedHelpers, ArithHarness | `ArithmeticPlan` | 検査付き算術の生成 |
| 1.3 | 符号付き単項マイナスの桁あふれで停止する | CheckedHelpers, ArithHarness | `cyan_neg_*` | 検査付き算術の生成 |
| 2.1, 2.2 | 実行時のゼロ除算・ゼロ剰余で必ず停止する | CheckedHelpers, ArithHarness | `cyan_div_*`, `cyan_rem_*` | 検査付き算術の生成 |
| 2.3, 2.4 | 定数式のゼロは既存診断だけ、非定数は拒否しない | ArithmeticTable | `report_zero_divisor` | — |
| 3.1, 3.2, 3.3 | `MIN / -1` と `MIN % -1` を実行時に判定する | CheckedHelpers, ArithHarness | `cyan_div_*`, `cyan_rem_*` | 検査付き算術の生成 |
| 4.1, 4.2, 4.5 | 演算前に失敗し、復帰せず、結果を渡さない | TrapEntry | `cyan_trap` | 検査付き算術の生成 |
| 4.3 | hosted で正常終了と区別できる終了状態 | TrapEntry | `cyan_trap` | — |
| 4.4 | 検査の有無と結果が処理系と最適化設定に依存しない | CheckedHelpers, ArithHarness | 4 通りでの行ごとの終了コード | — |
| 4.6 | profile フラグが無い間は常に検査する | ArithmeticTable | `checked_operations` | — |
| 4.7 | 停止をどの定義でも置き換えられない | TrapEntry | `RUNTIME_DEPENDENCIES` の不変条件 | — |
| 5.1, 5.2, 5.3, 5.4, 5.5 | 左から右へ各 1 回、失敗したら残りを評価しない | CheckedCallEmitter | `emit_checked_binary` | 検査付き算術の生成 |
| 5.6 | 評価の回数と順序が処理系と最適化設定に依存しない | CheckedCallEmitter | コンマ演算子による順序点 | 検査付き算術の生成 |
| 6.1 | 既存 E2E の受理と終了コードを変えない | 全体 | E2E oracle | — |
| 6.2 | 型検査の受理と拒否を変えない | ArithmeticTable | `type_infix` | — |

## Components and Interfaces

| Component | Domain/Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|-----------|--------------|--------|--------------|------------------|-----------|
| ArithmeticTable | Analysis / typing | 検査付き算術の位置と型を記録する | 1.1–1.5, 2.3, 2.4, 4.6, 6.2 | ResolvedType (P0) | State |
| ArithHarness | Verification / tests | 44 通りの検査の意味を実行で確かめる | 1.1–1.5, 2.1, 2.2, 3.1–3.3, 4.4 | CheckedHelpers (P0) | Batch |
| TempNames | Generation / cnames | 導入識別子を先行仕様のレジストリから確保する | 5.1–5.5 | NameRegistry (P0) | Service |
| CheckedHelpers | Generation / codegen | 検査付きヘルパ関数の本体を組み立てる | 1.1–1.5, 2.1, 2.2, 3.1–3.3, 4.4 | ArithmeticPlan (P0) | Service |
| TrapEntry | Generation / codegen | 停止の入口 1 点 | 4.1–4.3, 4.5, 4.7 | TempNames (P0), CReservedTables (P0) | Service |
| CheckedCallEmitter | Generation / codegen | 演算式をヘルパ呼び出しへ落とす | 5.1–5.6 | ArithmeticTable (P0), TempNames (P1) | Service |

### Analysis

#### ArithmeticTable

| Field | Detail |
|-------|--------|
| Intent | 検査付き算術の位置と型を、生成側が引ける側表として記録する |
| Requirements | 1.1, 1.2, 1.3, 1.4, 1.5, 2.3, 2.4, 4.6, 6.2 |

**Responsibilities & Constraints**

- 鍵は演算式全体の位置（`Expression::span()` と一致する）。値は `ArithmeticPlan { op, ty }`。
- 記録するのは**整数型の** `+` `-` `*` `/` `%` と、符号付き整数の単項 `-` に限る。
  浮動小数の演算、比較、論理演算には計画を付けない。
- 型検査の受理と拒否は一切変えない。記録は型が確定した後に行い、
  診断の有無にも件数にも影響しない。
- 型が確定待ちのまま `type_infix` を抜ける経路（左右とも接尾辞なしリテラル）では、
  保留群が確定するリテラルに加えて**その型で確定する演算の位置**も運ぶ。
  確定の 1 箇所で、リテラルを `LiteralTable` へ、演算を `ArithmeticTable` へ同時に登録する。
- 整数定数式のゼロ除算は既存の `report_zero_divisor` が引き続き診断する。
  診断された演算は `Poisoned` を返して gate を通らないため、計画は残らない。
  非定数の右オペランドはコンパイル時に拒否しない。
- 桁あふれの検査はすべて実行時に置く。`2147483647 + 1` は整数定数式なので静的に判定できるが、
  拒否するとこれまで受理していた入力が拒否へ変わる（Requirement 6 criterion 2）。

**Dependencies**

- Inbound: `type_infix`, `type_prefix`, `TypeResult::finalize` (P0)
- Outbound: `SemanticModel` → `ValidatedProgram` (P0)

**Contracts**: State [x]

##### State Management

- State model: `Vec<(Span, ArithmeticPlan)>`。`CastTable` と同じ形。
- Persistence & consistency: `analyze_semantics` が診断 0 件のときだけ `SemanticModel` へ渡す。
- Concurrency strategy: 単一スレッド。並行性は無い。

```rust
// src/types.rs
pub enum CheckedOp { Add, Sub, Mul, Div, Rem, Neg }
pub struct ArithmeticPlan { pub op: CheckedOp, pub ty: ResolvedType }

// src/validated.rs
impl ValidatedProgram<'_> {
    /// 1 つの演算式の計画。計画の付かない演算には `None` を返します。
    pub fn arithmetic_plan_at(&self, operation: Span) -> Option<&ArithmeticPlan>;

    /// 重複を除いた計画。ヘルパ定義の出力順を決めます。
    pub fn checked_operations(&self) -> Vec<ArithmeticPlan>;

    /// 出現位置つきの全計画。一時変数の割り当てに使います。
    pub fn checked_operation_sites(&self) -> &[(Span, ArithmeticPlan)];
}
```

**Implementation Notes**

- Integration: 保留群の構造変更は `core-type-checking-and-inference` の中核に触れる。
  リテラル側の要素は変えず、演算の一覧を足すだけに留める。
- Validation: `return 2 + 3;`（両側リテラル、外側の期待型で確定）と
  `let x: u64 = 1 + 2;`（別の型で確定）で計画の型が変わることをテストで固定する。
- Risks: 保留の持ち上げ経路（`lift_pending`）を通る演算の記録漏れ。
  演算が入れ子になった全リテラル式を統合テストへ入れる。

### Generation / cnames

#### TempNames

| Field | Detail |
|-------|--------|
| Intent | 本仕様が導入する識別子を、先行仕様のレジストリから確保して位置で引けるようにする |
| Requirements | 5.1, 5.2, 5.3, 5.4, 5.5 |

**Responsibilities & Constraints**

- 命名規則は持たない。`NameRegistry::allocate` を呼ぶだけで、衝突回避・予約名回避・
  決定性はすべて先行仕様が与える（`c-target-name-safety` Requirement 2 criterion 9）。
- 確保するのは 3 種。算術ヘルパ名（`checked_operations()` の決定的な順序）、
  `cyan_trap`、一時変数名（`checked_operation_sites()` のうち二項演算の位置ごとに 1 つ）。
- 一時変数は使い回さない。検査付き二項演算 1 つにつき 1 つを割り当てる。
- 一時変数の基底名はプログラム内の割り当て順に `cyan_temp0`, `cyan_temp1`, …とする。
  最終名は引き続き `NameRegistry` が確保し、他の導入名やソース名との排他性を保つ。
- 関数ごとにまとめて宣言するため、関数の位置から一時変数の一覧を引ける形にする。

**Dependencies**

- Inbound: CheckedHelpers, TrapEntry, CheckedCallEmitter (P0)
- Outbound: NameRegistry（先行仕様） (P0)
- Outbound: ValidatedProgram — 検査付き演算の出現位置と型 (P0)

**Contracts**: Service [x]

##### Service Interface

```rust
impl CNames {
    pub fn arithmetic_helper(&self, plan: &ArithmeticPlan) -> &str;
    pub fn trap(&self) -> &str;

    /// 検査付き二項演算の位置に対応する一時変数名を返します。
    pub fn temp_at(&self, operation: Span) -> &str;

    /// 関数本体の先頭で宣言する一時変数を、宣言順に返します。
    pub fn temps_of(&self, function: Span) -> &[(String, ResolvedType)];
}
```

- Preconditions: `CNames::build` が `ValidatedProgram` 全体を受け取っている
- Postconditions: `temp_at` は検査付き**二項**演算の位置に対して必ず値を持つ
- Invariants: 改名結果・cast ヘルパ名・算術ヘルパ名・trap 名・一時変数名の値域は互いに素である

**Implementation Notes**

- Validation: `temps_of` が返す一覧と、`temp_at` が使われた位置の集合が一致することを固定する。
- Risks: 割り当て順が走査順に依存する。関数のソース出現順、関数内は演算の位置順に固定する。

### Generation / codegen

#### CheckedHelpers

| Field | Detail |
|-------|--------|
| Intent | 検査付き算術の C 関数本体を、処理系に依存しない形で組み立てる |
| Requirements | 1.1–1.5, 2.1, 2.2, 3.1, 3.2, 3.3, 4.4 |

**Responsibilities & Constraints**

- 使われた `(op, 型)` の組ごとに `static inline` 関数を 1 つ出す。使われない組は出さない。
- 検査は必ず演算の前に置き、比較だけで判定する。演算そのものが未定義動作を起こす形は書かない。
- 境界値は `<stdint.h>` の限界マクロを使う。`i64` の下限は 10 進リテラルで書くと
  定数の型が処理系依存になるためである。これらのマクロ名は先行仕様の
  拒否する名前の集合に入るため、ソース側から定義し直されることも無い。
- 狭い型は C の整数拡張で `int` に載る。検査は Cyan の型の範囲に対して行い、
  演算結果は検査を通った後で Cyan の型へ戻す。
- ゼロ除算とゼロ剰余は profile を問わず常に検査する。

**Dependencies**

- Inbound: prelude の出力 (P0)
- Outbound: TrapEntry — 停止 (P0)

**Contracts**: Service [x]

##### Service Interface

```rust
fn checked_helper(plan: &ArithmeticPlan, name: &str, trap: &str) -> String;
```

生成する形は演算と符号で決まる。代表例を挙げる。

```c
static inline i32 cyan_add_i32(i32 lhs, i32 rhs) {
    if (rhs > 0 && lhs > INT32_MAX - rhs) { cyan_trap(); }
    if (rhs < 0 && lhs < INT32_MIN - rhs) { cyan_trap(); }
    return (i32)(lhs + rhs);
}

static inline u32 cyan_sub_u32(u32 lhs, u32 rhs) {
    if (lhs < rhs) { cyan_trap(); }
    return (u32)(lhs - rhs);
}

static inline i32 cyan_mul_i32(i32 lhs, i32 rhs) {
    if (lhs > 0) {
        if (rhs > 0) { if (lhs > INT32_MAX / rhs) { cyan_trap(); } }
        else { if (rhs < INT32_MIN / lhs) { cyan_trap(); } }
    } else {
        if (rhs > 0) { if (lhs < INT32_MIN / rhs) { cyan_trap(); } }
        else { if (lhs != 0 && rhs < INT32_MAX / lhs) { cyan_trap(); } }
    }
    return (i32)(lhs * rhs);
}

static inline i32 cyan_div_i32(i32 lhs, i32 rhs) {
    if (rhs == 0) { cyan_trap(); }
    if (lhs == INT32_MIN && rhs == -1) { cyan_trap(); }
    return (i32)(lhs / rhs);
}

static inline i32 cyan_neg_i32(i32 value) {
    if (value == INT32_MIN) { cyan_trap(); }
    return (i32)(-value);
}
```

- Preconditions: `plan.ty` は整数型。`Neg` は符号付きに限る
- Postconditions: 生成された関数は、検査を通った場合にだけ数学的な結果を返す
- Invariants: 本体に現れる除算の右辺が 0 や `-1` になり得ないこと、
  減算・加算の境界計算が桁あふれしないことが、行ごとに言える

**Implementation Notes**

- Integration: `cyan_rem_*` は `cyan_div_*` と同じ 2 つの検査を持つ。
  数学的な剰余は 0 でも、C では商が表現できないことを理由に未定義動作になるためである。
  符号なしはゼロ検査だけを持つ。
- Validation: 有効な組は **44 通り**である。二項 5 演算 × 8 整数型 = 40 と、
  単項マイナス × 符号付き 4 型 = 4。符号なしの単項マイナスは
  `core-type-checking-and-inference` criterion 1.14 が型の段階で拒否するため存在しない。
  44 通りの本体を単体テストで固定する。
- Validation: 44 通りすべてを含む生成 C を gcc / clang の `-Wall -Wextra -Werror` で
  コンパイルする専用のゲートを置く。既存 corpus は同フラグで未監査なので対象に含めない。
- Risks: 狭い型の整数拡張を見落とすと検査が Cyan の型の範囲からずれる。
  `u8` の `200 + 100` と `i8` の `-128 / -1` を E2E ケースへ入れる。

#### TrapEntry

| Field | Detail |
|-------|--------|
| Intent | 停止の入口を 1 つに集約し、その意味を固定する |
| Requirements | 4.1, 4.2, 4.3, 4.5, 4.7 |

**Responsibilities & Constraints**

- prelude へ `static void cyan_trap(void) { abort(); }` を出す。名前は先行仕様の
  `NameRegistry` が確保する。
- cast ヘルパと算術ヘルパの停止はすべてこの関数を呼ぶ。既存の `abort()` 直接呼び出しは移す。
- **prelude の出力順を固定する**。呼ぶ側より前に定義が出ていなければならない。

  ```text
  include → typedef → cyan_trap → cast helpers → arithmetic helpers
  → struct 定義 → 関数プロトタイプ → 関数定義
  ```

  `cyan_trap` を両ヘルパ群より前に置くことで、プロトタイプを別に出す必要が無くなる。
  現在の E2E は `-Werror=implicit-function-declaration` を渡すため実装時にも検出されるが、
  順序は設計の契約として固定する。
- 呼ばれると呼び出し元へ復帰しない。後続の Cyan の文は実行されず、
  失敗した演算の結果はどこにも渡らない。
- hosted 環境では `abort` が `SIGABRT` を上げるため、起動した環境は正常終了と
  区別できる終了状態を観測する。
- **不変条件**: ランタイムが依存する C 標準ライブラリ識別子は改名する名前の集合の要素である。
  一覧は `creserved::RUNTIME_DEPENDENCIES`（現在は `abort` の 1 つ）が持ち、
  テストが全要素について `is_remapped(_, FileScope)` を確認する。この不変条件が、
  `fn abort()` を書いたプログラムでも停止が置き換えられないことを与える。
  `cyan_trap` 自身の名前は `NameRegistry` が確保するため、ソース由来のどの名前も届かない。
- 生成 C に `abort(` が現れるのは `cyan_trap` の本体 1 か所だけである。

**Dependencies**

- Inbound: CheckedHelpers, 既存の cast ヘルパ (P0)
- Outbound: TempNames — 名前の確保 (P0)
- Outbound: CReservedTables — `RUNTIME_DEPENDENCIES` (P0)

**Contracts**: Service [x]

**Implementation Notes**

- Integration: ヘルパが 1 つも無いプログラムには `cyan_trap` を出さない。
- Risks: Phase 3 の freestanding profile が `abort` 以外の機構を要求する。
  依存する識別子の一覧を 1 か所に置き、増えたときに不変条件のテストが落ちるようにする。

#### CheckedCallEmitter

| Field | Detail |
|-------|--------|
| Intent | 算術式をヘルパ呼び出しへ落とし、評価順序と評価回数を保つ |
| Requirements | 5.1, 5.2, 5.3, 5.4, 5.5, 5.6 |

**Responsibilities & Constraints**

- 計画のある**二項**演算は、例外なく `(tmp = 左, helper(tmp, 右))` の形で出す。
  オペランドの形による分岐を設けない。
- 例外を設けない理由は、C が実引数どうしの評価順序を順序付けないことにある
  （§6.5.2.2p10）。オペランドが単純に見えても、添字アクセスのように評価そのものが
  失敗しうる形があり、「作用を持たないから順序は観測できない」とは言えない。
  分岐を設けると、その判定の誤りがそのまま評価順序の保証の穴になる。
- コンマ演算子は左オペランドの評価後に順序点を持つ（§6.5.17）ため、`tmp` への代入は
  右オペランドの評価より前に完了する。`tmp` はコンパイラが所有する変数で、
  ソースのどの式からも書かれない。その読み出しと右オペランドの評価が順序付けられない
  ことは、観測に影響しない。
- 各オペランドは生成 C にちょうど 1 回ずつ現れる。
- 計画のある**単項**演算はオペランドが 1 つなので一時変数を要しない。
  C の関数呼び出しが実引数の単一評価を保証する。
- 入れ子の演算は内側から同じ規則で落ちる。内側の検査が失敗すれば `cyan_trap` から
  復帰しないため、残りのオペランドは評価されず、外側の検査へも到達しない。
- 一時変数は関数本体の先頭でまとめて宣言する。型は計画の型。

**Dependencies**

- Inbound: `generate_expression` (P0)
- Outbound: ArithmeticTable — 計画の取得 (P0)
- Outbound: TempNames — ヘルパ名と一時変数名 (P1)

**Contracts**: Service [x]

##### Service Interface

生成される形は次のとおり。

```c
i32 main(void) {
    i32 cyan_tmp0;
    i32 cyan_tmp1;

    /* a + b */
    i32 x = (cyan_tmp0 = a, cyan_add_i32(cyan_tmp0, b));

    /* 入れ子: (a + b) * c */
    i32 z = (cyan_tmp1 = (cyan_tmp0 = a, cyan_add_i32(cyan_tmp0, b)),
             cyan_mul_i32(cyan_tmp1, c));

    /* 単項: -v */
    i32 n = cyan_neg_i32(v);
}
```

- Preconditions: `expr` は gate を通った式
- Postconditions: 生成 C における左オペランドの評価は、右オペランドの評価より前に完了する
- Invariants: どのオペランドも生成 C に 1 回だけ現れる

**Implementation Notes**

- Integration: 計画の無い演算（浮動小数・比較・論理）は従来どおり `(左 演算子 右)` を出す。
  `&&` と `||` の短絡は変わらない。式のまま扱うため、`while` 条件・
  `else if` の畳み込み・条件式の生成に手を入れない。
- Trade-off: 生成 C の可読性は落ちる。原則6「Readable Generated Code」と、
  Requirement 5 が求める評価順序の保証が競合する場面では後者を採る。
  順序の保証はソースを読んで予測できる性質であり、生成 C の見た目は
  その性質を犠牲にしてまで守るものではない。
- Validation: 生成 C の構造テストに加え、左が停止し右が無限ループする二項式をE2Eで実行する。
  右を先に評価する退行はランナーの明示的タイムアウトで失敗として観測する。

## Data Models

本仕様が導入する値の定義は `ArithmeticTable` の State Management に置いた。
`CheckedOp` と `ArithmeticPlan` は `src/types.rs`（意味解析と生成の双方から見えるため、
`CastPlan` と同じ層）に置く。

不変条件:

- `ArithmeticPlan.ty` は常に整数型。`op` が `Neg` のときは符号付きに限る
- `ArithmeticTable` の鍵は演算式全体の位置であり、`CastTable` の鍵と重ならない
- 一時変数表の鍵は `checked_operation_sites()` のうち二項演算の位置と一致する

## Error Handling

### Error Strategy

本仕様はコンパイル時の診断を 1 件も足さない。失敗はすべて実行時の停止である。
C コードは正しく生成されたうえで実行が止まる。

### Error Categories and Responses

- 桁あふれ、ゼロ除算、ゼロ剰余、表現できない商と剰余の 4 種はいずれも `cyan_trap` へ落ちる。
- 4 種を区別する情報は生成 C に持たせない。停止の意味は 1 つで、
  観測できるのは「正常終了と区別できる終了状態」である。
- 停止は profile にも C 処理系にも最適化設定にも依存しない。

### Monitoring

コンパイラ側にログ機構は無い。停止の観測は実行環境の終了状態が担う。
E2E ランナーの `// expect: trap` がこの観測点である。

## Testing Strategy

### 算術 harness — 検査の意味を実行で確かめる

**なぜ要るか**: 生成 C の字面テストと `// expect: trap` だけでは、C の未定義動作を
消したことを証明できない。`// expect: trap` は任意の非 0 終了を成功として扱うため、
ゼロ除算のガードが壊れて生の `1 / 0` を実行し SIGFPE で落ちても合格してしまう。
`MIN / -1` と `%` も同じである。「停止した」ではなく「**本仕様の検査が**停止させた」を
区別できる oracle が要る。

**仕組み**: `checked_helper(plan, name, trap)` の `trap` が差し替え可能であることを使う。
harness では `cyan_trap` の代わりに、**その行が停止すべきかを見て終了コードを決める**
テスト用 trap を渡す。

```c
static void cyan_test_trap(void) {
    /* 行の表が「停止すべき」と言っているなら到達は正解、そうでなければ誤停止 */
    exit(rows[current_row].expect_trap ? 0 : 2);
}
```

- `tests/arith/harness.rs` — 44 通りのヘルパ本体とテスト用 trap、および行の表を持つ
  C プログラムを組み立て、`target/arith_harness.c` へ書き出す。`checked_helper` は
  `codegen` の非公開関数なので、`src/codegen.rs` の test module から呼ぶ形にする。
- `tests/arith/run_arith.ps1` — 上を生成し、gcc / clang × `-O0` / `-O2` でコンパイルし、
  行ごとに 1 プロセスずつ実行する。

**行の protocol**: `harness <行番号>` は 1 行だけを実行し、次の終了コードを返す。
**成功を 0 へ正規化する**ので、ランナーは行の期待値を持たずに `0` だけを PASS にできる。

| 終了コード | 意味 | 判定 |
|---|---|---|
| 0 | 停止しない行で結果が期待値と一致した、または停止する行でテスト用 trap へ到達した | PASS |
| 1 | 停止しない行で結果が期待値と違った | FAIL |
| 2 | **停止しない行で誤って停止した** | FAIL |
| 3 | 停止する行が停止せずに戻ってきた | FAIL |
| その他 | 生の SIGFPE、`abort`、クラッシュ | FAIL |

終了コード 2 が Requirement 1 criterion 4「表現できるならその値をそのまま結果とする」の
oracle である。成功を 42 のような固有値にすると、正常行での誤停止が PASS に紛れる。
「その他」を FAIL にすることが、C の未定義動作を消したことの oracle である。
`harness --count` が行数を返す。

**行の内訳**: 44 通りそれぞれについて、表駆動で次を置く。

- 停止しない代表値（最大値・最小値のちょうど内側を含む）と、その期待結果
- 停止すべき境界値。加減乗は型の上限・下限を 1 だけ越える組、除算と剰余は
  `rhs == 0` と `MIN / -1`、単項マイナスは `MIN`

対象は Requirements 1.1-1.5、2.1-2.2、3.1-3.3、4.4 である。

**古い artifact で緑になる経路を塞ぐ**。`run_arith.ps1` は毎回この順で動き、
どこかが崩れたら FAIL する。

1. `target/arith_harness.c` があれば削除する
2. 生成専用のテストを名前指定で実行する
   （`cargo test --lib codegen::tests::emit_arith_harness -- --exact`）。
   終了コードが 0 以外なら FAIL
3. `target/arith_harness.c` が存在しなければ FAIL。
   テスト名が変わって 0 件実行になった場合はここで落ちる
4. 4 通りのコンパイルを行い、いずれかが失敗したら FAIL
5. `harness --count` が 0 以下を返したら FAIL。表が空のまま全行 PASS になる形を塞ぐ
6. 行ごとに実行し、終了コードが 0 以外なら FAIL

手順 1 と 3 が対になっていることが、古い C を検査して緑になる経路を閉じる。

### Unit Tests

1. `checked_helper` の本体 — 有効な 44 通り（二項 5 演算 × 8 型、単項マイナス × 符号付き 4 型）
   について、検査の行数と境界マクロの綴りが正しいこと
2. `ArithmeticTable` の型確定 — `return 2 + 3;` が `i32`、
   `let x: u64 = 1 + 2;` が `u64` の計画を持つこと。入れ子の全リテラル式でも記録が残ること
3. `RUNTIME_DEPENDENCIES` の全要素が `is_remapped(_, FileScope)` になること（停止の非置換）
4. `temps_of` が返す一覧と `temp_at` が使われた位置の集合が一致すること
5. 導入識別子の値域の排他性 — 算術ヘルパ名・trap 名・一時変数名が、
   改名結果および cast ヘルパ名と重複しないこと

### Integration Tests

1. `tests/arithmetic_checks.rs` — 生成 C の構造。計画のある二項演算がすべて
   `(tmp = 左, helper(tmp, 右))` の形で現れ、各オペランドの字面が 1 回だけ現れ、
   単項演算に一時変数が付かず、浮動小数と比較は演算子のまま残ること
2. `tests/arithmetic_checks.rs` — 非定数の右オペランドによる除算がコンパイル時に
   拒否されず、定数 0 の除算は既存の診断 1 件だけになること
3. `tests/arithmetic_checks.rs` — 桁あふれする整数定数式（`2147483647 + 1`）が
   コンパイル時に拒否されないこと（Requirement 6 criterion 2）
4. `tests/arithmetic_checks.rs` — **`abort()` の直接呼び出しが残っていない**。
   ヘルパを含む生成 C において `abort(` の出現がちょうど 1 回（`cyan_trap` の本体）であること

### E2E Tests

実行は **gcc / clang × `-O0` / `-O2` の 4 通り**で行う。Requirement 4 criterion 4 と
Requirement 5 criterion 6 が最適化設定からの独立を求めるため、コンパイラの区別だけでは
oracle が足りない。符号付きオーバーフローの未定義動作は `-O2` でこそ観測される。
`tests/e2e/run_e2e.ps1` へ最適化水準の引数を足す。

fixture の作り方: `// expect: trap` は任意の非 0 終了を成功として扱うため、
**trap しなければ必ず 0 で終了する**構造にする。検査が働かなければ演算は成功し、
関数は 0 を返す。既存の `22_cast_trap_direct.cyan` がこの形である。

この lane が言えるのは「非 0 で終わった」までである。本仕様の検査が停止させたのか、
ガードが壊れて生の SIGFPE で落ちたのかは区別できない。その区別は上の算術 harness が持つ。
E2E が確かめるのは、Cyan のソースから通しで生成した C が 4 通りの環境で通り、
停止すべき経路が正常終了しないことである。

1. 桁あふれの停止 — `i32` の加算と乗算、`u8` の加算、`u32` の減算（桁下がり）、
   `i32` の単項マイナスで `// expect: trap`
2. ゼロ除算とゼロ剰余の停止 — 変数経由の 0 による `/` と `%` で `// expect: trap`
3. 表現できない商と剰余 — `i32` と `i8` の `MIN / -1` と `MIN % -1` で `// expect: trap`
4. **関数呼び出しをまたぐ停止** — 1-3 の各種を、演算を別関数の中で起こす形でも置く。
   直接演算だけだと、呼び出し元へ復帰しないこと（Requirement 4 criterion 2）を確認できない
5. 停止の非置換 — `fn abort()` を定義したうえで桁あふれを起こし、停止が観測されること
6. 入れ子の演算 — 一時変数が入れ子で使われる式が 4 通りすべてで通り、
   期待した値を返すこと
7. 既存ケース — 受理と終了コードが変わらないこと

8. 評価順序 — 左オペランドで停止し、右オペランドでは無限ループする式を置く。
   正しいコンマ形なら直ちに停止し、右を先に評価する形へ退行するとランナーの5秒タイムアウトで
   失敗する。ランナーはタイムアウトした子プロセスを終了し、後続ケースを継続する。

### CI gate

ローカルで回せても CI が呼ばなければ、壊れたまま緑になる。`.github/workflows/ci.yml` へ
次を反映する。現在の CI は `cargo test` と、gcc / clang それぞれ 1 回ずつの E2E しか
実行していない。

| step | 変更 |
|---|---|
| 算術 harness | 新規。`./tests/arith/run_arith.ps1` を追加する |
| E2E | 既存 2 step を gcc / clang × `-O0` / `-O2` の 4 step へ広げる |
| Rust tests | 変更なし。`cargo test` が統合テストと単体テストを持つ |
| Snapshot | 変更なし |

harness の step は `run_arith.ps1` 自身が生成から実行まで行うため、
CI 側に生成の step を分けて置かない。分けると順序と成果物の受け渡しが CI の設定に漏れる。

### Snapshot Tests

既存の期待出力を更新する。`+` `-` `*` を含む fixture はすべて変わり、
prelude には `cyan_trap` と使われた算術ヘルパが加わる。新規 E2E ケースの分も同時に追加する。
更新は目視レビューを 1 回で済ませるため、実装の最後に 1 度だけ行う。

## Open Questions / Risks

1. **保留群の構造変更**が `core-type-checking-and-inference` の中核に触れる。
   同 spec の統合テストを同じ oracle で通すことを、実装の完了条件に含める。
2. **生成 C の可読性が落ちる**。すべての検査付き二項演算がコンマ形になり、
   入れ子ではさらに読みにくくなる。評価順序の保証と引き換えに受け入れる。
   `wrapping_*` などの明示演算が入れば、検査の要らない演算はコンマ形を免れる。
3. **E2E の実行時間が 4 倍になる**。gcc / clang × `-O0` / `-O2` を回す。
   現在のケース数では許容範囲だが、増えたら CI 側で並列化するか、
   `-O2` を gcc だけに絞るなどの再検討が要る。
4. **先行仕様への依存**。`NameRegistry` と `RUNTIME_DEPENDENCIES` が無いと
   本仕様は実装できない。`c-target-name-safety` の完了を着手条件とする。
