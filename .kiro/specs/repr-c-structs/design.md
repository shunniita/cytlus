# Design Document

## Overview

structの定義に`#[repr(C)]`を付けると、struct名・field名をCytlusの字面のまま出力し、`extern "C"`と`#[export]`の仮引数・戻り値で値渡しできるようにする。通常のstructは生成Cですでに宣言順の`typedef struct`になり、通常関数の間では値で受け渡されている。そのため、本機能の中心は新しいC出力ではなく、属性の構文、名前・field型・ABI型の検証にある。

### Goals

- C側が同じtag名・member名・member順を手書きできる名前の保証。
- 8固定幅整数・bool・入れ子のrepr(C) structだけからなるfield。
- extern/exportの境界での値渡しと、既存の評価順序・停止規則の維持。

### Non-Goals

float・配列・`str`・pointer・通常structのABI、他のrepr指定、union・enum・ビットfield、header生成、C側のlayoutの証明は扱わない。Cytlusが独自のpaddingやalignmentを定めることもしない。

## Boundary Commitments

### This Spec Owns

- トップレベルの属性列の解析（`#[export]`と`#[repr(C)]`の対象判定・重複・混在・回復）と、StructDefの属性位置。
- repr(C) structの名前・field名・field型の検証、ABI型判定へのrepr(C) structの追加、ABI型の診断文。
- repr(C)の名前にだけ適用する、C標準headerのmacro名とmacro予約接頭辞の表。
- repr(C)の別TU往復・layout計測のfixtureと16構成の実行入口、利用文書、検証記録。

### Out of Boundary

- 通常structの改名規則、`creserved`の既存の予約規則（全名前に適用される表）、通常の型検査・値のコピー・評価計画。
- export/extern固定名と通常structの名前の31文字衝突（既存の`validate_fixed_name`はstructと比較しない。既存の制約として記録だけ残す）。
- 空の通常struct `struct E {}` のC出力（C99–C17で構文違反になる既存の挙動。本specはrepr(C)の空structだけを拒否する）。
- C側の定義の一致、同じtarget ABI、Cの未定義動作の回避。

### Allowed Dependencies

Token/Span/TypeSyntax、Parserの回復、`collect_globals`・`resolve_globals`・`struct_graph`、`creserved::classify_rejected`・`is_remapped`、CNames/NameRegistry、ValidatedProgram、既存のcodegen、E2E runnerのC sidecar機能、CapturedCommand。新crateと汎用の属性frameworkは追加しない。

### Revalidation Triggers

ABI型の追加（float・配列等）、他のrepr指定、名前の有意長・予約名集合の変更、struct出力形式の変更、call/評価計画の変更時は、extern・export・名前安全化・評価順序と本specのlayout/往復fixtureを再検証する。

## Architecture

### Existing Architecture Analysis

- Parserのトップレベル`Hash`は`parse_export_function`へ直行し、`parse_export_attribute`は`export`以外を`unsupported attribute`で拒否する（`src/parser.rs`）。
- `collect_globals`がStructIdを割り当て、`resolve_globals`がfield型を`StructSchema`へ解決し、`struct_graph::build`が定義順と包含循環を検査する（`src/semantic.rs`、`src/struct_graph.rs`）。
- `validate_abi_type`は`Int`・`Bool`・`Unknown`（戻り値では`Unit`）だけを受理する。
- `CNames`は`is_remapped`に該当する名前だけを`cytlus_`付きへ改名し、全source名を占有集合へ入れてから導入名を割り当てる（`src/cnames.rs`）。
- `generate_struct`は宣言順のfieldで`typedef struct N { ... } N;`を出力し、struct定義はprototypeより前に出る。通常関数のstruct仮引数・戻り値は値渡しで、実引数は共通の評価計画を通る。

