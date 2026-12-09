# Design Document

> CI更新はユーザーの指示により実施する。C11/C23の8構成を必須とする。診断件数等を含む設計全体の現在版は再承認待ちである。
> 2026-09-17の承認版は[保存版](approval/design-20260917-approved.md)、変更内容は[改訂記録](approval/revision.md)を参照。

## Overview

**Purpose**: `<<` と `>>` を Cyan の演算子として新規に導入し、shift 量の値域外、符号付き左 shift の
負値と桁落ち、負値の右 shift という C の未定義動作・処理系定義動作を、Cyan 上で定義済みにする。
左 shift は固定幅のビットモデル、右 shift は算術 shift、shift 量の値域外は実行時停止
（定数なら診断）である。停止の意味と評価順序は `checked-integer-arithmetic` と同じ機構を共有する。

**Users**: Cyan でビット操作を書く開発者。および、生成 C を別の C 処理系・別の最適化設定で
ビルドする人。

**Impact**: 字句解析にトークン 2 個、構文解析に優先順位 1 段、型検査に演算子種別 1 つと
コンパイル時診断 1 種、検査計画に演算 2 種、生成に shift 用ヘルパ本体 2 種 × 8 型を足す。
shift を含まないプログラムの生成 C は 1 文字も変わらない。ヘルパは使われた `(演算, 型)` の組
だけを出すという既存の仕組みがそのまま効くためである。

### Goals

- `<<` と `>>` を受理し、結果の型を左オペランドの Cyan の型にする
- shift 量が負または幅以上なら、定数はコンパイル時に診断し、実行時の値は停止させる
- 左 shift は幅 `W` の 2 の補数ビット列として上位ビットを捨て、停止も飽和もしない
- 右 shift は負の無限大方向へ丸める算術 shift とし、C の処理系定義へ依存しない
- 停止の入口、一時変数とコンマ形による評価順序、ヘルパ命名を先行仕様から変えずに共有する
- 既存の E2E / snapshot / 算術 harness のケースを 1 つも変えない

### Non-Goals

- `&`、`|`、`^`、`~`（`bitwise-logic-operators`、未起票）
- `<<=`、`>>=` を含む複合代入
- `wrapping_shl` / `wrapping_shr` などの明示演算（`explicit-wrapping-operations`、未起票）
- `<<` / `>>` の定数畳み込み。`eval_integer_const` の範囲は広げない
- `i128` / `u128`、ビルド profile のフラグ、freestanding の停止機構
- ジェネリクス構文における `>>` の解決（下記 Revalidation Triggers に申し送る）

## Boundary Commitments

### This Spec Owns

- **字句と構文**: トークン `Shl` / `Shr`、`<<` と `>>` の字句化、`Precedence::Shift` の位置
- **shift の型規則**: `BinaryKind::Shift` の受理集合（整数のみ）と結果型（左オペランド型）
- **定数 shift 量のコンパイル時診断**: 値と文面、判定の位置（型確定時）
- **shift 用検査計画**: `CheckedOp::Shl` / `CheckedOp::Shr` と、その計画が付く条件
- **shift ヘルパ本体**: shift 量の検査、ビットモデルの左 shift、算術右 shift を移植可能な
  C で書く形（`shift_helper`）
- **算術 harness の shift 行**: 16 通りのヘルパに対する停止行・非停止行
- **継続検証**: C11/C23全件レーンへshift fixtureを加える。Ubuntu 24.04上のGCC 14 / Clang 18を明示し、未対応・失敗をSKIPしない

### Out of Boundary

- 生成 C の識別子の命名規則（`c-target-name-safety`。本仕様は `NameRegistry` から
  `cyan_checked_shl_<型>` 等の名前を受け取るだけ）
- 停止の入口 `cyan_trap` の本体と非置換の不変条件（`checked-integer-arithmetic`）
- 二項演算をコンマ形へ落とす `CheckedCallEmitter` と一時変数の割り当て（同上。本仕様は
  この経路に**手を入れず**、計画の付いた二項演算として乗るだけ）
- 型不一致の診断文面、リテラルの値域診断、整数定数式の範囲（`core-type-checking-and-inference`）
- ビット論理演算子、複合代入、明示 wrap 演算、ジェネリクス

### Allowed Dependencies

- `src/types.rs` の `CheckedOp` / `ArithmeticPlan` — 列挙子を 2 つ足す。`ArithmeticPlan` の形は変えない
- `src/semantic/typing.rs` の `type_infix` / `TypeResult::finalize` / `eval_integer_const` /
  `report_zero_divisor` の形 — 診断の前例として同じ形を使う。`eval_integer_const` は呼ぶだけ
- `TypeResult::PendingInt` の保留群 — `operations` の要素へ shift 量の定数を運ぶ欄を足す。
  `checked-integer-arithmetic` の「保留群の構造変更」と
  `core-type-checking-and-inference` の「TypeResult / Expectation の形・期待型伝播」の
  再検証条件に当たる。完了条件は Testing Strategy の Revalidation に集約する
- `src/cnames.rs` の `NameRegistry` / `checked_op_name` — 名前の確保。列挙子の追加に伴う
  網羅 match の更新だけ
- `src/codegen/arithmetic.rs` の `checked_helper` — 入口を共有し、shift の本体は同 module 内の
  別関数へ委譲する
- `src/codegen.rs` の prelude と `creserved::TYPEDEFS` — shift の左辺が狭い型でも
  `u64` typedef をヘルパより先に利用できることに依存する。命名manifestは変更しない
- 生成 C は C99 の範囲（`static inline`、`<stdint.h>` の限界マクロ、固定幅 typedef）。
  外部 crate を追加しない

### Revalidation Triggers

- **`bitwise-logic-operators`（後続）**: `Precedence` の段の並び、`BinaryKind` の受理集合、
  `CheckedOp` の集合、harness の件数（60）。いずれかを変えるなら本仕様の traceability を再確認する
- **ジェネリクス構文の導入**: `>>` は 1 トークンである。`Vec<Vec<T>>` の閉じ括弧は
  構文解析側で `Shr` を `Gt` 2 個へ割る（Rust 方式）ことを前提にする。字句解析へ文脈を持ち込まない
- **複合代入の導入**: `<<=` は現在 `Shl` + `Assign` に字句化され、構文エラーになる。
  複合代入 spec は字句化を変える
- **`explicit-wrapping-operations`**: 幅で剰余を取る shift を明示演算として足すなら、
  `shift_helper` の検査部を持たない別ヘルパになる。本仕様のヘルパは変えない
- **`TypeResult::PendingInt` の再変更**: 保留群が shift 量の定数を運ぶ欄を落とすと、
  `1 << 40` の診断が消えて実行時停止へ退行する
- **prelude の型定義の条件付き出力・順序変更**: `u8` だけを使う shift でも `u64` を
  ヘルパより先に出す契約を再検証する。未使用型の抑止を本仕様では導入しない

## Architecture

### Existing Architecture Analysis

`checked-integer-arithmetic` が確立した経路は、**新しい二項 `CheckedOp` を足すだけで
そのまま shift へ効く**。再利用する機構と追加が必要な箇所を次に区別する。

| 経路 | 現状 | shift に対する振る舞い |
|---|---|---|
| `cnames.rs` のヘルパ命名 | `checked_operations()` の順に `cyan_checked_{op}_{型}` を確保 | `checked_op_name` に `"shl"` / `"shr"` を足せば `cyan_checked_shl_i32` 等が出る |
| `cnames.rs` の一時変数 | `plan.op != CheckedOp::Neg` の位置に 1 つ割り当て | shift は二項なので自動的に一時変数を得る |
| `codegen.rs:639-652` のコンマ形 | 計画のある `Infix` を `(tmp = 左, helper(tmp, 右))` へ | 計画があるので shift も同じ形で出る。`CBinaryOp::from_operator` には到達しない |
| `codegen.rs:319` の `needs_trap` | `checked_operations()` が空でなければ `cyan_trap` を出す | shift ヘルパは常に停止経路を持つので条件が正しく成立する |
| prelude の出力順 | `cyan_trap → cast → arithmetic → float` | 変更なし。shift ヘルパは arithmetic 群に並ぶ |
| `run_arith.ps1` | 行数を `--count` から取る | 行数の取得と判定を再利用。Std引数でC11/C23を選び、件数コメントは実装時に60へ更新 |

