# Design Document

## Overview

**Purpose**: Cyan の識別子がそのまま C の識別子になることで生成 C が壊れる経路を塞ぐ。
C が文法上その位置に置けない名前は書き手の位置で診断し、C が予約しているだけの名前は
Cyan では受理して生成 C 側の名前だけを変える。

**Users**: Cyan で書いたプログラムを C へ変換して使う開発者。`switch` や `NULL` を名前に
書いたときに Cyan の位置で診断を受け取り、`remove` や `abs` のような普通の名前は
そのまま書ける。

**Impact**: 意味解析は宣言名の検査を 1 種類増やす。コード生成は識別子を字面のまま出す代わりに
命名表を引く。prelude が include するヘッダと出力する型名は 1 つの正本から導かれ、
`<stdlib.h>` は無条件 include になる。

### Goals

- 拒否する名前を 5 つの宣言位置すべてで診断し、C コードを出力しない
- 改名する名前を Cyan では受理し、生成 C で実際に予約される位置に限って名前を差し替える
- 生成 C に現れるすべての識別子（ソース由来・コンパイラ導入の双方）を 1 つのレジストリが割り当てる
- 既存 E2E 23 ケースの受理と終了コードを変えない

### Non-Goals

- 整数演算の実行時検査と停止（`checked-integer-arithmetic`）
- 標準ライブラリの関数を Cyan から呼べるようにすること
- 未使用ライブラリを生成 C へ含めない到達可能性規則（Phase 3）

## Boundary Commitments

### This Spec Owns

- **拒否する名前と改名する名前の 2 集合**。対応規格 C99・C11・C17・C23 の
  予約規則の和集合を静的 manifest として持つ。
- **prelude の正本**。include するヘッダ、typedef の組、ランタイムが依存する
  標準ライブラリ識別子の 3 つ。
- **生成 C に現れる識別子の決定**。ソース由来の名前の改名結果と、コンパイラが導入する
  ヘルパ名・一時変数名を、1 つのレジストリが排他的に割り当てる。
  後続仕様が導入する識別子もここから受け取る。

### Out of Boundary

- 整数演算の検査、停止、評価順序（`checked-integer-arithmetic`）
- 型検査の受理と拒否（`core-type-checking-and-inference`）
- 重複宣言・`Unit` 予約・構造体名との衝突の診断とその相互独立性
  （`type-system-and-semantic-analysis`。本仕様は順序を変えない）
- 診断の書式・位置情報・出力先（`structured-error-reporting`）
- 浮動小数の意味、`typedef void Unit;` の削除、配列長の上限（`c-target-fidelity`）

### Allowed Dependencies

- `src/ast.rs`、`src/diagnostic.rs`、`src/types.rs` — 既存の共有層。読むだけで形は変えない。
- `src/semantic.rs` の宣言名収集 4 経路と `collect_unique_fields` — 検査を足す。
- `ValidatedProgram` — 生成側が意味解析の結果を引く唯一の経路。
- 外部 crate を追加しない（steering `tech.md`）。

依存の向きは `diagnostic` → `types` → `semantic` → `validated` → `cnames` → `codegen`。
`creserved` はどこにも依存しない葉モジュールで、`semantic`（拒否の判定）、`cnames`（改名の判定）、
`codegen`（prelude の出力）の 3 者が同じ表を引く。

### Revalidation Triggers

- prelude が include するヘッダの増減 — 拒否する名前と改名する名前の集合が変わる
- prelude が出力する型名の増減 — 拒否する名前の集合が変わる
- codegen が識別子を出す位置の追加 — 命名表の位置分類が変わる
- コンパイラ導入識別子の種類の追加 — `NameRegistry` の割り当て順が変わる
- 宣言名に対する先行仕様の診断の追加 — 本仕様の診断を抑止する条件が変わる
- 対応する C 規格版の追加・削除 — manifest の版間差分と規格別テストが変わる

## Architecture

### Existing Architecture Analysis

`ValidatedProgram` が意味解析と生成の間の封印された境界で、生成側は位置を鍵にした側表で
結果を引く。識別子は現在すべて字面のまま出ている（`ident.value.clone()`、`name.value`）。

`src/codegen.rs` の `helper_names` は既に、「`PRELUDE_NAMES` + ソース中の全識別子字面」を
占有集合として seed し、衝突すれば `_` を足す方式で cast ヘルパ名を決めている。
決定性・自己衝突回避・ソース名回避が揃っており、本仕様の改名はこの方式を一般化する。

宣言名に対する既存の診断（重複・`Unit` 予約・構造体名との衝突）は**互いに独立**である。
`duplicate_diagnostics_remain_independent_of_reserved_unit_on_all_collector_paths` が
この独立性を固定している。本仕様はこの順序に手を入れない。

構造体フィールド名だけは、現在どの名前検査も通っていない（`collect_unique_fields` は
重複しか見ない）。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    Diagnostic[diagnostic]
    Ast[ast]
    Types[types]
    CReserved[creserved]
    Semantic[semantic]
    Validated[validated]
    CNames[cnames]
    Codegen[codegen]

    Diagnostic --> Types
    Ast --> Semantic
    Types --> Semantic
    CReserved --> Semantic
    Semantic --> Validated
    Validated --> CNames
    CReserved --> CNames
    CNames --> Codegen
    Validated --> Codegen
    CReserved --> Codegen