repr(C)の名前は検証で「改名対象ではない」ことを保証するので、CNamesとcodegenは変更せずに字面のまま出力される。struct tagとtypedef名はlinkageを持たず、Cは63文字を有意とする。repr(C)の名前は31文字以内なので63文字の範囲では完全一致だけが衝突になり、導入名は全source名の占有集合（完全一致）で避けられる。extern/exportがある場合の導入名は既存どおり31文字に収まる。したがって3.7はCNamesの変更なしに満たされる。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Lexer --> Parser
    Parser -->|StructDef.repr_c| Program
    Program --> Semantic
    CMacros --> Semantic
    Creserved --> Semantic
    Semantic -->|repr flags| ValidatedProgram
    ValidatedProgram --> CNames
    ValidatedProgram --> CodeGenerator
    CNames --> CodeGenerator
    CodeGenerator --> GeneratedC
    GeneratedC --> CCompiler
    CSidecar --> CCompiler
```

依存の向きは既存のまま保つ。repr(C)固有の判定はParser（属性）とsemantic（名前・型・ABI）に閉じ、codegenへrepr(C)専用の分岐を入れない。

### Technology Stack

| Layer | Choice | Role | Notes |
|---|---|---|---|
| Compiler | 既存Rust 2024と標準library | 属性・名前・型の検証 | 依存追加なし |
| Target | 標準C99以降 | `typedef struct`の値渡し | gcc/clang、C99/C11/C17/C23、O0/O2 |
| Validation | 既存Rust test、`run_e2e.ps1`、CapturedCommand | 診断・往復・layout | 標準14段を維持 |

## File Structure Plan

| Component | Modified / new files | Responsibility |
|---|---|---|
| AttributeSyntax | `src/ast.rs`, `src/parser.rs` | 属性列の解析、対象判定、重複・混在の診断、`StructDef.repr_c` |
| ReprContract | `src/semantic.rs` | repr(C)の記録、名前・field型・空structの検証、ABI型判定と診断文 |
| CMacros | 新規`src/cmacros.rs`, `src/lib.rs`（module宣言） | C99–C23標準headerのmacro名と予約接頭辞の表、`is_standard_macro_name` |
| ContractTests | 新規`tests/repr_c_structs.rs`。既存の`tests/c_export_functions.rs`は部分文字列`exported function types`だけを照合し、新しい文言もそれを含むので変更不要の見込み | 受理・拒否・位置・回復・字面出力・回帰 |
| RoundTrip | 新規`tests/e2e/cases/repr_c_*.cyt`（`// expect: 0`付き）と同名`.c`、新規`tests/snapshot/expected/repr_c_*.c`（LF固定） | 別TUのC mainとの往復と生成Cの固定 |
| LayoutAndMatrix | 新規`tests/repr_c/layout.cyt`, `tests/repr_c/layout.c`, `tests/repr_c/run_matrix.ps1` | layout計測と、往復caseを含む全16構成の実行入口 |
| UsageAndEvidence | `docs/LANGUAGE_SPEC.md`, `README.md`, `README.ja.md`、関連steering、本specの検証記録 | 利用手順・利用前提・対象外・証拠 |

`src/codegen.rs`・`src/cnames.rs`・`src/types.rs`・`src/validated.rs`は変更しない。実装中に字面出力の保証が崩れる経路が見つかった場合は、設計へ戻って対象を追加する。

## Components and Interfaces

| Component | Intent | Requirements | Dependencies | Contracts |
|---|---|---|---|---|
| AttributeSyntax | 属性の形と対象を確定する | 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7 | Token/AST P0 | Service |
| ReprContract | C互換structの名前・field・ABIを保証する | 2.1, 2.2, 2.3, 2.4, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 3.7, 3.8, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 5.1, 5.2, 5.3, 5.4 | semantic・creserved・CMacros P0 | Service |
| CMacros | C側でmacro展開される名前を判定する | 3.2, 3.3 | なし | Service |
| ContractTests | 診断と字面出力を固定する | 7.3, 7.4 | compile API P0 | Batch |
| RoundTrip | 別TUのCとの値の往復を観測する | 4.1, 4.2, 4.5, 4.6, 7.1 | E2E sidecar P0 | Batch |
| LayoutAndMatrix | layoutと全16構成を確かめる | 7.1, 7.2, 7.5 | CapturedCommand P0 | Batch |
| UsageAndEvidence | 利用手順と信頼境界を公開する | 6.1, 6.2, 6.3, 7.5 | 実行ログ P0 | Batch |