更新漏れの検出方法は一様ではない。

| 箇所 | 更新漏れの結果 | 対応 |
|---|---|---|
| `checked_op_name`、`checked_helper` の網羅match、`op_slug`、harness内の `match op` | コンパイルエラー | 新しい2演算を追加。委譲後の網羅matchにも到達不能なshift枝は必要 |
| parserの `get_precedence`、`has_infix_parse_fn`、`parse_infix` | wildcard / `matches!` によりビルド成功、shiftは構文エラー | 3か所を更新し、ASTテストで検出 |
| `BinaryKind::of`、`checked_op_of` | 型検査時のpanic | 文字列 `<<` / `>>` を追加 |
| `yields_its_operand_type` | 偽を返し、保留せず既定型に早期確定 | Shiftを追加し、比較からu64を受け取るテストで検出 |
| `lift_pending` の整数限定条件 | `PendingFloat` が合流して `float_op_of` でpanic | RemainderとShiftでは整数保留同士だけを許す |
| `there_are_exactly_44_valid_arithmetic_plans` の演算子配列・件数 | 古い44通りのままテスト成功 | 2演算追加、関数名・期待件数・説明を60通りへ更新 |
| `CBinaryOp::from_operator` | 計画の無いshiftでpanic | ここにshiftは追加せず、受理されたshiftすべてに計画が付くことを検証 |

**保留の持ち上げ**は、オペランドへ供給する期待型が無い（`supply.is_none()`）、
演算がオペランド型を返す、左右の保留群が合流可能、という条件で起きる。
Shiftでは左右とも `PendingInt` に限る。`let x: u64 = 1 << 40;` と戻り値型i32の
`return 1 << 3;` は期待型を供給するので、この経路の検証にはならない。
`let z = 1 << 40;` は保留後に既定i32で診断し、`(1 << 40) < y`（`y: u64`）は
比較相手からu64を受け取って受理する。幅が確定するまで定数量と位置を保持する。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    Token[token]
    Lexer[lexer]
    Parser[parser]
    Types[types]
    Typing[semantic typing]
    Validated[validated]
    CNames[cnames]
    Arithmetic[codegen arithmetic]
    Codegen[codegen]
    Harness[codegen tests harness]

    Token --> Lexer
    Lexer --> Parser
    Parser --> Typing
    Types --> Typing
    Typing --> Validated
    Validated --> CNames
    Validated --> Codegen
    CNames --> Codegen
    Arithmetic --> Codegen
    Arithmetic --> Harness
```

**Architecture Integration**:

- **Selected pattern**: research.md の Option C。検査計画・命名・停止入口・コンマ形は
  `checked-integer-arithmetic` の 1 本を共有し、ヘルパ本体の組み立てだけを同 module 内の
  別関数 `shift_helper` へ分ける。既存算術の本体を保ったまま、ビット再解釈と算術右shiftの
  移植性を一か所で確認するための局所関数であり、新しい公開境界や汎用層は設けない。
  算術側にも乗算の個別処理はあるため、分岐の形が違うこと自体を分離の理由にはしない
- **Domain boundaries**: `lexer` / `parser` が受理と結合の強さを、`typing` が型規則と
  コンパイル時診断と計画の記録を、`codegen/arithmetic` がヘルパ本体を持つ。
  名前は `cnames`、停止は `cyan_trap`、コンマ形は `codegen` の既存経路が持つ。重なりは無い
- **Existing patterns preserved**: 位置を鍵にした側表、`ValidatedProgram` 経由の引き口、
  `static inline` ヘルパ、使われた組だけを出す prelude、`-Wall -Wextra -Werror` の harness
- **Dependency direction**: `token → lexer → parser → types → typing → validated → cnames →
  codegen`。`codegen/arithmetic` は `types` と `cnames::integer_name` だけを見る。逆向きの
  import は誤りとして扱う
- **Steering compliance**: 外部 crate なし。生成 C は C99 の範囲。原則 6「Readable Generated
  Code」と原則 8「Compile-time capability」の緊張は下記 Design Decisions に記す

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|-------|------------------|-----------------|-------|
| Compiler | Rust 2024 edition、外部 crate なし | 字句・構文・型検査・生成の追加 | 既存スタックのまま |
| Generated C | C99 以上 | shift ヘルパ、既存のコンマ形 | 符号なし演算の剰余、`static inline`、限界マクロは C99 |
| C headers | `<stdint.h>` の `INT{W}_MAX` / `INT{W}_MIN` | 符号付き結果の再解釈と検査の境界 | 先行仕様が無条件 include 済み |
| Test oracles | gcc / clang × `-O0` / `-O2`、C11/C23 | shift E2E と harness | 両規格版の全件レーンで8構成を検証 |
| Test oracles | gcc / clang `-Wall -Wextra -Werror` | harness の警告ゲート | 符号なしヘルパに `rhs < 0` を書くと常偽比較で落ちる |

## File Structure Plan

### Directory Structure

```
src/
├── token.rs                 # TokenType::Shl / Shr を追加
├── lexer.rs                 # `<<` / `>>` の字句化（`<=` `>=` より先に判定しない。次の文字で分岐）
├── parser.rs                # Precedence::Shift と構文解析の3か所を更新
├── semantic.rs              # 保留群の既存単体テストを維持し、shiftの経路テストを追加
├── types.rs                 # CheckedOp::Shl / Shr を追加
├── semantic/typing.rs       # BinaryKind::Shift、report_shift_count、PendingInt.operations の欄追加
├── cnames.rs                # checked_op_name に "shl" / "shr"
├── codegen/arithmetic.rs    # checked_helper が Shl / Shr を shift_helper へ委譲
└── codegen/tests.rs         # harness へ shift 16 通りの行を追加、44 → 60
tests/
├── arithmetic_checks.rs     # コンマ形の対象に << >> を追加、CBinaryOp 非到達の固定
├── type_diagnostics.rs      # shift の型診断・定数 shift 量診断・F8 の分断・& の非受理
├── arith/run_arith.ps1      # StdでC11/C23を選択。shift実装時に件数を60へ更新
├── e2e/cases/               # 新規ケース（値の一致、停止 direct/call、評価順序）
└── snapshot/expected/       # 新規ケースの期待 C だけを追加。既存 64 件は変えない
.kiro/steering/
├── tech.md                  # Arithmetic Harness の 44 → 60、Integer Left Shift の「未実装」を更新、右 shift の規則を追記
└── roadmap.md               # 本 spec のチェック
```

### Modified Files

- `src/token.rs` — **ShiftTokens**。`Shl`（`<<`）と `Shr`（`>>`）を Operators 群へ足す。
- `src/lexer.rs` — **ShiftTokens**。`'<'` の分岐で `peek_char() == '<'` なら `Shl`、`'='` なら
  `LtEq`、それ以外は `Lt`。`'>'` も同形。`LtEq` の分岐と同じく `literal` を 2 文字で組み立てる。
  `literal` を落とすと `Expression::Infix.operator` が `"<"` になり `BinaryKind::of` が比較へ誤配する。
- `src/parser.rs` — **ShiftPrecedence**。`Precedence::Shift` を `LessGreater` の直後・`Sum` の直前へ
  挿入する。`#[derive(PartialOrd)]` の宣言順が順位そのものなので、位置が契約である。
  `get_precedence`、`has_infix_parse_fn`、`parse_infix` のInfix生成分岐の3か所へ
  `Shl | Shr` を足す。いずれも追加漏れをRustの網羅性検査だけでは検出できない。