```

**Architecture Integration**:

- **Selected pattern**: 新しい層も新しい pass も足さない。意味解析は「拒否」だけを持ち、
  生成 C の名前の決定はすべて生成側に置く。
- **Domain boundaries**: `creserved` が対応規格の和集合と prelude の正本を、
  `cnames` が生成 C の識別子を持つ。両者に重なりは無い。
- **New components rationale**: `creserved` は 2 集合を 1 か所へ集めるために必要である。
  意味解析（拒否の判定）と命名（改名の判定）が別々の表を持つと、集合の排他性
  （Requirement 2 criterion 2）が二重管理になる。`cnames` を分けるのは依存の向きのためで、
  命名表は `ValidatedProgram` を読む必要があり意味解析より下流にしか置けない。
- **Steering compliance**: 外部 crate を足さない。原則6「Readable Generated Code」に従い、
  改名は必要な名前だけに留める。

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|-------|------------------|-----------------|-------|
| Compiler | Rust 2024 edition, 外部 crate なし | 名前 manifest と命名レジストリ | 既存スタックのまま |
| Generated C | C99 以上 | 改名した識別子 | 生成形は変わらない |
| C headers | `<stdint.h>` `<stdio.h>` `<stdbool.h>` `<stdlib.h>` | 予約マクロの範囲を固定する | `<stdlib.h>` を無条件 include へ変更 |
| Test oracles | gcc / clang, `-std=c99` / `-std=c11` / `-std=c17` / `-std=c23` | 生成 C の妥当性 | 全 corpus は C11、名前衝突 fixture は 4 版で検証 |

## File Structure Plan

### Directory Structure

```
src/
├── lib.rs           # creserved と cnames の module 登録
├── creserved.rs     # 新規。対応規格の予約規則manifestとpreludeの正本
├── cnames.rs        # 新規。命名レジストリと、生成C識別子の写像
├── semantic.rs      # 拒否する名前の検査
└── codegen.rs       # 命名表の適用、prelude を正本から出力
tests/
├── c_names.rs           # 新規。拒否・改名・診断優先順位・prelude一貫性
├── e2e/cases/           # 新規ケース。改名した名前を定義して呼び出す
└── snapshot/expected/   # 既存 23 件の更新と新規分
```

### Modified Files

- `src/lib.rs` — `creserved` と `cnames` の module 登録。他の変更は無い。
- `src/creserved.rs`（新規） — **CReservedTables**。対応規格の予約規則の和集合を持つ manifest と、
  prelude が持ち込むものの正本。依存を持たない葉モジュール。
- `src/cnames.rs`（新規） — **NameRegistry** と **CNameMap**。`ValidatedProgram` を読んで
  改名結果とコンパイラ導入識別子を排他的に割り当てる。
- `src/semantic.rs` — **RejectedNameCheck**。`validate_declaration_name` へ拒否する名前の
  検査と抑止条件を追加し、名前検査を通っていない `collect_unique_fields` へ拒否の検査を足す。
- `src/codegen.rs` — 識別子の出力を **CNameMap** 経由へ変える。include と typedef の出力は
  `creserved::HEADERS` / `TYPEDEFS` から導く。`helper_names` と `PRELUDE_NAMES` は撤去し、
  **NameRegistry** と `creserved` へ移す。
- `tests/e2e/cases/` — 改名した名前を定義して呼び出す新規ケース（`fn remove` `fn time`
  `fn size_t`）と、移行の完了条件が使う `__` 始まりの名前を全宣言位置に置いた fixture。
  対応する snapshot も同時に追加する。

## System Flows

### 名前の決定

```mermaid
flowchart TB
    Start[宣言名または参照名] --> Prior{その位置で先行仕様の診断が既に出たか}
    Prior -->|Yes| Nothing[本仕様は何も足さない]
    Prior -->|No| Rejected{拒否する名前の構成条件に該当するか}
    Rejected -->|Yes| Diag[位置と種別を示す診断を出し C を出力しない]
    Rejected -->|No| Underscore{二重下線または下線と英大文字で始まるか}
    Underscore -->|Yes| Rename[改名する]
    Underscore -->|No| FileScope{出力位置がファイルスコープか}
    FileScope -->|No| Keep[ソースと同じ字面で出す]
    FileScope -->|Yes| Reserved{外部リンケージ予約名 ファイルスコープ予約名 または下線始まりか}
    Reserved -->|Yes| Rename
    Reserved -->|No| Keep