### AttributeSyntax

Service契約。

```rust
// src/ast.rs
pub struct StructDef {
    pub token: Token,
    pub repr_c: Option<Span>, // `#`から`]`まで。属性なしはNone
    pub name: Identifier,
    pub fields: Vec<StructField>,
}
```

Parserはトップレベルの`Hash`で`parse_attributed_item`へ入る。`#[...]`の列を読み、各属性を`Export`または`ReprC`と位置の組にする。`export`は引数なし、`repr`は`(` `C` `)`をちょうど1つ取る（`C`は`Ident`の字面で照合し、keywordにしない）。`repr`の後の`(`の欠落、`C`以外の名前・文字列リテラル・空の括弧、`C`の後の`,`等の余分なtoken、`]`の欠落は、その不正tokenの位置へ診断する。`repr`・`export`以外の名前は従来どおり`unsupported attribute`とする。

属性列を読んだ後の判定順は次のとおり。各規則は`tests/c_export_functions.rs`が固定する既存の`#[export]`の診断（文言・位置・件数・回復）を再現する。

1. 重複: 同じ種類の属性が2つ目以降に現れるたびに、その`#`へ重複の診断を1件ずつ出す（`#[export]`の既存の文言を保ち、`#[repr(C)]`も同じ形にする）。重複があれば対象の判定をせずに`Reported`で終える。
2. 対象: 後続tokenが`fn`なら`ReprC`、`struct`なら`Export`が対象外となる。それ以外（`extern`、EOF等）なら全属性が対象外。対象外の属性があれば、列の中で最初の対象外の属性の`#` tokenのspanに1件だけ診断する。`#[export]`の文言は既存の「only allowed before a top-level function definition」、`#[repr(C)]`は「only allowed before a top-level struct definition」とする。
3. 本体: 問題がなければ`parse_function`または`parse_struct_definition`を呼び、属性位置を設定する。その解析が失敗し、tokenを1つも消費していなければ、1token進めてから失敗を返す（現行`parse_export_function`の規則を`fn`と`struct`の両方に適用する。属性がtokenを消費済みのため`parse_program`側の同じ規則は働かない）。

対象の診断の後は既存の`synchronize`が`fn`・`struct`で止まり、その宣言は属性なしで解析される。nestedな位置（field・仮引数・文・式）の`#`も、既存の`synchronize`の後にこのトップレベルの経路へ戻る（現行の`#[unknown]`が`unsupported attribute`になるのと同じ経路）。

### ReprContract

Service契約。

- `collect_globals`は受理したstructごとに`repr_c: Option<Span>`を`RawGlobalIndex`へ並べて保持する。名前・field型・ABIの検査はすべて`RawGlobalIndex`を参照できる段階で行うので、`StructSchema`・`ValidatedProgram`には持たせない（codegenとCNamesは参照しない）。
- 名前の検証（3.2–3.6）は全宣言の収集後に、受理されたrepr(C) structだけに対して行う。
  - struct名: ASCII英字で始まる英数字・underscoreで31文字以内であり、`classify_rejected(FileScope)`と`is_remapped(FileScope)`に該当せず、`cmacros::is_standard_macro_name`にも該当しないこと。違反時はstruct名へ診断する。
  - `main`（3.4）: `collect_globals`はstructを先に索引へ入れ、同名の関数の側を「conflicts with struct name」で拒否するので、structは索引に残る。そのため`program.functions`・`program.extern_functions`・struct列を直接調べ、`main`という名前の別の宣言が1つもない場合だけ3.4の診断を出す。
  - 31文字衝突（3.6）: 比較対象は、改名対象でない（`is_remapped(FileScope)`に該当しない）関数（通常・export）・extern関数・他のstruct。完全一致は既存の重複規則に任せ、同一でない名前の先頭31文字の一致だけをrepr(C) struct名で診断する。全宣言の収集後に比較するので宣言順に依存しない。
  - field名（3.3）: `classify_rejected(Member)`は既存の`collect_unique_fields`がすでに診断するので重ねない。repr(C)の検査は文字種・長さ・`is_remapped(Member)`・`is_standard_macro_name`だけを見て、違反時はfield名へ診断する。