- `src/types.rs` — **ShiftPlan**。`CheckedOp::Shl` / `CheckedOp::Shr`。`ArithmeticPlan { op, ty }` の
  `ty` は左オペランドの型であり、shift 量の型でもある（左右同型）。
- `src/semantic/typing.rs` — **ShiftTyping** と **ShiftCountDiagnostic**。`BinaryKind::Shift`、
  `checked_op_of` の 2 分岐、`report_shift_count`、`PendingInt.operations` の要素へ
  shift 量の定数と位置を運ぶ欄、`finalize` での判定。
- `src/cnames.rs` — `checked_op_name` に `Shl => "shl"`、`Shr => "shr"`。他は変更なし。
- `src/codegen/arithmetic.rs` — **ShiftHelpers**。`checked_helper` の先頭で `Shl | Shr` を
  `shift_helper(plan, name, trap)` へ委譲する。
- `src/codegen/tests.rs` — **ArithHarness**（拡張）。`op_slug` の 2 分岐、`build_arith_harness` の
  演算子配列と `match op` にshift行を追加。`emit_arith_harness` と
  `there_are_exactly_44_valid_arithmetic_plans` の件数・関数名・説明を60へ揃える。
- `src/semantic.rs` — **ShiftTyping / ShiftCountDiagnostic** の保留・既知経路の単体テスト。
  既存の入れ子・左右合流テストの入力とassertionを維持する。
- `tests/arith/run_arith.ps1` — Std引数を追加し、C11/C23の各4構成、計8構成を実行する。行ごとの判定を維持し、shift実装時に件数コメントを60へ更新する。
- `.github/workflows/ci.yml` — Ubuntu 24.04、GCC 14 / Clang 18を明示し、C23必須プローブ・C11/C23全件検証・ログ保存を行う。
- `tests/arithmetic_checks.rs` / `tests/type_diagnostics.rs` — 統合テストの追加。
- `tests/e2e/cases/` と `tests/snapshot/expected/` — 新規 fixture。snapshot は E2E と同じ
  `cases/` を入力にするため、E2E ケースを足せば snapshot の期待 C も同数増える。
- `.kiro/steering/tech.md` / `roadmap.md` — feature検証前に実装説明と検証待ちの状態を更新し、GO後に検証済みの状態を記録する。

## System Flows

### shift 式の型付けと計画の記録

```mermaid
flowchart TB
    Infix[type_infix で Shift と判定] --> Pending{supplyが無く左右とも整数保留か}
    Pending -->|Yes| Lift[整数保留群へ位置と演算と定数量を積む]
    Lift --> Finalize[finalize で期待型から型を確定]
    Finalize --> FitsLit{リテラルが型に収まるか}
    FitsLit -->|No| LitDiag[既存のリテラル診断]
    FitsLit -->|Yes| CountP{定数量が 0 以上 W 未満か}
    CountP -->|No| CountDiag[shift 量の診断 C を出力しない]
    CountP -->|Yes| RecordP[ArithmeticTable へ計画を記録]
    Pending -->|No| Accept{両オペランドが整数か}
    Accept -->|No| TypeDiag[does not accept 診断]
    Accept -->|Yes| Same{左右が同型か}
    Same -->|No| MismatchDiag[expected found 診断]
    Same -->|Yes| CountK{右が整数定数式で値域外か}
    CountK -->|Yes| CountDiag
    CountK -->|No| RecordK[ArithmeticTable へ計画を記録]
```

判定の順序を固定する理由。既知経路では**型不一致を shift 量の診断より先に**出す。shift 量の
診断は左オペランドの幅で定義されるため、左右の型が食い違う式に幅の診断を重ねると、
どちらの幅で判定したかが読み手に見えない。`report_zero_divisor` が不一致より先にあるのは
  ゼロが幅に依存しないためで、shift はその前例に従わない。保留経路では群内のリテラル診断が
先に出る。その場で確定する `1i8 << 200` も、`200` が `i8` に収まらず既存のリテラル診断だけになり、
shift 量の診断は出ない（requirements R2 の注記、レビュー F8）。

### shift ヘルパの実行

```mermaid
flowchart TB
    Call[helper tmp rhs] --> Neg{符号付きで rhs が負か}
    Neg -->|Yes| Trap[cyan_trap 復帰しない]
    Neg -->|No| Width{rhs が W 以上か}
    Width -->|Yes| Trap
    Width -->|No| Op{演算}
    Op -->|Shl| Bits[u64 で左へずらし幅 W へ切り詰める]
    Bits --> Signed{符号付きで最上位ビットが 1 か}
    Signed -->|Yes| Reinterp[2 の補数として負値へ再解釈]
    Signed -->|No| Ret[そのまま返す]
    Reinterp --> Ret
    Op -->|Shr| NegL{符号付きで lhs が負か}
    NegL -->|Yes| Floor[恒等式で負の無限大方向へ丸める]
    NegL -->|No| Plain[C の右 shift そのまま]
    Floor --> Ret
    Plain --> Ret
```