```

拒否の判定が改名の判定より先に来ることが、2 集合の排他性そのものである。
先行仕様の診断をいちばん先に落とすことで、同じ構文要素へ本仕様の 2 件目が付かない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|-------------|---------|------------|------------|-------|
| 1.1, 1.5 | 5 つの宣言位置で拒否する名前だけを拒否する | RejectedNameCheck | `validate_declaration_name` | 名前の決定 |
| 1.2, 1.3, 1.7 | 拒否する集合は条件付き予約を含み、内容にも実行環境にも依存しない | CReservedTables | `classify_rejected` | — |
| 1.4 | Cyan 側で拒否済みなら足さない | RejectedNameCheck | `validate_declaration_name` | 名前の決定 |
| 1.6 | 拒否理由が C 側で持つ意味と対応する | RejectedNameCheck | `RejectedKind` | — |
| 2.1, 2.3, 2.4, 2.5 | 予約される位置に限って改名する | CNameMap, NamePosition | `c_name` | 名前の決定 |
| 2.2 | 両方の構成条件に該当すれば拒否する | CReservedTables | `classify_rejected` | 名前の決定 |
| 2.6, 2.13 | 宣言・プロトタイプ・定義・参照が一致する | CNameMap | `c_name` | — |
| 2.7 | 異なる改名対象が同一の C 実体にならない | CNameMap | `c_name` | — |
| 2.8, 2.9 | 生成される名前が何とも衝突せず、それ自身も壊れない | NameRegistry | `allocate` | — |
| 2.10 | 生成名が予約アンダースコア形にならない | NameRegistry | `allocate` | — |
| 2.11 | 同じ入力から常に同じ名前 | NameRegistry, CNameMap | `CNames::build` | — |
| 2.12 | `main` を改名しない | CNameMap | `c_name` | — |
| 2.14 | 診断はソースの名前を使う | RejectedNameCheck | `Diagnostic` | — |
| 2.15 | 条件付きの外部名とファイルスコープ名も改名する集合へ含める | CReservedTables | `is_remapped` | 名前の決定 |
| 3.1 | 既存 E2E の受理と終了コードを変えない | 全体 | E2E oracle | — |
| 3.2, 3.3 | 診断時の出力先・終了コード・書式を維持する | 既存の診断経路（`structured-error-reporting` が所有） | `Diagnostic` を作るだけで経路を変えない | — |
| 3.4 | 先行仕様の診断が出た構文要素へ本仕様の診断を足さない | RejectedNameCheck | `validate_declaration_name` | 名前の決定 |
| 3.5 | 型検査の受理と拒否を変えない | RejectedNameCheck | 型検査へ触れない | — |

## Components and Interfaces

| Component | Domain/Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|-----------|--------------|--------|--------------|------------------|-----------|
| CReservedTables | Shared / creserved | 対応規格の予約規則と prelude の正本を持つ | 1.2, 1.3, 1.7, 2.2, 2.15 | なし | Service |
| NameRegistry | Generation / cnames | 生成 C の識別子を排他的に割り当てる | 2.8, 2.9, 2.10, 2.11 | CReservedTables (P0) | Service |
| CNameMap | Generation / cnames | 字面と出力位置から C 名を返す | 2.1, 2.3–2.7, 2.11–2.13 | NameRegistry (P0) | Service |
| RejectedNameCheck | Analysis / semantic | 宣言名を拒否し診断を出す | 1.1, 1.4–1.6, 2.14, 3.4, 3.5 | CReservedTables (P0) | Service |

### Shared / creserved

#### CReservedTables

| Field | Detail |
|-------|--------|
| Intent | 対応規格の予約規則の和集合と prelude の内容を 1 つの manifest として持ち、名前の分類を返す |
| Requirements | 1.2, 1.3, 1.7, 2.2, 2.15 |

**Responsibilities & Constraints**

- **manifest が正本である**。分類器は manifest を走査するだけで、独自の判定を持たない。
- 表は本仕様が固定する。実行環境の C 処理系・標準ライブラリ・環境変数・ファイルを一切読まない。
- **1 行が 1 つの予約規則**を表し、次の 7 つを持つ。
  - `clause` — 規格版と節番号。`"C99 7.19.7.7"` `"C23 7.22"` のように書き、
    版間差分を含む由来を追える形にする
  - `header` — ヘッダの include があって初めて効く規則は、そのヘッダを指す `HeaderId`。
    include に依存しない規則（キーワード、外部リンケージ、アンダースコア）は `None`
  - `matcher` — 個別名か名前パターン
  - `position` — その規則が効く生成 C 上の位置。`AnyPosition` か `FileScopeOnly`
  - `class` — `Rejected(RejectedKind)` か `Remapped`
  - `positive` — その規則に該当する名前の実例
  - `negative` — **隣接する非該当例**。パターン行では、1 文字だけ違えて外れる名前を置く
    （`strcpy` に対する `strCpy`、`INT32_MAX` に対する `INT32_MAXX`）。
    過剰一致はこの列でだけ捕まる
- ヘッダの include 有無に依存する予約（マクロ名、ファイルスコープ識別子）は、
  **manifest を書く時点で解決する**。prelude が取り込む 4 ヘッダの分だけを行として持ち、
  取り込まないヘッダの規則は書かない。行の `header` がどのヘッダ由来かを指す。
  外部リンケージの予約（§7.31 の「All external names described below are reserved
  no matter what headers are included」を含む）はヘッダに依存しないので、常に行を持つ。
- **条件付きの予約**: Annex K の識別子は、K.3.1.2 の予約がプログラムの使用を条件と
  していても行として持つ。K.3.1.1 が `__STDC_WANT_LIB_EXT1__` 未定義時の宣言を処理系定義に
  しており、MSVC のように無条件で宣言する処理系があるためである。
  行の作り方は Annex K 以外と同じで、3 種類に分かれる。外部リンケージ関数（`getenv_s`
  `gmtime_s` など）は `header` が `None` で `FileScopeOnly` の `Remapped` であり、
  ヘッダの include に依存しないので K.3 全体から起こす。ファイルスコープの型名（`errno_t`
  `rsize_t` `constraint_handler_t`）は `header` を持つ `FileScopeOnly` の `Remapped`、
  マクロ（`RSIZE_MAX` `L_tmpnam_s` `TMP_MAX_S`）は `header` を持つ `AnyPosition` の
  `Rejected(HeaderMacro)` で、どちらもヘッダ依存なので prelude の 4 ヘッダの分だけを持つ。
  接頭辞パターンに当たる `memcpy_s` `wcscpy_s` は既存の §7.31.13 の行が拾うので、
  個別行を足すのはパターンから外れる `getenv_s` `qsort_s` `gmtime_s` `printf_s` などになる。
  C23 §6.4.2 の potentially reserved（10 進浮動小数点の `strtod32` など）は個別行として
  持たない。規格自身が「処理系が提供したときに限り予約」と区分しており、和集合を
  数え上げる根拠にできないためである。ただし §7.31.13 の `str` + 英小文字に該当する
  ものはそのパターン行が拾う。**例外行は置かない**。分類器が manifest の走査に加えて
  独自の判定を持つことになり、「manifest が正本である」を崩すためである。
- **排他性**: 同じ位置について `Rejected` の行を先に走査する。1 行でも当たれば
  拒否する名前であり、`Remapped` の行は見ない。
  `_Bool` `_Atomic` `_Noreturn` `_IOFBF` はこれで拒否側へ落ちる。
- **位置依存**: 集合の定義が「その位置に置くことを許さない」なので、群ごとに効く位置が違う。
  キーワードとヘッダのマクロは前処理と構文の段階で効くので `AnyPosition`。
  prelude の型名は `FileScopeOnly` である。実測で、`i32 int8_t(void);` は gcc が
  `redeclared as different kind of symbol` で拒否する一方、ブロックスコープの
  `i32 int8_t = 1;` は typedef を隠すだけで通り、メンバ名前空間の `i32 Unit;` も正しい C である。
- **対象規格**: 公開済みの C99・C11・C17・C23 を対応規格とし、予約規則は 4 版の
  和集合にする。`tech.md` が生成 C の対象を「C99 以上」と定めており、C99 でだけ
  宣言された `gets` と、C23 で追加された `INT8_WIDTH` の双方に衝突しうるためである。
  実測では
  `i32 constexpr = 0;` が `-std=c11` では通り、gcc 16.2.0 の既定（C23）では
  `expected identifier or '('` で拒否される。C23 が追加した `constexpr` `nullptr`
  `typeof` `alignas` `alignof` `static_assert` `thread_local` などを別の行群として持つ。
  未発行の C2y は自動的には含めない。対応規格を追加するときは要件・manifest・規格別テストを
  同じ変更で更新する。
- **到達可能性**: `i8` … `f64`、`bool`、`void` は Cyan の型トークンであり識別子ではない。
  宣言名の位置へ書くと構文解析が先に拒否するので、分類器へ到達しない。
  行は typedef の組から機械的に導くのでこれらも含まれるが、実際に効くのは
  `Unit` と `int8_t` … `uint64_t`、`float`、`double` である
  （`float` と `double` はキーワードの行でも捕まる）。
- **prelude の正本も同じモジュールが持つ**。include するヘッダ、typedef の組、
  ランタイムが依存する標準ライブラリ識別子の 3 つである。codegen の出力、
  拒否する名前の `PreludeType` 群、`NameRegistry` の seed はすべてここから導く。
  3 か所に同じ知識を書かないことが、prelude を変えたときの取りこぼしを防ぐ。

**Dependencies**: なし（葉モジュール）

**Contracts**: Service [x]

##### Service Interface

```rust
pub enum RejectedKind { Keyword, HeaderMacro, PreludeType }
pub enum NamePosition { FileScope, BlockScope, Member }