- field型（2.1–2.3）: `resolve_globals`で全structの型を解決した後、repr(C) structの各fieldを判定する。`Int`・`Bool`・`Struct(id)`でかつ`id`がrepr(C)、または既に診断済みの`Unknown`だけを受理する。`Unit`は既存の`resolve_named`が「`Unit` holds no value」を出して`Unknown`を返すので、その既存の診断だけが出る。それ以外はfieldの型注釈へ「`#[repr(C)]` struct fields must be fixed-width integers, bool or `#[repr(C)]` structs」を出す。fieldがなければstruct名へ診断する。包含循環は既存の`struct_graph`に任せる（2.4）。
- ABI型（4.1–4.4）: `validate_abi_type`へrepr(C)の判定を渡す。`Struct(id)`は、`id`がrepr(C)なら受理し、そうでなければ「struct `N` must be declared with `#[repr(C)]` to be used in {kind} function types」を出す。その他の対象外の型には「{kind} function types must be fixed-width integers, bool or `#[repr(C)]` structs (Unit is allowed only as a return type)」を出す。診断の位置と件数は従来と同じにする。
- 通常の意味論（5.1、5.2、5.4）: repr(C)の有無を型・可変性・コピー・演算の検査に持ち込まない。`ResolvedType::Struct(id)`は従来どおりで、repr(C)は`RawGlobalIndex`にだけ持つ。

### CMacros

Service契約。`pub(crate) fn is_standard_macro_name(name: &str) -> bool`。

- 完全一致表: C99（N1256）・C11（N1570）・C17（N2310）・C23（N3220）のlibrary節とAnnex Bで、標準headerがobject-like macroとして定義する名前の和集合。iso646の`and`等、`bool`・`true`・`I`・`complex`・`errno`・`NULL`等を含む。function-like macro（`isgreater`、tgmathの`log`等）は直後に`(`がなければ展開されず、member宣言・field参照を壊さないので含めない（要件3.2・3.3）。
- 接頭辞表: 各版のfuture library directions（C99 7.26、C11/C17 7.31、C23 7.33）が「headerのmacroとして予約する」と定める形。例として`E`+数字/大文字、`FE_`+大文字、`LC_`+大文字、`PRI`/`SCN`+小文字/`X`、`SIG`+大文字、`SIG_`+大文字、`INT`/`UINT`で始まり`_MAX`・`_MIN`・`_WIDTH`・`_C`で終わる名前、`FP_`/`MATH_`等の大文字接頭辞を含む。
- 各行は節番号・header・正例・負例を持ち、`creserved`と同じく「正例に一致し、負例に一致しない」unit testで固定する。
- 既存の`creserved::RULES`には加えない。加えると通常の名前の受理・改名が変わり、5.3・5.4に反する。この表はrepr(C)の名前の検証だけが参照する。

表の網羅性はこの部品の最大のリスクである。一次資料（open-std.orgの各版draft）の節番号で行を追跡し、cppreference等の二次資料だけで決めない。

### RoundTrip