shift 量の検査は演算の前に必ず置く（R2.4）。符号なしヘルパには負の検査を書かない。
shift 量も符号なしなので到達不能であり、`-Wextra` が常偽比較として拒否する（レビュー F7）。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|-------------|---------|------------|------------|-------|
| 1.1 | `<<` `>>` を受理する | ShiftTokens, ShiftPrecedence | `TokenType::Shl` / `Shr` | — |
| 1.2 | 非整数オペランドは診断 | ShiftTyping | `BinaryKind::accepts` | 型付け |
| 1.3, 1.4 | 式の型は左オペランドの Cyan の型 | ShiftTyping, ShiftHelpers | `BinaryKind::result`、ヘルパの戻り値型 | 型付け |
| 1.5 | 加減算より弱く比較より強い | ShiftPrecedence | `Precedence::Shift` の位置 | — |
| 1.6, 1.7 | `1 + 2 << 3` = 24、`1 << 2 + 3` = 32 | ShiftPrecedence, ShiftTyping | 保留経路の AST 形と E2E の値 | 型付け |
| 1.8 | `& \| ^ ~` を導入しない | ShiftTokens | 字句化の分岐を足さない | — |
| 1.9 | 左右異型は既存の不一致診断 | ShiftTyping | `left_type != right_type` | 型付け |
| 2.1 | 実行時の負の量で停止 | ShiftHelpers, ArithHarness | `rhs < 0`（符号付きのみ） | ヘルパ実行 |
| 2.2, 2.3 | 実行時の幅以上で停止、幅は Cyan の型 | ShiftHelpers, ArithHarness | `rhs >= W`、`W = integer_bits(plan.ty)` | ヘルパ実行 |
| 2.4 | 値域内なら R3 / R4 の値 | ShiftHelpers | 検査を演算の前に置く | ヘルパ実行 |
| 2.5 | 定数の値域外はコンパイル時診断 | ShiftCountDiagnostic | `report_shift_count`、`finalize` | 型付け |
| 2.6 | 非定数は拒否しない | ShiftCountDiagnostic | `eval_integer_const` が `None` なら判定しない | 型付け |
| 2.7 | 剰余・0・飽和にしない | ShiftHelpers, ArithHarness | harness の `1 << W` 行が停止する | ヘルパ実行 |
| 3.1, 3.2, 3.3 | 幅 W のビット列を左へ、2 の補数 | ShiftHelpers, ArithHarness | `shift_helper` の Shl 本体 | ヘルパ実行 |
| 3.4 | 桁落ち・負値・符号変化で停止しない | ShiftHelpers, ArithHarness | Shl 本体で `trap` を呼ぶのは量の検査だけ。再解釈の分岐は値を返す | ヘルパ実行 |
| 3.5 | 飽和させない | ArithHarness | `(MAX, 1)` 行の期待値が `MAX` でない | — |
| 3.6 | 処理系と最適化に依存しない | ShiftHelpers, ArithHarness | 定義済み演算の論証・本体完全一致・8構成の実行 | — |
| 4.1, 4.2 | 負の無限大方向へ丸める、負値にも適用 | ShiftHelpers, ArithHarness | Shr 本体の恒等式 | ヘルパ実行 |
| 4.3 | 処理系と最適化に依存しない | ShiftHelpers, ArithHarness | 非負値だけをずらす論証・本体完全一致・8構成の実行 | — |
| 4.4 | 量の検査以外で停止しない | ShiftHelpers | Shr 本体で `trap` を呼ぶのは量の検査だけ | ヘルパ実行 |
| 4.5 | 論理右 shift にしない | ArithHarness | `(-1, 1)` 行の期待値が `-1` | — |
| 5.1, 5.2, 5.5 | 演算前に失敗、復帰せず、結果を渡さない | TrapEntry（先行仕様）, ShiftHelpers | `cyan_trap` | ヘルパ実行 |
| 5.3 | hosted で非正常終了を観測 | TrapEntry（先行仕様） | `abort` | — |
| 5.4 | 先行仕様と同じ停止 | ShiftHelpers | `checked_helper` の `trap` 引数を共有 | — |
| 5.6 | 検査の有無と結果が環境に依存しない | ArithHarness | 8構成の行ごとの終了コード | — |
| 5.7 | profile によらず常に検査 | ShiftHelpers | 検査を無条件に出す | — |
| 6.1, 6.2, 6.4 | 左を先に 1 回、右を 1 回 | CheckedCallEmitter（先行仕様） | コンマ形。計画が付くので同形 | — |
| 6.3, 6.5 | 内側で失敗すれば外側へ到達しない | CheckedCallEmitter（先行仕様） | 入れ子の同形 | — |
| 6.6 | 順序と回数が環境に依存しない | CheckedCallEmitter（先行仕様） | 8構成で実行するspinケース | — |
| 7.1 | 既存 E2E の受理と終了コード | ShiftTyping, ShiftHelpers | 既存分岐を変えない。E2E lane が oracle | — |
| 7.2 | shift を含まない生成 C は不変 | ShiftHelpers | `checked_operations()` 由来のみ出力。snapshot 既存 64 件不変 | — |
| 7.3 | 型検査の受理と拒否を変えない | ShiftTyping | `BinaryKind::Shift` 以外の分岐を変えない | — |
| 7.4 | 既存の算術検査を変えない | ShiftHelpers, ArithHarness | 既存44ヘルパと全既存行の期待値を維持、Revalidation参照 | — |

## Components and Interfaces

| Component | Domain/Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|-----------|--------------|--------|--------------|------------------|-----------|
| ShiftTokens | Lexing / token, lexer | `<<` `>>` を 1 トークンで切り出す | 1.1, 1.8 | — | State |
| ShiftPrecedence | Parsing / parser | 結合の強さを C・Rust と同じ位置に置く | 1.1, 1.5, 1.6, 1.7 | ShiftTokens (P0) | State |
| ShiftTyping | Analysis / typing | 受理・結果型・同型要求・計画の記録 | 1.2, 1.3, 1.4, 1.9, 7.3 | BinaryKind (P0), ArithmeticTable (P0) | State |
| ShiftCountDiagnostic | Analysis / typing | 定数 shift 量の値域外をコンパイル時に診断 | 2.5, 2.6 | eval_integer_const (P0), PendingInt (P1) | Service |
| ShiftHelpers | Generation / codegen arithmetic | shift ヘルパ本体を移植可能な C で組む | 1.3, 1.4, 2.1–2.4, 2.7, 3.1–3.6, 4.1–4.4, 5.1, 5.2, 5.4, 5.5, 5.7, 7.2, 7.4 | ArithmeticPlan (P0), TrapEntry (P0) | Service |
| ArithHarness | Verification / codegen tests | 16 通りの shift ヘルパを実行で確かめる | 2.1, 2.2, 2.7, 3.1–3.6, 4.1–4.5, 5.6, 7.4 | ShiftHelpers (P0) | Batch |

### Lexing / Parsing

#### ShiftTokens

| Field | Detail |
|-------|--------|
| Intent | `<<` と `>>` を 1 トークンとして切り出し、`<=` `>=` `<` `>` と区別する |
| Requirements | 1.1, 1.8 |

**Responsibilities & Constraints**

- `'<'` を読んだら次の 1 文字で 3 分岐する。`'<'` → `Shl`、`'='` → `LtEq`、それ以外 → `Lt`。
  `'>'` も同形。3 文字目は見ない。
- `>>` は 1 トークンである。将来のジェネリクスで `Vec<Vec<T>>` の閉じが `Shr` に
  なる衝突は、構文解析側で `Shr` を `Gt` 2 個として消費する（Rust の token splitting）。
  字句解析へ文脈を持ち込まない。
- `<<=` は `Shl` `Assign` の 2 トークンになり、構文解析が `expected an expression, found `=``
  で拒否する。複合代入の spec が字句化を変えるまではこの診断で足りる。
- `&` `|` `^` `~` は引き続き `UnknownCharacter` である。分岐を足さない。

**Contracts**: State [x]

##### State Management

- State model: `TokenType::Shl` / `TokenType::Shr`。`literal` は `"<<"` / `">>"`。
- 不変条件: `Expression::Infix.operator` は `literal` から作られるため、`Shl` の `literal` が
  `"<"` になると型検査が比較へ誤配する。`LtEq` の分岐と同じく 2 文字を組み立てる。

**Implementation Notes**

- Validation: `a<<b`、`a<<=b`、`a< <b`、`a<=b`、`a>>b`、`a>=b` の 6 通りのトークン列を単体テストで固定する。

#### ShiftPrecedence

| Field | Detail |
|-------|--------|
| Intent | shift を加減算より弱く、比較より強い位置で中置として解析する |
| Requirements | 1.1, 1.5, 1.6, 1.7 |

**Responsibilities & Constraints**

- `Precedence` へ `Shift` を `LessGreater` の直後、`Sum` の直前に挿入する。
  `#[derive(PartialOrd)]` の宣言順が順位なので、この位置が契約である。
- `get_precedence`、`has_infix_parse_fn`、`parse_infix` のInfix生成分岐に `Shl | Shr` を登録する。
- 左結合。`a << b << c` は `(a << b) << c`。既存の Pratt ループがそう扱う。
- 生成 C 側に `<<` の優先順位表（`CBinaryOp`）を足さない。受理された shift はすべて
  ヘルパ呼び出しへ落ちるので、C の演算子として出る経路が無い。

**Contracts**: State [x]

##### State Management

- State model: `Precedence::Shift` の 1 変種。
- 不変条件: `1 + 2 << 3` の AST は `Infix(<<, Infix(+, 1, 2), 3)`、`1 << 2 + 3` は
  `Infix(<<, 1, Infix(+, 2, 3))`、`a < b << c` は `Infix(<, a, Infix(<<, b, c))`。

**Implementation Notes**

- Validation: 上の 3 形と、`2 * 1 << 3` が `(2 * 1) << 3` になることを AST の単体テストで固定する。
  値は E2E で 24 と 32 を返す（下記 Testing Strategy）。
- Risks: `Precedence` の順序変更は `bitwise-logic-operators` が触る。そちらで比較との
  位置を決めるとき、本仕様の 3 形を壊さないことを Revalidation Trigger に載せた。

### Analysis

#### ShiftTyping