pub enum Matcher {
    Exact(&'static str),
    /// `str` + 英小文字のように、接頭辞と続く 1 文字の種別で決まる形
    Prefixed { prefix: &'static str, next: CharClass },
    /// `cr_` のように、続く 1 文字を規定しない接頭辞
    Prefix(&'static str),
    /// `INT`…`_MAX` のように前後で挟む形
    Bracketed { prefix: &'static str, suffix: &'static str },
    /// `__` 始まり、`_` + 英大文字、`_` 始まりのその他
    Underscore(UnderscoreForm),
}

pub enum RulePosition {
    /// 前処理と構文の段階で効くので、どの位置にも置けない
    AnyPosition,
    /// ファイルスコープの識別子としてだけ効く
    FileScopeOnly,
}
pub enum RuleClass { Rejected(RejectedKind), Remapped }

/// prelude が include するヘッダ。規則側からも参照するので列挙型で持ちます。
pub enum HeaderId { Stdint, Stdio, Stdbool, Stdlib }

pub struct ReservedRule {
    pub clause: &'static str,
    /// include があって初めて効く規則だけが値を持ちます。
    pub header: Option<HeaderId>,
    pub matcher: Matcher,
    pub position: RulePosition,
    pub class: RuleClass,
    pub positive: &'static str,
    pub negative: &'static str,
}

/// 対応規格 C99・C11・C17・C23 の予約規則の和集合。
pub const RULES: &[ReservedRule];

/// 生成 C の prelude が持ち込むものの正本。
pub struct PreludeHeader { pub id: HeaderId, pub spelling: &'static str }
pub struct PreludeTypedef { pub source: &'static str, pub alias: &'static str }
pub const HEADERS: [PreludeHeader; 4];
pub const TYPEDEFS: [PreludeTypedef; 11];
pub const RUNTIME_DEPENDENCIES: [&str; 1];

/// その位置で拒否する名前なら、その理由の種別を返します。
pub fn classify_rejected(name: &str, position: NamePosition) -> Option<RejectedKind>;

/// その位置で改名の対象になるかを返します。同じ位置で拒否する名前には `false` を返します。
pub fn is_remapped(name: &str, position: NamePosition) -> bool;
```

どちらも位置を取る。集合の定義が「その位置に置くことを許さない」である以上、
分類は位置なしには決まらない。`Unit` はここではファイルスコープでのみ
`Rejected(PreludeType)` になる。ブロックスコープとメンバ位置では拒否されないが、
仮引数名とローカル名については先行仕様の `Unit` 予約が別途拒否する。
本仕様が持つのは C の予約名の規則だけで、Cyan 自身の予約は
`type-system-and-semantic-analysis` の管轄である。

- Preconditions: `name` は Cyan の識別子として妥当な字面
- Postconditions: 同じ `position` について、`classify_rejected` が `Some` を返す名前は
  `is_remapped` が `false` になる
- Invariants: 戻り値はプログラムの内容にも実行環境にも依存しない純関数である

manifest が持つ規則の内訳は次のとおり。行数ではなく**由来する節**で網羅を管理する。

| 群 | 由来 | header | position | class |
|---|---|---|---|---|
| 対応規格のキーワード | C99・C11・C17・C23 §6.4.1 の和集合 | None | AnyPosition | Rejected(Keyword) |
| 4 ヘッダのマクロ名と future directions パターン | 対応規格の該当ライブラリ節の和集合 | Some | AnyPosition | Rejected(HeaderMacro) |
| prelude の typedef の別名と元の型名 | `TYPEDEFS` から導出 | None | FileScopeOnly | Rejected(PreludeType) |
| 標準ライブラリの外部リンケージ識別子と future directions パターン | 対応規格の該当ライブラリ節の和集合 | None | FileScopeOnly | Remapped |
| 4 ヘッダのファイルスコープ識別子とパターン | 対応規格の該当ライブラリ節の和集合 | Some | FileScopeOnly | Remapped |
| `__` 始まり、`_` + 英大文字 | 対応規格の reserved identifiers 節 | None | AnyPosition | Remapped |
| `_` 始まりのその他 | 対応規格の reserved identifiers 節 | None | FileScopeOnly | Remapped |

`RUNTIME_DEPENDENCIES` は現在 `abort` の 1 つである。既存の cast ヘルパが停止に使っており、
`checked-integer-arithmetic` が停止の入口を集約するときも同じ一覧を読む。

**Implementation Notes**

- Integration: `RejectedNameCheck` が `classify_rejected` を、`CNameMap` と `NameRegistry` が
  両方を使う。codegen は `HEADERS` と `TYPEDEFS` から prelude を出力する。
- Integration: `<stdlib.h>` を無条件 include にする。Requirement 1 criterion 2 は
  拒否する名前の集合が内容に依存しないことを求めるが、マクロの予約はヘッダを
  取り込んだときにだけ成立する。include が内容依存だと集合も内容依存になる。
- Validation: 完全性の oracle は件数ではなく manifest 走査である（Testing Strategy を参照）。
- Risks: 予約名の列挙漏れ。`clause` 列で追跡できるようにし、manifest の作成は
  独立したタスクとして切り出す。
- Risks: パターンの過剰一致。`negative` 列を必須にし、隣接例で外れることを行ごとに固定する。
- Risks: 無条件 include と ISO 限定の manifest が組むと、規格外だが libc が実際に宣言する
  名前で C コンパイルが失敗する。`fn mkstemp` は `<stdlib.h>` の宣言と衝突するが、manifest は
  ISO の和集合しか持たないので改名されない。Requirement 1.3 が libc からの読み取りを禁じている
  以上これは受け入れる限界であり、requirements の Out of scope に明記する。検出は E2E ではなく
  利用者のコンパイルエラーになるので、診断で先回りはしない。

### Generation / cnames

#### NameRegistry

| Field | Detail |
|-------|--------|
| Intent | 生成 C に現れるすべての識別子を 1 つの占有集合から割り当てる |
| Requirements | 2.8, 2.9, 2.10, 2.11 |

**Responsibilities & Constraints**

- 占有集合の seed は `creserved::TYPEDEFS` の別名と元の型名、および検証済み AST の全宣言名。
  参照名は意味解析済みのプログラムでは必ずいずれかの宣言と同じ字面なので、重複して集めない。
  63文字を超えるソース名は先頭63文字も占有し、63文字の生成名と同じ内部識別子に
  なる処理系を避ける。
  既存の `PRELUDE_NAMES` 定数は撤去し、prelude の内容を 2 か所に書かない。
- 割り当ては最初に候補名そのものを試し、占有済み、拒否対象、または配置位置で改名対象なら
  `_0`, `_1`, …の番号付き候補を順に試す。候補は内部識別子についてC処理系が少なくとも
  区別する先頭63文字以内へ収め、決まった名前を占有集合へ加える。
- 割り当て順は固定する。(1) 改名結果を、構造体をソース出現順に、続いて関数をソース出現順に、
  (2) コンパイラ導入識別子をその種類ごとの決定的な順序で。
  後続仕様が識別子を足すときは (2) の末尾へ順序を追加する。
  構造体と関数をソース位置で混ぜないのは、`Program` が両者を別のリストで持ち、AST が
  元の交互順を保っていないためである。要件が求めるのは決定性であって、先に書いた宣言が
  短い方の名前を取ることではない。両方が同じ改名先を狙ったときにどちらが `_` を足すかは
  この順序で決まる。
- 候補名は必ず `cyan_` で始める。`__` 始まりにも `_` + 英大文字始まりにもならない。

**Dependencies**

- Inbound: CNameMap — 改名結果と導入識別子の割り当て (P0)
- Outbound: CReservedTables — 候補名自身の健全性判定 (P0)

**Contracts**: Service [x]

##### Service Interface

```rust
pub struct NameRegistry { /* 占有集合 */ }

impl NameRegistry {
    /// prelude の型名と検証済みプログラムの宣言名で占有集合を作ります。
    fn seed<'a>(source_names: impl IntoIterator<Item = &'a str>) -> Self;

    /// 空いていて、それ自身が壊れていない名前を 1 つ確保します。
    pub fn allocate(&mut self, base: &str, position: NamePosition) -> String;
}
```

- Preconditions: `base` は `cyan_` で始まる
- Postconditions: 戻り値は占有集合に含まれず、`classify_rejected` が `None`、
  `is_remapped(_, position)` が `false`、かつ63文字以内
- Invariants: 同じ宣言列と同じ割り当て順からは常に同じ結果列が出る

**Implementation Notes**

- Integration: 既存の `helper_names` をこの形へ移す。占有集合の作り方はそのまま引き継ぎ、
  代替名は長さが衝突回数に比例しない番号付き候補へ置き換える。
- Validation: `fn cyan_cast_i64_to_i32()` を持つソースで cast ヘルパが
  `cyan_cast_i64_to_i32_0` になること、長い候補も63文字以内になること、長いソース名の
  先頭63文字を生成名が取らないこと、同じ入力を 2 回通して結果が一致することを固定する。
- Risks: 割り当て順が走査順に依存する。走査は AST の宣言順に固定し、
  ハッシュ由来の順序を使わない。

#### CNameMap

| Field | Detail |
|-------|--------|
| Intent | ソースの字面と生成 C の出力位置から、出すべき C 名を返す |
| Requirements | 2.1, 2.3, 2.4, 2.5, 2.6, 2.7, 2.11, 2.12, 2.13 |

**Responsibilities & Constraints**

- 写像は `(字面, 出力位置)` の純関数である。同じ組には常に同じ結果を返すため、
  1 つの Cyan の束縛について宣言・プロトタイプ・定義・参照が同じ名前になる。
- 出力位置は codegen の出力地点から構文的に決まる。関数名と構造体名は `FileScope`、
  仮引数とローカルは `BlockScope`、構造体フィールドは `Member`。
  参照側も、呼び出しの callee は `FileScope`、素の識別子は `BlockScope`、
  `.` の右と複合リテラルの指示子は `Member` と確定する。Cyan は関数と変数を別の
  名前空間に置くため、素の識別子が関数を指すことは無い。
- `is_remapped` が偽の組はソースの字面をそのまま返す。
- 写像に項目が無い場合の恒等フォールバックは、`is_remapped` が偽である組にだけ許す。
  改名対象の項目が欠けていれば debug build で不変条件違反として停止する。
- `main` は改名の対象にしない。`main` は対応規格の reserved identifiers の予約対象ではないため
  `is_remapped` が偽であり、規則の側で自然に満たされる。テストで固定する。
- **異なる束縛が同一の C 実体にならないこと**（criterion 7）は、写像ではなく Cyan 側の
  規則が与える。`FileScope` では関数名・構造体名の重複と相互衝突を意味解析が既に拒否する。
  `Member` では同一構造体内のフィールド名の重複を拒否する。`BlockScope` の同名は
  入れ子スコープか別関数のいずれかで、C のブロックスコープがソースと同じ分離を与える。

**Dependencies**

- Inbound: codegen の全識別子出力地点 (P0)
- Outbound: NameRegistry — 名前の確保 (P0)
- Outbound: CReservedTables — 位置ごとの改名判定 (P0)
- Outbound: ValidatedProgram — cast 計画（ヘルパ名の割り当てに要る） (P0)

**Contracts**: Service [x]

##### Service Interface

```rust
pub struct CNames { /* 改名表・ヘルパ名表 */ }

impl CNames {
    pub fn build(validated: &ValidatedProgram) -> Self;

    pub fn c_name(&self, spelling: &str, position: NamePosition) -> &str;
    pub fn cast_helper(&self, plan: &CastPlan) -> &str;
    pub fn cast_helpers(&self) -> impl Iterator<Item = (&CastPlan, &str)>;
    pub fn cast_value(&self) -> &str;
}
```

`cast_helpers` は割り当て順で返す。codegen が変換組の一覧を別に持つと、同じ順序付き
リストが 2 か所にでき、突き合わせが実行時の panic になる。`cast_value` はヘルパが
受け取るオペランドの名前で、ヘルパ 1 つごとに別のスコープなので 1 つで足りる。
仮引数もコンパイラ導入識別子なので、固定名ではなくレジストリから取る。

`build` が `ValidatedProgram` 全体を受け取るのは、後続仕様が位置ごとの識別子
（一時変数）を足すためである。重複を除いた計画の一覧だけでは位置ごとの割り当てができない。

- Preconditions: `validated` は `validate_program` を通っている
- Postconditions: `c_name` が返す名前は、その位置で C が予約しない名前である
- Invariants: `c_name` の値域とヘルパ名の値域は互いに素である

**Implementation Notes**

- Integration: codegen の識別子出力はすべてこの 1 つの入り口を通す。
  `ResolvedType::Struct(id)` の型名も `validated.struct_name(id)` を通した後に
  `c_name(_, FileScope)` を通す。
- Validation: `fn abs` を持つソースで、プロトタイプ・定義・2 か所の呼び出しが
  同じ名前になることと、同名のローカルが改名されないことを 1 つのテストで並べる。
- Risks: codegen に識別子の出力地点が増えると写像から漏れる。字面を直接使う経路を残さず、
  移行の完了条件（下記）で塞ぐ。
- Risks: 恒等フォールバックの不変条件は `debug_assert!` なので release ビルドでは消える。
  写像漏れが release でだけ起きた場合、予約名が無言で生成 C へ出る。現在の検証は
  すべて debug ビルドの `cyanc` を通すので露出しないが、release 配布を始めるなら
  検査を常時有効な形へ変える必要がある。

### Analysis

#### RejectedNameCheck

| Field | Detail |
|-------|--------|
| Intent | 5 つの宣言位置で拒否する名前を診断し、C コードを出力させない |
| Requirements | 1.1, 1.4, 1.5, 1.6, 2.14, 3.4, 3.5 |

**Responsibilities & Constraints**

- 入口は 2 つある。
  - **既存の 4 呼び出し元**（構造体名・関数名・仮引数名・ローカル束縛名）は
    `validate_declaration_name` を通る。
  - **構造体フィールド名は現在どの名前検査も通っていない**。`collect_unique_fields` の
    重複でなかった枝へ、拒否する名前の検査だけを足す。`Unit` の予約と構造体名との衝突は
    `type-system-and-semantic-analysis` が所有する規則であり、フィールドには
    適用されていない。本仕様がそこへ手を伸ばすと、要件が求めていない拒否が増える。
- **診断の抑止条件**: 本仕様の診断は、その宣言位置で先行仕様の診断が 1 件も出ていない
  ときにだけ出す。先行仕様の診断は重複宣言・`Unit` の予約・構造体名との衝突の 3 つで、
  これらは互いに独立に報告される既存の契約を持つ。本仕様はその独立性に手を入れず、
  自分だけを最下位に置く。
- 診断は 1 つの名前につき 1 件。位置は宣言名の位置。文面はソースに書かれた名前を使う。
- 出力先・終了コード・5 行構成・ソース出現順（Requirement 3 criteria 2-3）は
  `structured-error-reporting` が所有する既存経路が与える。本仕様は `Diagnostic` を
  作って既存の集約へ渡すだけで、経路には触れない。
- 型検査には触れないため、Requirement 3 criterion 5 は構造的に満たされる。

**Dependencies**

- Inbound: `collect_globals`, `collect_params`, `collect_unique_fields`,
  `ScopeStack::declare_binding` (P0)
- Outbound: CReservedTables — `classify_rejected` (P0)

**Contracts**: Service [x]

##### Service Interface

```rust
fn validate_declaration_name(
    name: &Identifier,
    kind: &str,
    struct_names: &HashSet<&str>,
    is_unique: bool,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool;
```

`is_unique` を足すのは、重複が既に報告された名前へ本仕様の診断を重ねないためである。
呼び出し元はいずれも重複判定を先に済ませている。ローカル束縛だけは
`declare_binding` が重複時に早期 return するため、抑止は既に成立している。

`kind` は生成 C 上の位置へ写す。この写像が、prelude 型名をフィールドで拒否しないことを与える。

| `kind` | `NamePosition` |
|---|---|
| `"struct"` `"function"` | `FileScope` |
| `"parameter"` `"variable"` | `BlockScope` |
| `"field"` | `Member` |

- Preconditions: `validate_declaration_name` が受け取る `kind` は
  `"struct"` `"function"` `"parameter"` `"variable"` のいずれか。
  `"field"` は `declaration_position` の写像には含むが、この関数へは渡さない
- Postconditions: 本仕様の診断が出るのは、先行仕様の診断が 0 件だったときに限る
- Invariants: 1 つの宣言名へ本仕様の診断が 2 件付くことはない

拒否理由ごとの文面は次の形にする。C 側で持つ意味の区別が読み手に伝わることが要件である。

| RejectedKind | 文面 |
|---|---|
| Keyword | `` `switch` is a C keyword and cannot be used as a variable name `` |
| HeaderMacro | `` `NULL` is a macro from a C header the generated code includes and cannot be used as a function name `` |
| PreludeType | `` `i32` is a type name the generated code defines and cannot be used as a parameter name `` |

**Implementation Notes**

- Integration: 本仕様で新たに拒否へ変わるのは、字句が識別子として通る名前だけである。
  実測では `fn int8_t() -> i32` と `fn remove(...)` の類がこれに当たる。
  `i32` や `bool` は型トークンなので、宣言名の位置では従来どおり構文解析が拒否する。
  既存 fixture と `examples/` に新たに拒否される名前が無いことを実装前に確認する。
- Integration: `ScopeStack::declare_parameter` は診断を重ねないために名前の判定を
  黙ってやり直している。拒否する名前の判定もそこへ足し、拒否された仮引数が
  `Invalid` として登録される既存の形を保つ。
- Risks: 拒否する名前の増加が既存の受理を変える。Requirement 3 criterion 1 の
  oracle（E2E 全件）で確認する。

## Data Models

本仕様が導入する値の定義は `CReservedTables` の Service Interface に置いた。
すべて `src/creserved.rs` にあり、既存の型は変えない。

不変条件:

- 同じ位置について、`classify_rejected` が `Some` を返す名前は `is_remapped` が `false`
- `CNames` が返す 2 つの値域（改名結果、ヘルパ名）と、改名されずに出るソース名の集合は
  互いに素である
- `RUNTIME_DEPENDENCIES` の全要素は `is_remapped(_, FileScope)` が真である

## Error Handling

### Error Strategy

本仕様の失敗は 1 種類、コンパイル時の拒否だけである。既存の診断機構をそのまま使う。

### Error Categories and Responses

- 拒否する名前を宣言位置に書いた — 宣言名の位置に 1 件の診断。
  文面は拒否理由の種別ごとに分かれ、ソースに書かれた名前を使う。
- 既存の規則により、診断が 1 件でもあれば標準出力は空のまま、標準エラー出力へ
  既存の 5 行構成の診断をソース出現順で出し、0 以外の終了コードで終わる。

宣言名 1 つに対する診断の優先順位は次のとおり。上の段が 1 件でも出たら、
本仕様の診断は出さない。段の中の相互関係は先行仕様が既に決めており、本仕様は変えない。

| 段 | 診断 | 所有 | 適用される宣言位置 |
|---|---|---|---|
| 1 | 重複宣言 | type-system-and-semantic-analysis | 構造体・関数・仮引数・フィールド・ローカル |
| 1 | `Unit` の予約 | 同上 | 構造体・関数・仮引数・ローカル |
| 1 | 構造体名との衝突 | 同上 | 関数・仮引数・ローカル |
| 2 | 拒否する名前 | 本仕様 | 5 位置すべて |

## Testing Strategy

### Unit Tests

**manifest の完全性**（件数ではなく全行走査で見る）

1. `RULES` の全行について、`positive` がその行に該当し、`negative` が該当しないこと。
   パターン行の過剰一致はこの 1 本で捕まる
2. `HEADERS` の各 `id` を `header` に持つ行が 1 行以上あること。
   ヘッダを足して規則を書き忘れたら落ちる
3. `TYPEDEFS` の `source` と `alias` がすべて、ファイルスコープで `Rejected(PreludeType)` に
   なり、ブロックスコープとメンバ位置では拒否されないこと
4. `RUNTIME_DEPENDENCIES` の全要素が `is_remapped(_, FileScope)` になること
5. `Rejected` に当たる名前で `is_remapped` が真になる行が 1 つも無いこと（排他性）
6. 版間差分の境界例として、C23 の `INT8_WIDTH` が全位置で拒否され、C99 の `gets` が
   ファイルスコープでのみ改名対象になること。列挙漏れの網羅は manifest と重複する
   テスト用一覧を作らず、規格版ごとの差分レビューで担保する

**そのほか**

7. 位置依存 — `abs` `remove` `errno` `size_t` `FILE` が `FileScope` でのみ改名対象になり、
   `__x` が 3 つの位置すべてで改名対象になること
8. `NameRegistry::allocate` — 候補名が占有集合・拒否する名前・改名する名前のいずれかに
   該当するあいだ `_` が足されること、同じ入力から同じ結果列が出ること

### Integration Tests

1. `tests/c_names.rs` — 5 つの宣言位置それぞれについて、**その位置で効く** `RejectedKind` の拒否。
   キーワードとヘッダマクロは 5 位置すべて、prelude 型名は関数名と構造体名の 2 位置。
   `struct S { Unit: i32 }` と `let int8_t: i32 = 1;` が通ること、
   `fn int8_t() -> i32` と `let INT8_WIDTH: i32 = 1;` が拒否されることを同じテストで固定する
2. `tests/c_names.rs` — 複合違反。5 つの宣言位置それぞれで
   「先行仕様の診断が出る名前が同時に拒否する名前でもある」形を並べ、
   本仕様の診断が足されないことを固定する（Requirement 3 criterion 4）。
   既存の相互独立性テストが緑のままであることも同じ波で確認する
3. `tests/c_names.rs` — `fn abs` のプロトタイプ・定義・呼び出し 2 か所が同じ改名結果になり、
   同名のローカルは改名されないこと。`fn size_t` と `fn gets` が改名されること。
   `main` が改名されないこと
4. `tests/c_names.rs` — **prelude の一貫性**。生成 C の include 行が `HEADERS` の
   `spelling` と、typedef 行が `TYPEDEFS` と一致すること
5. `tests/compile.rs` の既存契約 — 診断時に標準出力が空、終了コードが 0 以外、
   5 行構成とソース出現順が保たれること

### 移行の完了条件

置き換えたつもりで旧経路が残る形を、テストで塞ぐ。

1. **生の名前出力が残っていない** — 5 つの宣言位置すべてで `__` 始まりの名前を使い、
   ファイルスコープに `remove` と `size_t` を置いた fixture を用意する。
   生成 C に `__` 始まりの識別子が 1 つも現れず、`remove` と `size_t` も
   現れないことを固定する。`c_name` を通らない出力地点が 1 つでも残れば落ちる
2. **`helper_names` と `PRELUDE_NAMES` が撤去されている** — 同名の項目が
   `src/codegen.rs` に存在しないこと。タスクの完了条件として確認する

### E2E Tests

1. 改名の実行 — `fn remove` `fn time` `fn size_t` を定義して呼び出し、
   期待した終了コードで動くこと
2. 全 25 ケース — 受理と終了コードが変わらないこと。gcc と clang の両方で確認する
3. 規格別の改名 fixture — C99 の `fn gets` と C23 の `fn memalignment` を含む受理ケースの
   生成結果を、gcc と clang の `-std=c99`、`-std=c11`、`-std=c17`、`-std=c23` で
   コンパイルする。C23 では標準と同じ `memalignment` 宣言を先行注入し、そのAPIをまだ持たない
   libc 上でも未改名の変異が失敗するようにする。C11 は既存の全 corpus laneで検査し、
   残る 3 版の fixture lane を CI に置く。
   `INT8_WIDTH` と C23 キーワードは診断されて C を生成しないため Integration Tests で扱う。
   全 corpus を 4 倍にせず、版間差分の境界だけをこの lane へ置く

### Snapshot Tests

既存 23 件の期待出力を更新する。`<stdlib.h>` の無条件 include が全件に効き、
`06_if_else` の `fn abs` が改名される。更新は目視レビューを 1 回で済ませるため、
実装の最後に 1 度だけ行う。

## Open Questions / Risks

1. **予約名の manifest が大きい**。標準ライブラリの外部名は数百件あり、
   列挙の誤りは静かな未定義動作として残る。行ごとの `clause` と `positive` / `negative` で
   誤りの多くは捕まるが、**書かなかった行**は捕まらない。manifest の作成を独立したタスクへ
   切り出し、C99・C11・C17・C23 の版間差分とサブクローズをたどったことを
   レビューで確認する。
2. **拒否する名前の追加**により、これまで通っていた `fn int8_t()` のような名前が拒否へ変わる。
   Requirement 3 criterion 5 は型検査の受理・拒否を対象にしており、
   名前の拒否は本仕様が新たに定めるものなので矛盾しないが、受理の変更ではある。
   影響は字句が識別子として通る名前に限られ、型トークン（`i32` `bool` など）は
   従来どおり構文解析の段階で拒否される。
3. **`<stdlib.h>` の無条件 include** により、検査を 1 つも含まないプログラムの生成 C にも
   未使用のヘッダが出る。未使用ライブラリの除去は roadmap の Deferred Decision（Phase 3）である。