Batch契約。`tests/e2e/cases/repr_c_*.cyt`はCytlusの`main`を持たない。同名の`.c` sidecarにC `main`・手書きの同じtag定義・prototype・外部C実装を置き、既存runnerが別TUとしてbuild/runする。caseは次を観測する。

- 8整数の端値とboolを持つfield、paddingのあるlayout（`u8`の後の`u64`、`bool`の後の`i32`）、8 byte以下・9–16 byte・16 byte超のstruct、入れ子のrepr(C) struct。
- `#[export]`の仮引数・戻り値、`extern "C"`の仮引数・戻り値、C→Cytlus→Cの往復。
- extern実引数の左から各1回の評価と、受け取った値をコピー後に変更しても元に影響しないこと（4.6）。

snapshotで生成Cの字面（tag・typedef・member名・member順）を固定する。

### LayoutAndMatrix

Batch契約。`tests/repr_c/layout.cyt`はextern関数を呼ばず`main`も持たないrepr(C) structの集合で、`run_matrix.ps1`が`layout.cyt`を`target/test-logs/repr-c/<run-id>/layout_generated.c`へ変換し、`tests/repr_c/layout.c`はそれを改変せず`#include`で取り込む。`layout.c`は`i32`等のtypedefを再定義せず、`intN_t`・`bool`で別tagの手書きの写しを定義し、`sizeof`と各fieldの`offsetof`を比較して不一致があれば非0で終了する。`pwsh -NoProfile -File tests/repr_c/run_matrix.ps1`はgcc/clang×C99/C11/C17/C23×O0/O2の16構成で、layout probeと`repr_c_*`の往復caseを`run_e2e.ps1 -Filter`経由で実行する。c23の構成では`run_e2e.ps1`と同じく`-include tests/e2e/c23_reserved_name_probe.h`を付ける。`run_e2e.ps1`は一時directoryを削除するので、`run_matrix.ps1`は往復caseも自分で変換して生成Cのhashを記録する。完全command・stdout/stderr・終了コード・compiler version・入力と生成Cのhashを`target/test-logs/repr-c/<run-id>/`へ保存する。

標準の`run_compact.ps1`は既存の段（gcc/clang×O0/O2のc11 E2E）で`repr_c_*`の往復caseを実行し、新しい段は追加しない。

### UsageAndEvidence

`docs/LANGUAGE_SPEC.md`の構造体の節に`#[repr(C)]`を加え、外部C関数の節とCからCytlus関数を呼ぶ節のABI型の表と「structは未対応」の記述を更新する。例には、Cytlusのstruct定義と対応するCの`typedef struct`・prototype、export/externでの値渡し、C `main`とcompile/link/run commandを載せ、実際に実行して確かめる。利用前提（同じtag名・member名・順序・対応するC型、同じtarget ABI、互換prototype、`bool` memberへの0・1以外の格納を含む未定義動作の回避）と対象外（float・配列・`str`・pointer・通常structのABI、他のrepr、header生成）を明記する。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1–1.7 | 属性の形・重複・位置・混在・回復・通常識別子 | AttributeSyntax | `parse_attributed_item`、`StructDef.repr_c` | parse→診断 |
| 2.1–2.4 | field型・空struct・包含 | ReprContract | `resolve_globals`、`struct_graph` | resolve→診断 |
| 3.1, 3.7, 3.8 | 字面出力・導入名の回避・宣言順 | ReprContract（改名されない保証）、既存CNames・codegen | `is_remapped`、NameRegistryの占有集合 | validate→generate |
| 3.2–3.6 | 名前規則・main・重複・31文字衝突 | ReprContract, CMacros | `classify_rejected`・`is_remapped`・`is_standard_macro_name` | 全宣言の収集→検証 |
| 4.1–4.4 | ABI型の受理と診断文 | ReprContract | `validate_abi_type` | signature検証 |
| 4.5, 4.6 | 別TUとの値渡し・評価順序 | 既存codegen, RoundTrip | 共通の評価計画 | generate→別TU実行 |
| 5.1–5.4 | 通常structとの共存・回帰 | ReprContract, ContractTests | 既存の型検査 | 既存経路 |
| 6.1–6.3 | 利用手順・前提・対象外 | UsageAndEvidence | 文書 | 例の実行 |
| 7.1, 7.2 | 往復・layoutの16構成 | RoundTrip, LayoutAndMatrix | `run_matrix.ps1` | build/link/run |
| 7.3, 7.4 | 負例・互換性 | ContractTests | compile API | 診断の照合 |
| 7.5 | 標準検証と証拠 | LayoutAndMatrix, UsageAndEvidence | `run_compact.ps1` | 全体回帰 |