| Field | Detail |
|-------|--------|
| Intent | shift の受理集合・結果型・左右同型を型規則として持ち、検査計画を記録する |
| Requirements | 1.2, 1.3, 1.4, 1.9, 7.3 |

**Responsibilities & Constraints**

- `BinaryKind::Shift` を足す。`of("<<" | ">>")`、`accepts = is_integer()`、
  `result = operand`、`yields_its_operand_type = true`、`divides = false`。
- 期待型の供給は `Arithmetic` と同じ扱い（式全体の期待型が整数なら両側へ渡す）。
  `x: u8` に対する `x << 3` の `3` はこれと `finalize_operand` で `u8` になる。
- 左右同型の要求は既存の `left_type != right_type` 診断がそのまま担う。
  `BinaryKind::result` の signature（1 引数）は変えない。
- `supply.is_none()` かつ左右が `PendingInt` のときだけ、shiftの保留を持ち上げる。
  `lift_pending` の整数限定条件を `Remainder | Shift` へ拡張し、`PendingFloat` の合流を
  拒否する。`1.0 << 2.0` / `1.0 >> 2.0` は型確定・非整数診断へ進み、
  `float_op_of` を呼ばない。接尾辞付き、混在、期待型付きも非整数の受理へ変えない。
- 型確定後の浮動小数拒否も `Remainder | Shift` とし、既存の剰余と同じく演算子位置に
  `does not accept` を1件出す。これはpanicへのguard追加ではなく、整数限定演算の受理境界である。
- 計画の記録は既存の `Arithmetic | Remainder` の条件へ `Shift` を足すだけ。
  `ArithmeticPlan { op: Shl | Shr, ty: 左オペランド型 }`。
- `checked_op_of` に `"<<" => Shl`、`">>" => Shr` を足す。
- 浮動小数・bool・構造体・配列の shift は `accepts` が拒否し、
  既存の「`<<` does not accept `f64`」形の診断になる。
- 共有する分岐の対象集合は拡張するが、既存演算子の受理・診断・計画は維持する（7.3）。

**Dependencies**

- Inbound: `type_infix`, `TypeResult::finalize` (P0)
- Outbound: `ArithmeticTable::record` (P0)

**Contracts**: State [x]

##### State Management

- State model: `ArithmeticTable` の要素として `(site, ArithmeticPlan { Shl | Shr, ty })`。
  既存の表と同じ形。鍵は shift 式全体の位置。
- 不変条件: 受理された shift には必ず計画が付く。計画の無い shift が `codegen` に
  届くことは無い。

**Implementation Notes**

- Validation: 下記の診断・経路表を使う。受理ケースではC出力だけでなく、演算位置の
  `ArithmeticPlan` の型と演算子を確認する。非整数ケースは診断とC非出力、panicしないことを確認する。
- Risks: `Shift` を `Arithmetic` に混ぜると `report_zero_divisor` の `divides` と
  `float_op_of` の分岐へ流れ込む。別種別にする。

#### ShiftCountDiagnostic

| Field | Detail |
|-------|--------|
| Intent | 右オペランドが整数定数式で値域外なら、C を出力せずに診断する |
| Requirements | 2.5, 2.6 |

**Responsibilities & Constraints**

- 判定は `eval_integer_const(right)` が `Some(n)` を返す場合だけ行う。`None`（変数、関数呼び出し、
  二項演算を含む定数式）は判定しない。`1 << 2 + 3` の `2 + 3` は `None` なので実行時検査へ落ちる。
- 値域は `0 <= n < W`。`W` は左オペランドの Cyan の型のビット数。
- 診断は右オペランドの位置に 1 件。文面は
  `shift count `{n}` is out of range for `{型名}`: expected 0 to {W-1}`。
  負も幅以上も同じ文面で、値と型名から読み取れる。
- 診断後は `Poisoned` を返し、計画を記録しない。C は出力されない（既存 gate）。
- **その場で確定する経路**（期待型を供給する場合、または保留の持ち上げ条件を満たさない場合）: `left_type != right_type` の判定の**後**、
  計画の記録の前に呼ぶ。
- **保留経路**（`supply.is_none()` かつ左右とも `PendingInt`）: `PendingInt.operations` の要素に
  shift 量の定数と位置を運び、`finalize` がリテラルの値域判定を終えた後、計画の記録の前に
  判定する。リテラルが収まらなければ既存の診断だけを出して `None` を返す（F8）。
- 型付けの順序と `eval_integer_const` の範囲は変えない。

**Dependencies**

- Inbound: `type_infix`（既知経路）, `TypeResult::finalize`（保留経路） (P0)
- Outbound: `eval_integer_const`, `integer_bits` 相当の幅計算 (P0)

**Contracts**: Service [x]

##### Service Interface

```rust
// src/semantic/typing.rs

/// 保留のまま `type_infix` を抜けた検査付き演算 1 件。
/// shift は R2.5 の判定に左オペランドの幅を要するため、定数の量を型確定まで運ぶ。
pub(crate) enum PendingIntOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Shl { count: Option<(i128, Span)> },
    Shr { count: Option<(i128, Span)> },
}

// TypeResult::PendingInt { literals, operations: Vec<(Span, PendingIntOp)> }
// 先頭のSpanは演算全体、countのSpanは右オペランド。Noneは整数定数式でない量。
// 確定時に各変種をCheckedOpへ写す。Add等には定数量を格納できない。

/// 定数の shift 量が値域外なら診断を 1 件積んで `true` を返します。
/// 既知経路は `&mut cx.diagnostics`、保留経路は `finalize` の `diagnostics` を渡します。
fn report_shift_count(
    width: IntWidth,     // 左オペランドの型の幅
    signed: bool,        // 診断文面の型名に使う
    count: i128,
    count_span: Span,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool;
```

- Preconditions: `width` と `signed` は確定済みの左オペランドの整数型に由来し、
  `count` と `count_span` はそのshiftの右オペランドに由来する。
- Postconditions: 値域外なら右オペランド位置へ1件追加しtrue、値域内なら追加せずfalse。
  対象shiftの型付けが失敗している場合は呼ばれない。別の部分式の診断件数は統一しない。
- Invariants: `PendingFloat.operations` は変えない

**Implementation Notes**

- Integration: `merge_pending` は左右のoperationsを順序を保って結合する。演算位置と
  shift量の位置を取り違えず、入れ子・左右両枝の計画と診断情報を保持する。
- Validation: 次表を `<<` / `>>` の両方で検査する。表では `<<` を代表表記とする。
  型付き変数は関数引数とし、`return` は戻り値型i32の関数に置く。

| 入力・文脈 | 経路 | 期待 |
|---|---|---|
| `1u8 << 8` / `1i32 << 32` / `1i32 << -1` | その場で確定 | 各1件のshift量診断 |
| `let z = 1 << 40;` | 保留→既定i32 | shift量診断1件 |
| `(1 << 40) < y`、`y: u64` | 内側保留→比較相手のu64 | 診断0件、内側の計画はu64 |
| `(1 << 8) < y`、`y: u8` | 内側保留→比較相手のu8 | shift量診断1件 |
| `let x: u64 = 1 << 40;` | 期待型を供給 | 診断0件、計画はu64 |
| `return 1 << 3;` | 期待型を供給 | 診断0件、計画はi32 |
| `1i8 << 7` / `x << n`、`x,n: i8` | その場で確定 | 診断0件、計画はi8 |
| `1i8 << 200` / `1i8 << -129` | リテラル型確定で失敗 | 各リテラル診断1件、shift量診断なし |
| `1i8 << 8i32` | 型不一致 | 型不一致1件、shift量診断なし |
| `1u8 << -1` | 符号なし型で単項マイナスを拒否 | 単項マイナス診断1件、shift量診断なし |
| `let b: bool = 1 << 40;` | boolは供給せず保留→既定i32へfallback | shift量診断1件、C非出力 |
| `1.0 << 2.0` / `1.0f32 << 2.0f32` / `1 << 2.0` / `1.0 << 2` | 整数保留へ合流させず型確定 | 各非整数診断1件、C非出力、panicなし |
| `let x: i32 = 1.0 << 2.0;` | 期待型あり、整数型には変換しない | 非整数診断1件、C非出力、panicなし |
| `true << false` | 受理集合外 | 左右の位置に非整数診断各1件、計2件。C非出力、panicなし |
| 構造体同士 / 配列同士 | 受理集合外 | 非整数診断、C非出力、panicなし |

保留診断だけを落とす誤実装は `let z` とu8比較の行で、早期i32確定はu64比較の行で検出する。
`let z = (1 << 40) + 3000000000;` は保留群のリテラル値域診断だけになる。
同じ式の `z: i32` 注釈付きでは内側のshift量診断1件だけになる。
左右の部分式は走査するが、左がPoisonedなので外側の型確定へ進まず、右の保留リテラルの値域診断は出ない。
両者ともCを出さず、診断の種類を揃えるために既存の型付け順序を変えない。
`let z = (1 << 40) + (1 << 50);` は保留群内に不正量が複数ある場合である。
この群の全件列挙は要求せず、実際の不正量の位置に1件以上2件以下を報告してCを出力しない。
単独の各shiftを見逃してよいという意味ではなく、両量それぞれの単独ケースも診断する。

### Generation

#### ShiftHelpers

| Field | Detail |
|-------|--------|
| Intent | shift 量の検査、ビットモデルの左 shift、算術右 shift を C の未定義動作・処理系定義動作に依存せず組む |
| Requirements | 1.3, 1.4, 2.1, 2.2, 2.3, 2.4, 2.7, 3.1–3.6, 4.1–4.4, 5.1, 5.2, 5.4, 5.5, 5.7, 7.2, 7.4 |

**Responsibilities & Constraints**

- `checked_helper(plan, name, trap)` の先頭で `Shl | Shr` を `shift_helper(plan, name, trap)` へ
  委譲する。算術側の `match (plan.op, signed)` には到達させない。`trap` を共有するので
  停止の入口は同じである（5.4）。
- 引数と戻り値は Cyan の型（`lhs: T, rhs: T -> T`）。1.3 と 1.4 はこの signature が与える。
- 検査は必ず本体の先頭。`W = integer_bits(plan.ty)`。符号付きは `rhs < 0 || rhs >= W`、
  符号なしは `rhs >= W` だけ（負は表現不能。`-Wextra` が常偽比較を拒否する）。
- **左 shift は `u64` の中でずらし、Cyan の幅へ切り詰める**。`u64` の typedef は prelude が
  無条件に出すので、`u8` だけを使うプログラムでも参照できる。`(u64)lhs` は符号付き負値でも
  定義済み（6.3.1.3p2、法 2^64）で、`u64` は整数拡張を受けず、`<<` の左が符号なしなら
  結果は法 2^64 の剰余で定義済み（6.5.7p4）。`(uW)` への切り詰めは法 2^W で定義済み。
  2^64 ≡ 0 (mod 2^W) なので、符号付き負値を `u64` 経由で通しても幅 W のビット列は
  `lhs` の 2 の補数表現をずらしたものに一致する（3.1、3.2）。
- **符号付き左 shift の再解釈は範囲内の値だけを cast する**。符号なし → 符号付きの
  範囲外変換は確認済みの C11 / C17 / C23 では処理系定義（6.3.1.3p3）であり、R4 が閉じようと
  している依存と同じ種類なので使わない。`bits <= INTW_MAX` ならそのまま cast、
  そうでなければ `(iW)(bits - INTW_MAX - 1) + INTW_MIN`。減算の結果は `[0, 2^(W-1))` で
  cast 可能、加算は `[INTW_MIN, -1]` に収まり桁あふれしない（3.3）。
- **右 shift の非負は C の `>>` そのまま**（6.5.7p5 で定義済み）。**負値は恒等式**
  `-(-(lhs + 1) >> rhs) - 1` で負の無限大方向へ丸める。`lhs + 1` は `[MIN+1, 0]` で
  桁あふれせず、その符号反転は `[0, MAX]`、`>>` は非負なので定義済み、最後の符号反転と
  `-1` は `[MIN, -1]` に収まる。`-lhs` を `lhs == MIN` で計算しない。`~` を使わないので
  2 の補数以外の表現でも成り立つ（4.1、4.2、4.3）。
- 左 shift と右 shift のいずれも、`trap` を呼ぶ経路は shift 量の検査だけに限る。桁落ち、
  負の左オペランド、符号の変化を理由に停止も診断もしない（3.4、3.5、4.4）。符号付きの
  再解釈や負値の右 shift に要する分岐は値を返すためのものであり、この制約の対象ではない。
- profile を見ない。検査は無条件に出す（5.7）。
- ヘルパは `checked_operations()` に現れた組だけを出す。shift を含まないプログラムには
  1 行も足さない（7.2）。算術側の本体は 1 文字も変えない（7.4）。

**Dependencies**

- Inbound: prelude の出力（`codegen.rs` の arithmetic helpers 群） (P0)
- Inbound: `creserved::TYPEDEFS` の `u64` を先に出すprelude契約 (P0)
- Inbound: ArithHarness（`cyan_test_trap` を `trap` に渡す） (P1)
- Outbound: TrapEntry（先行仕様）— `trap` の名前 (P0)
- Outbound: `cnames::integer_name`、`integer_bits`、`integer_is_signed` (P0)

**Contracts**: Service [x]

##### Service Interface

```rust
// src/codegen/arithmetic.rs
pub(super) fn checked_helper(plan: &ArithmeticPlan, name: &str, trap: &str) -> String;
//   Shl | Shr は次へ委譲する
fn shift_helper(plan: &ArithmeticPlan, name: &str, trap: &str) -> String;
```

生成する形。`i8` と `u8` を代表に挙げる。他の幅は `8` と `INT8_*` が変わるだけである。

```c
static inline i8 cyan_checked_shl_i8(i8 lhs, i8 rhs) {
    if (rhs < 0 || rhs >= 8) { cyan_trap(); }
    u8 bits = (u8)((u64)lhs << rhs);
    if (bits <= (u8)INT8_MAX) { return (i8)bits; }
    return (i8)(bits - (u8)INT8_MAX - 1) + INT8_MIN;
}

static inline u8 cyan_checked_shl_u8(u8 lhs, u8 rhs) {
    if (rhs >= 8) { cyan_trap(); }
    return (u8)((u64)lhs << rhs);
}

static inline i8 cyan_checked_shr_i8(i8 lhs, i8 rhs) {
    if (rhs < 0 || rhs >= 8) { cyan_trap(); }
    if (lhs >= 0) { return (i8)(lhs >> rhs); }
    return (i8)(-(-(lhs + 1) >> rhs) - 1);
}

static inline u8 cyan_checked_shr_u8(u8 lhs, u8 rhs) {
    if (rhs >= 8) { cyan_trap(); }
    return (u8)(lhs >> rhs);
}
```

- Preconditions: `plan.ty` は整数型。`plan.op` は `Shl` または `Shr`
- Postconditions: 検査を通った場合にだけ R3 / R4 が定める値を返す。検査に失敗したら
  `trap` を呼び復帰しない
- Invariants: 本体に符号付きの `<<`、範囲外の符号なし → 符号付き cast、負値への `>>`、
  `MIN` の符号反転が現れない。狭い型の `u64` 経由の shift は整数拡張の影響を受けない

**Implementation Notes**

- Integration: `checked_op_name` が `"shl"` / `"shr"` を返せば名前は `cyan_checked_shl_i8` の
  形になる。命名規則は先行仕様のもの。