## Data Models

`StructDef.repr_c: Option<Span>`と`RawGlobalIndex`の`repr_c`列だけを追加する。永続データはない。`ResolvedType`は変えず、repr(C)は型の同一性に影響しない。

## Error Handling

すべて既存の位置付きDiagnosticで報告し、診断が1件でもあればCを出力しない。属性の形の不正は不正token、重複は2つ目以降の各`#`、対象外・混在は最初の対象外の属性の開始、field型はfieldの型注釈、空structと名前の違反はstruct名またはfield名、ABI型は型注釈（戻り値省略時は従来どおり関数名）を指す。Cコンパイラ・linkerのエラーや実行時の不一致は、runnerの既存の区別と完全ログで失敗として残す。

## Testing Strategy

- **構文（1.1–1.7, 7.3, 7.4）**: 最初に`#[repr(C)] struct P { x: i32 }`の受理testを現行compilerで実行し、REDを記録する。`#[repr]`、`#[repr()]`、`#[repr(D)]`、`#[repr(C, packed)]`、`#[repr(C,)]`、`#[repr("C")]`、`#[repr = C]`、`]`の欠落、3つ以上の重複、`#[repr(C)] struct 1 {}`の1件だけの診断、`fn`・`extern`・EOF・nested位置への付与、`#[export]`との2順序の混在、属性外の`repr`・`C`の識別子について、診断位置・件数・後続宣言の回復・C不出力を確認する。
- **意味（2.1–2.4, 3.1–3.8, 4.1–4.4, 5.1–5.4）**: 全scalar field、入れ子、対象外のfield型ごとの拒否、空struct、自己包含・循環、名前の31/32文字境界、非ASCII、予約名、改名対象（`FILE`等）、標準macro名（`EDOM`、`I`、`INT_MAX`、`errno`）、予約接頭辞（`EINVAL`、`SIGFOO`、`LC_FOO`）、function-like macro名（`log`）の受理、`Unit` fieldの既存の診断、`main`（`fn main`との2順序の共存では`main`の診断を出さない）、宣言順を逆にした31文字衝突、ABIでの通常structとその他の型の新しい文言、通常structの改名規則が変わらないこと、`==`の拒否を確認する。既存のextern/export testは部分文字列で照合するので変更しない見込みで、失敗した場合だけ期待値を新しい文言へ更新する。
- **CMacros**: 全行の正例・負例のunit test。
- **往復とlayout（4.5, 4.6, 7.1, 7.2）**: RoundTripのcaseとlayout probeを全16構成で実行する。
- **文書（6.1–6.3）**: 文書のCytlusとC mainを実際に生成・build/link/runする。
- **最終回帰（7.5）**: `pwsh -NoProfile -File tests/run_compact.ps1`の14段、`tests/repr_c/run_matrix.ps1`の16構成、fmt/clippy、変更Rustファイルの`cccc`を行う。

## Security Considerations

C側の定義の不一致、ABIの差、`bool` memberへの不正な値、C側のメモリ不正はCytlusだけでは検出できない。`#[repr(C)]`はC側の安全性を証明するものではなく、その利用条件を文書化する。runnerに任意commandの実行口は増やさない。