- Validation: 上記の代表Cと幅・符号の置換を正本として、生成器から独立に16通りの期待文字列を用意し、完全一致で単体テストする。
  禁止した演算形へ戻した誤実装が一致検査に失敗することを、演算対象と値域も含めて確認する。
  負値を直接 `>>` する誤実装もgcc/clangでは値が一致し得るため、実行結果だけを
  3.6 / 4.3の根拠にはしない。上記の範囲の論証、本体一致、8構成の実行を併用する。
  `-Wall -Wextra -Werror` は別途警告ゲートとする。
- Trade-off: `1 << 3` のような定数式も実行時ヘルパを通る。原則 8「Compile-time capability」
  との緊張は、`eval_integer_const` の範囲を広げないという Adjacent expectation を優先して
  受け入れる。原則 10 により C コンパイラのインライン化に任せる。
- Risks: 範囲外のunsigned→signed変換や負値への直接 `>>` への置換は、本体一致テストで検出する。
  代表Cの `(u8)INT8_MAX` は幅を明示する表記であり、安全性に必須のcastではない。
  省略時も狭い型は整数拡張後の差がintに収まり、広い型は通常算術変換で符号なしになる。
  根拠は、分岐後の減算結果が `[0, INTW_MAX]` に収まることである。

### Verification

#### ArithHarness（拡張）

| Field | Detail |
|-------|--------|
| Intent | 16通りのshiftヘルパの停止行と非停止行を8構成で実行する |
| Requirements | 2.1, 2.2, 2.7, 3.1–3.6, 4.1–4.5, 5.6, 7.4 |

**Responsibilities & Constraints**

- `build_arith_harness` へ `Shl` / `Shr` × 8 型を足し、ヘルパ本体は 60 になる。
  既存44ヘルパの本体と、全既存行の入力・期待値は変えない（7.4）。44は行数ではない。
- `emit_arith_harness` は callee ごとに停止行と非停止行の両方を要求するので、
  16 通りそれぞれに両方を置く。
- 行の期待値は既存の慣例どおり限界マクロと C の定数式で書く。`MIN` を 10 進で書かない。

**Contracts**: Batch [x]

##### Batch / Job Contract

- Trigger: 既存の `run_arith.ps1` が `emit_arith_harness` を名前指定で実行し、
  `--count` の行数だけ行ごとに1プロセスを起動する。C11/C23のgcc/clang × O0/O2を直列実行する。
  Std引数の既定はC11とし、CIではC11/C23を明示する。ログ名に規格版を含める。
- Input / validation: 下表の行。`W` は幅、`(a, b)` はヘルパの実引数。
- Output: 終了コード 0 だけが PASS。2（誤停止）と 3（停止せず戻る）が本仕様の oracle。
- Idempotency: `target/arith_harness.c` を削除してから生成する既存手順のまま。

| 演算 | 符号 | 行 | 期待 | 確認する基準 |
|---|---|---|---|---|
| Shl | 符号なし | `(1, W-1)` | `UINTW_MAX / 2 + 1` | 3.1 最上位ビットへ移動 |
| Shl | 符号なし | `(3, W-1)` | `UINTW_MAX / 2 + 1` | 3.1 上位ビットを捨てる（`3u8 << 7 = 128`） |
| Shl | 符号なし | `(UINTW_MAX, 1)` | `UINTW_MAX - 1` | 3.5 飽和しない、2.7 剰余でない |
| Shl | 符号なし | `(1, W)` | 停止 | 2.2、2.7（剰余なら `1`、0 なら `0` が返る） |
| Shl | 符号付き | `(1, W-1)` | `INTW_MIN` | 3.3 正から負へ（`1i8 << 7 = -128`） |
| Shl | 符号付き | `(-3, W-2)` | `INTW_MAX / 2 + 1` | 3.3 負から正へ（`-3i32 << 30`） |
| Shl | 符号付き | `(-7, W-1)` | `INTW_MIN` | 3.1 符号が変わらなくても上位を捨てる |
| Shl | 符号付き | `(-1, 2)` | `-4` | 3.4 負値を受理 |
| Shl | 符号付き | `(INTW_MIN, 0)` | `INTW_MIN` | 3.1 量 0 で値を保つ |
| Shl | 符号付き | `(INTW_MAX, 1)` | `-2` | 3.5 飽和しない、3.4 桁落ちで停止しない |
| Shl | 符号付き | `(1, W)` | 停止 | 2.2 |
| Shl | 符号付き | `(1, -1)` | 停止 | 2.1 |
| Shr | 符号なし | `(UINTW_MAX, W-1)` | `1` | 4.1 |
| Shr | 符号なし | `(1, W)` | 停止 | 2.2 |
| Shr | 符号付き | `(-1, 1)` | `-1` | 4.1、4.5（論理なら `INTW_MAX`、0 方向なら `0`） |
| Shr | 符号付き | `(-8, 1)` | `-4` | 4.2 |
| Shr | 符号付き | `(-7, 1)` | `-4` | 4.1 負の無限大方向（0 方向なら `-3`） |
| Shr | 符号付き | `(INTW_MIN, W-1)` | `-1` | 4.5（論理なら `1`） |
| Shr | 符号付き | `(INTW_MAX, W-1)` | `0` | 4.1 非負 |
| Shr | 符号付き | `(1, W)` | 停止 | 2.2 |
| Shr | 符号付き | `(1, -1)` | 停止 | 2.1 |

**Implementation Notes**

- Integration: 更新箇所は File Structure Plan に従う。件数だけでなく演算子配列、
  `match op`、件数テスト名・説明を60へ揃える。
- Validation: 既存の「callee ごとに停止行と非停止行が両方ある」検査が 60 通りへ広がる。
- Risks: 符号なし行の実引数 `(UINTW_MAX, 1)` は `int` へ拡張されうるが、ヘルパの引数型で
  `uW` へ戻るので値は変わらない。`u64` の期待値は `UINT64_MAX - 1` のマクロ式で書く。

## Data Models

本仕様が足す値の定義は 2 つである。

- `CheckedOp::Shl` / `CheckedOp::Shr`（`src/types.rs`）。`ArithmeticPlan { op, ty }` の形は変えない。
  `ty` は左オペランドの型で、左右同型なので shift 量の型でもある。
- `PendingInt.operations: Vec<(Span, PendingIntOp)>`（`src/semantic/typing.rs`）。
  ShiftCountDiagnosticのenumを使い、定数量を持てるのはShl/Shrだけとする。
  浮動小数の演算はこの群へ格納しない。外側の型確定時に既存の `ArithmeticPlan` へ写す。

不変条件:

- `ArithmeticPlan.op` が `Shl | Shr` なら `ty` は整数型（`accepts` が保証する）
- 受理された shift の位置には必ず計画があり、一時変数も割り当てられる
- `PendingFloat.operations` は変えない

## Error Handling

### Error Strategy

コンパイル時の診断を 1 種類足す（定数 shift 量の値域外）。他の失敗はすべて実行時の
`cyan_trap` による停止で、先行仕様と同じ意味である。

### Error Categories and Responses

| 状況 | 段階 | 応答 |
|---|---|---|
| 非整数のオペランド | 型検査 | 既存形 `` `<<` does not accept `f64` `` |
| 左右の型が違う | 型検査 | 既存形 `` expected `u8`, found `i32` `` |
| リテラルが左オペランドの型に収まらない | 型確定 | 既存のリテラル診断だけ（F8） |
| 定数 shift 量が負または幅以上 | 型検査 / 型確定 | `` shift count `8` is out of range for `u8`: expected 0 to 7 ``、C を出力しない |
| 実行時の shift 量が負または幅以上 | 実行 | `cyan_trap`。理由は区別しない |
| 左 shift の桁落ち、符号変化 | — | 誤りではない。値を返す |
| 負値の右 shift | — | 誤りではない。値を返す |

### Monitoring

コンパイラにログ機構は無い。停止の観測は E2E の `// expect: trap` と harness の
終了コードが担う。

## Testing Strategy

### Unit Tests

1. `lexer` — `a<<b`、`a>>b`、`a<<=b`、`a< <b`、`a<=b`、`a>=b` のトークン列と `literal`（1.1、1.8 は `a & b` が `UnknownCharacter` のまま）
2. `parser` — `1 + 2 << 3`、`1 << 2 + 3`、`a < b << c`、`2 * 1 << 3`、`a << b << c` の AST 形（1.5）
3. `semantic/typing` と `semantic.rs` — ShiftCountDiagnosticの診断・経路表を検査。
   保留したshiftの `ArithmeticPlan` の演算位置・型、左右両枝の保持を確認する。
   `let z = (1 << 3) + (2 >> 1);` は全3演算にi32の計画を持つ（1.2、1.3、2.5、2.6）。
4. `codegen/arithmetic` — 16通りの `shift_helper` 本体を期待文字列と完全一致で検査。
   定義済みC形を固定し、負値への直接 `>>` など同じ実測値を返す誤実装も拒否する（2.1–2.4、3.x、4.x）。
5. `codegen/tests` — `emit_arith_harness` が 60 本体・60 callee・各 callee に停止行と非停止行

### Integration Tests

1. `tests/arithmetic_checks.rs` — `<<` と `>>` が `(tmp = 左, cyan_checked_shl_i32(tmp, 右))` の
   コンマ形で出ること。既存5演算の入力・assertionを維持して2演算を追加する（6.1、6.2、6.4、6.5）
2. `tests/arithmetic_checks.rs` — `(a << b) >> c` の入れ子が段ごとに一時変数を持つこと（6.5）
3. `tests/arithmetic_checks.rs` — shift を含まないプログラムの生成 C に `shl` / `shr` が現れないこと（7.2）
4. `tests/type_diagnostics.rs` — ShiftCountDiagnosticの診断・経路表。拒否時はC出力が空で、
   panicではなく診断終了することも検査する（1.2、1.9、2.5、2.6）。件数は表を正本とする
5. `tests/type_diagnostics.rs` — `a & b`、`~a`、`a | b`、`a ^ b` が引き続き拒否されること（1.8）
6. `u8` のshiftだけを含むプログラムでも、`u64` typedefがヘルパより先にあり、Cコンパイルが成功すること

### Revalidation

保留群の変更は `checked-integer-arithmetic` と `core-type-checking-and-inference` の双方の
再検証条件を発火させる。ファイルを編集しないという意味ではなく、既存の検証内容を維持する。

- `src/semantic.rs` の `an_unannotated_pending_addition_gets_a_plan_at_the_default_type`、
  `every_level_of_an_unannotated_nested_pending_expression_gets_its_own_plan`、
  `a_pending_merge_keeps_the_operations_of_both_branches` を含む既存保留群テストの入力・assertionを維持する。
- `src/semantic/typing.rs` の既存の合流・確定・型伝播テスト、および `tests/type_diagnostics.rs` の
  shiftを含まない受理・拒否の期待を維持する。
- `tests/arithmetic_checks.rs` はshiftケースの追加・演算子配列の拡張を許すが、既存5演算の
  入力とassertionを弱めない。既存44ヘルパと全既存harness行の期待値も維持する。
- これらを含むRust全テストと既存E2E / snapshot / 算術harnessを完了条件にする。
  新しいshiftテストで古い入力を置き換えても「再検証済み」とは扱わない。

### E2E Tests

shiftケースはC11/C23のgcc / clang × `-O0` / `-O2`の8構成。
値・停止の全新規fixture名を `<連番>_shift_<内容>.cyan` に揃える。既存の全件レーンで両方を実行する。
値の一致は終了コードに載らない値（`-128`、
`1073741824`）を含むので、`// expect: 0` の fixture 内で比較して 0 / 1 を返す形にする。
停止は既存の direct / call の対（ケース 26–53 の形）に従う。停止しなかった経路と呼出し元は0を返す。
`// expect: trap`は0ならFAIL、非0の異常終了ならPASS、5秒のタイムアウトは先にFAILと判定する。

1. 左 shift の値 — R3 の表 7 行と `1 + 2 << 3` = 24、`1 << 2 + 3` = 32、`u8` / `i8` / `i32` / `i64` を
   含む（1.6、1.7、3.1–3.4）
2. 右 shift の値 — R4 の `-1i32 >> 1` = `-1`、`-8i32 >> 1` = `-4`、`255u8 >> 4` = `15`、
   `-1i32 / 2` = `0` との対比（4.1、4.2、4.5）
3. shift 量の停止 — `u8` の変数 `n = 8` による `x << n`、`i32` の `n = -1` による `x >> n`、
   direct と call の対（2.1、2.2、5.1、5.2、5.3）
4. 評価順序 — 左で停止し右で無限ループする `boom() << spin()`。ケース 55 と同形（6.3、6.6）
5. 停止の非置換 — `fn abort()` を定義したうえで shift 量の停止（5.4）
6. 既存 64 ケースの受理と終了コードが変わらないこと（7.1）

### Snapshot Tests

snapshot は E2E と同じ `cases/` を入力にする。新規 E2E ケースの期待 C を追加し、
**既存 64 件の期待ファイルは 1 つも更新しない**。更新が要ったら 7.2 違反の徴候である。
新規の `.cyan` と `.c` は `.gitattributes` の `text eol=lf` に従い LF で書く。比較は生の
バイト列で行うため、CRLF の期待ファイルは手元で緑でも新規クローンで落ちる。

### CI

ユーザー指示により`.github/workflows/ci.yml`を更新する。Ubuntu 24.04に同梱されたGCC 14 / Clang 18をジョブのPATHで明示して選ぶ。C23モードのマクロをコンパイル前に検査し、非対応は失敗にする。C11/C23の全件レーンが新規shift fixtureも実行する。

- 必須の実行検証はC11/C23のgcc/clang × O0/O2の8構成とし、shift E2Eと60ヘルパharnessの完全ログ・終了コードを揃える。欠測やSKIPは成功に数えない。
- 予約名`25_*`はC11/C23全件レーンに含まれる。C99/C17の予約名レーンも維持し、未対応をSKIPしない。
- C99/C17を含むshiftの16構成は追加の任意調査であり、feature完了条件にはしない。生成Cのターゲットは引き続きC99以上である。
- C99以降で定義済みの演算を使う論証と、設計を正本とした16本体の完全一致を維持する。実行値の一致だけでは処理系定義への依存を検出できないため、これらを省略しない。
- UB sanitizerも任意とし、本体一致検査の代替にはしない。

## Open Questions / Risks

1. **`PendingInt.operations` の構造変更**が `core-type-checking-and-inference` と
   `checked-integer-arithmetic` の中核に触れる。完了条件はTesting StrategyのRevalidationに従う。
2. **生成 C の可読性**。`1 << 3` も `(tmp = 1, cyan_checked_shl_i32(tmp, 3))` になる。
   先行仕様が受け入れたトレードオフと同じで、定数畳み込みは範囲を広げない方針を優先する。
3. **`>>` の 1 トークン化**は将来のジェネリクスに構文解析側の token splitting を強制する。
   Revalidation Trigger に記録した。
4. **C17 の一次資料**は2026-09-17の再レビューでWG14最終草案N2176の
   6.5.7 / 6.3.1.3を照合済み。出典と取得物の識別情報はresearch.mdの「C17本文の照合」に記録する。
   規格本文の照合とC11/C23の8構成実行は異なる証拠であり、互いの代替にはしない。
