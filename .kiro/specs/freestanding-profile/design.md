# Design Document

## Overview

`cytlusc --freestanding <source>`で、freestanding実装だけで受理されるCを出力する。実測では、生成Cがhostedに依存するのは停止の入口が呼ぶ`abort`だけで、`<stdio.h>`はどの生成Cも使っていない。そのため変更は「preludeのheaderをprofileで選ぶ」「停止の入口の本体をprofileで変える」「handler名を名前安全化に登録する」「CLIとcompile APIでprofileを選ぶ」の4点に限られる。型・式・文・評価計画の生成は変えない。

### Goals

- freestanding出力のheaderを`<stdint.h>`・`<stdbool.h>`だけにし、標準libraryの関数を呼ばない。
- 停止の入口を1つに保ったまま、freestandingでは利用者のhandlerを呼んでから戻らずに停止する。
- hosted出力（`--freestanding`なし）を、handler名を使う入力を除いて従来とbyte単位で同じに保つ。

### Non-Goals

debug/releaseのビルドprofile、恒常的なC99 lane、module・到達可能性、hosted出力の未使用`<stdio.h>`の削除、handlerのheader生成、freestanding向けlibraryは扱わない。

## Boundary Commitments

### This Spec Owns

- `TargetProfile`（`Hosted`・`Freestanding`）と、CLI・compile APIでのprofileの選択。
- `creserved`のprelude manifestのprofileの次元（各headerがfreestandingで出力されるか）と、handler名の固定の定義と改名規則。
- 停止の入口の本体と、freestandingでのhandlerの宣言。
- freestanding出力の検査・実行の入口（`tests/freestanding/`）、利用文書、検証記録。

### Out of Boundary

- 停止が必要な検査の種類と、検査を呼ぶ場所（既存の算術・shift・変換・添字・浮動小数の各spec）。
- 予約名の集合（profileで変えない）と、既存の固定名の規則（extern・export・repr(C)）。
- handlerの実装、freestanding環境のstartup・linker・`main`の扱い、compilerが生成する補助関数。

### Allowed Dependencies

`creserved`（HEADERS・TYPEDEFS・RULES・`is_remapped`）、CNames/NameRegistry、ValidatedProgram、既存のcodegen（`needs_trap`の判定と停止の入口の呼び出し）、`tests/cli.rs`の起動方法、`tests/repr_c/run_matrix.ps1`とCapturedCommandの記録規約、`tests/c_export/run_nonreturn.ps1`の非復帰probeの方式。新crateは追加しない。

### Revalidation Triggers

preludeのheader・typedefの変更、停止の入口や`needs_trap`の判定の変更、標準libraryの関数を呼ぶ新しい生成コード、CLIの引数の追加、予約名・改名規則の変更時は、本specのfreestanding検査と実行検証を再実行する。

## Architecture

### Existing Architecture Analysis

- `CodeGenerator::generate`（`src/codegen.rs`）は`creserved::HEADERS`を全件出力し、`needs_trap`のときだけ`runtime::trap_entry`で`static void cytlus_trap(void) { abort(); }`を出す。停止の入口の名前は`CNames`が`cytlus_trap`から割り当てる。
- `creserved::RUNTIME_DEPENDENCIES`（`abort`）はファイルスコープで改名される名前であることがtestで固定されている。`is_remapped`に該当する名前は、通常の宣言では`cytlus_`付きへ改名され、extern・export・repr(C)の固定名では拒否され、導入名の割当てでも避けられる。
- `compile(CompileInput)`は55か所で構築され、`CodeGenerator::new(&ValidatedProgram)`はunit testから5か所で呼ばれる。
- `src/main.rs`は`args[1]`だけを読み、第2引数以降を無視する。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    CLI[main.rs] -->|TargetProfile| Compile[compile_with_profile]
    Compile --> Parser --> Semantic --> ValidatedProgram
    ValidatedProgram --> CodeGenerator
    Profile[TargetProfile] --> CodeGenerator
    Creserved[creserved HEADERS + handler rule] --> CodeGenerator
    Creserved --> CNames
    CodeGenerator --> GeneratedC
```

profileはparser・semanticへ渡さない。受理と診断がprofileに依存しないこと（要件1.4・4.3）は、この依存の向きで保証する。

### Technology Stack

| Layer | Choice | Role |
|---|---|---|
| Compiler | 既存Rust 2024と標準library | profileの選択と出力 |
| Target | C99–C23のfreestanding実装 | `<stdint.h>`・`<stdbool.h>`だけ |
| Validation | Rust test、PowerShell runner、CapturedCommand | 構文検査・handlerの実行・非復帰 |

## File Structure Plan

| Component | Modified / new files | Responsibility |
|---|---|---|
| ProfileSelection | `src/lib.rs`, `src/main.rs` | `TargetProfile`、`compile_with_profile`、CLIの引数の解釈と誤りの拒否 |
| PreludeManifest | `src/creserved.rs` | headerのprofileの次元、`TRAP_HANDLER`の定数と`is_remapped`での扱い、既存のmanifest testの拡張 |
| TrapEntry | `src/codegen.rs`, `src/codegen/runtime.rs` | profile別のheader出力、handlerの宣言、停止の入口の本体 |
| ContractTests | 新規`tests/freestanding_profile.rs`、`src/codegen/tests.rs`（必要な場合だけ） | 出力の形・hosted不変・名前・CLI・profile間の診断一致 |
| FreestandingMatrix | 新規`tests/freestanding/run_matrix.ps1`、`tests/freestanding/cases/*.cyt`、`tests/freestanding/handler.c`、`tests/freestanding/returning_handler.c` | 全E2E入力の構文検査、handlerの実行、非復帰 |
| UsageAndEvidence | `docs/LANGUAGE_SPEC.md`, `README.md`, `README.ja.md`、`.kiro/steering/product.md`・`tech.md`・`roadmap.md`、本specの検証記録 | 利用手順・前提・対象外 |

`src/cnames.rs`は変更しない。handler名は`creserved`の改名規則に入るので、既存の割当てが利用者の宣言を改名し、導入名もhandler名を避ける。

## Components and Interfaces

| Component | Intent | Requirements | Contracts |
|---|---|---|---|
| ProfileSelection | profileを選び、受理・診断と独立に出力だけを変える | 1.1, 1.2, 1.3, 1.4 | Service |
| PreludeManifest | header・handler名の正本 | 2.1, 4.1, 4.2, 4.3 | State |
| TrapEntry | profile別の停止の入口 | 2.2, 2.3, 3.1, 3.2, 3.3, 3.4, 3.5 | Service |
| ContractTests | 形・不変・名前・CLI | 1.1–1.4, 2.1–2.3, 3.5, 4.1–4.3, 6.4 | Batch |
| FreestandingMatrix | 実compilerでの検査と実行 | 2.4, 3.1, 3.2, 3.4, 6.1, 6.2, 6.3, 6.5 | Batch |
| UsageAndEvidence | 利用手順と信頼境界 | 5.1, 5.2, 5.3, 5.4, 6.5 | Batch |

### ProfileSelection

```rust
// src/lib.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetProfile { Hosted, Freestanding }

pub fn compile_with_profile<'a>(input: CompileInput<'a>, profile: TargetProfile)
    -> Result<String, CompileFailure<'a>>;
pub fn compile<'a>(input: CompileInput<'a>) -> Result<String, CompileFailure<'a>> {
    compile_with_profile(input, TargetProfile::Hosted)
}
```

`CompileInput`へfieldを足さない（55か所の構築を変えない）。`CodeGenerator::new`は従来どおりhostedで、`CodeGenerator::with_profile(&ValidatedProgram, TargetProfile)`を加える。

CLI（`src/main.rs`）は次の順に判定する。

1. 第1引数が`--freestanding`なら、第2引数をsourceとし、第3引数以降があれば、または第2引数がないか`--freestanding`なら、使い方を出して非0で終える。
2. 第1引数が`--freestanding`でなく、第2引数以降に`--freestanding`があれば、使い方を出して非0で終える。
3. それ以外は従来どおり第1引数をsourceとし、第2引数以降を無視する。

1.3の誤りの使い方の文は`Usage: {prog} [--freestanding] <source_file>`とする。引数なしの場合の従来の文言・終了コード・出力先は変えない（6.4）。

### PreludeManifest

- `PreludeHeader`へ`freestanding: bool`を加える。stdintとstdboolが`true`、stdioとstdlibが`false`。出力の順序は従来のまま、freestandingでは`true`のものだけを出す。
- `RULES`はC99–C23の予約規則の正本なので、Cytlusが定める名前を入れない（`wrapping_*`等を`semantic.rs`に置いた前例と同じ。`RULES`に入れると`external_linkage_rules_cover_every_expected_subclause`の期待にも反する）。代わりに`RUNTIME_DEPENDENCIES`の隣へ`pub const TRAP_HANDLER: &str = "cytlus_trap_handler";`を置き、`is_remapped`が`position == FileScope`かつ名前が`TRAP_HANDLER`のときにもtrueを返すようにする。moduleのdocにこの例外を1行で書く。既存の`runtime_dependencies_are_remapped_at_file_scope`を`TRAP_HANDLER`にも広げ、BlockScope・Memberでは改名されないことのtestを加える。`is_remapped`を使う3か所（`NameRegistry::allocate`、`allocate_source_name`、固定名の検証）は変更なしでこれを使う。
- 規則は全profileに共通なので、予約名の集合はprofileで変わらない（4.3）。hostedでも`cytlus_trap_handler`という利用者の宣言は`cytlus_cytlus_trap_handler`へ改名され、固定名（extern・export・repr(C)）では既存の「改名対象の名前の拒否」で診断される（4.1・4.2）。

### TrapEntry

`runtime::trap_entry(name, profile)`が停止の入口の行を返す。

- Hosted: 従来どおり`static void {name}(void) {{ abort(); }}`（`RUNTIME_DEPENDENCIES`の分解を保つ）。
- Freestanding: `void cytlus_trap_handler(void);`と`static void {name}(void) {{ cytlus_trap_handler(); for (;;) {{}} }}`の2行。

`for (;;)`は式2の省略が非0の定数式に置き換わるので、C11 6.8.5p6・C23 6.8.5p4の終了の仮定の対象外で、C99には終了の仮定がない。検査の呼び出し側は既存のまま（`if (...) { cytlus_trap(); }`の後に演算）で、抽象機械では停止の入口から戻らないため後続は評価されない（3.2）。出力条件は既存の`needs_trap`を共有し、検査がない入力ではhandlerの宣言も出さない（3.5）。headerとtypedefの後、型定義の前という出力位置も従来と同じにする（2.3）。

### FreestandingMatrix

`pwsh -NoProfile -File tests/freestanding/run_matrix.ps1`が次を行い、完全command・両stream・終了コード・compiler version・入力と生成Cのhashを`target/test-logs/freestanding/<run-id>/`へ保存する。生成Cのtranslation unitは`-std=X -OX -ffreestanding -fno-builtin -pedantic-errors -Werror=implicit-function-declaration -c`でcompileし、hostedのCは通常どおりcompileし、通常のcompiler driverでlinkする。

1. 構文検査（6.1、2.4）: `tests/e2e/cases/*.cyt`のうちhostedでcompileできる全入力（現時点で120件）を`--freestanding`で変換し、生成Cのファイル上のinclude行が2つだけであることと、hosted出力に停止の入口がない入力ではfreestanding出力にもhandlerの宣言がないことを確かめる。gcc/clang×C99/C11/C17/C23の8構成で、生成Cだけ（C sidecarは使わない）を`-ffreestanding -fno-builtin -pedantic-errors -Werror=implicit-function-declaration -Werror=unused-function -c`でcompileする（960回）。c23では既存のE2Eと同じく予約名probe header（`<stddef.h>`だけをincludeする）を`-include`する。
2. handlerの実行（6.2）: `tests/freestanding/cases/*.cyt`（Cytlusの`main`を持ち、`extern "C" fn record(v: i32)`で値を外部Cへ記録してから検査に失敗するcase、失敗しないcase）を、`handler.c`（`record`と`cytlus_trap_handler`を定義するhosted C。`record`は値を1行出力し、handlerは印を出力して固有の終了コード42で終える。どちらも出力のたびに`fflush(stdout)`する）とlinkし、16構成で実行する。期待は、失敗するcaseで終了コード42・handlerの印がちょうど1回・失敗前の記録の列、失敗しないcaseで終了コード0・handlerの印なし。同じ入力をhostedで変換して同じ`record`とlinkした実行（`abort`で非0終了、stderrは比較しない）と、検査の失敗より前の記録の行だけを比べて一致を確かめる。
3. 非復帰（6.3）: gcc/clang×C99/C11/C17/C23×O0/O2の16構成で実行する。caseは`record(1)`、検査に失敗する演算、`record(2)`の順で書いた関数を`main`から呼び、呼び出しの後に`record(3)`を置く。戻るhandler（`returning_handler.c`。印を出力して`fflush`し、戻る）とlinkした実行は、timeout 2000msで`TimedOut`となり、出力がちょうど`1`・handlerの印の順の前置きであること（`2`・`3`が出ないこと）を合格とする。検査に失敗しない対照のcaseは、終了コード0と`1`・`2`・`3`の全記録を合格とする。方式は`tests/c_export/run_nonreturn.ps1`に倣う。

標準の`run_compact.ps1`には段を加えない。

### UsageAndEvidence

`docs/LANGUAGE_SPEC.md`に「freestanding向けの出力」の節を加え、`--freestanding`、生成Cのheader、handlerの定義例（`[[noreturn]]`・`_Noreturn`を付けない理由を含む）、`-ffreestanding`でのcompile command、5.2・5.4の前提、5.3の対象外を示す。READMEとsteeringの状態を同期する。

## Requirements Traceability

| Requirement | Components | Interfaces | Flows |
|---|---|---|---|
| 1.1–1.4 | ProfileSelection, ContractTests | `compile_with_profile`, CLI | args→profile→出力 |
| 2.1–2.3 | PreludeManifest, TrapEntry, ContractTests | `HEADERS.freestanding`, `trap_entry` | generate |
| 2.4 | FreestandingMatrix | run_matrix 1 | 8構成の構文検査 |
| 3.1–3.5 | TrapEntry, FreestandingMatrix | `trap_entry`, `needs_trap` | 停止→handler→loop |
| 4.1–4.3 | PreludeManifest, ContractTests | `TRAP_HANDLER`, `is_remapped` | 改名・拒否 |
| 5.1–5.4 | UsageAndEvidence | 文書 | 例の実行 |
| 6.1–6.3 | FreestandingMatrix | run_matrix 1–3 | 8・16構成 |
| 6.4 | ContractTests | Rust test | 名前・CLI・不変 |
| 6.5 | FreestandingMatrix, UsageAndEvidence | 標準検証と記録 | 全体回帰 |

## Data Models

`TargetProfile`、`PreludeHeader.freestanding`、`TRAP_HANDLER`と`is_remapped`のFileScopeの例外だけを加える。永続データはない。

## Error Handling

CLIの引数の誤りはstderrへ使い方を出し、終了コード1、stdoutへのC出力なし。compileの診断は従来どおり。runnerの失敗（変換・compile・実行・timeoutの判定）は既存のrunnerと同じく失敗として残す。

## Testing Strategy

- **ProfileSelection・TrapEntry（1.1–1.4, 2.1–2.3, 3.5）**: 最初に`compile_with_profile(..., Freestanding)`の出力にstdio/stdlibが含まれないことを求めるtestでREDを記録する。代表入力（検査あり・なし）でhosted出力が従来の`compile`と同一であること、freestanding出力との差分がheader・handler宣言・停止の入口の本体だけであること、診断がprofile間で一致することを確かめる。
- **名前（4.1–4.3）**: `fn cytlus_trap_handler`・struct・仮引数・localの各位置での改名（ファイルスコープだけ）、`extern "C"`・`#[export]`・`#[repr(C)]`での拒否、導入名がhandler名を避けること、予約名の集合がprofileで変わらないことを確かめる。
- **CLI（1.2, 1.3, 6.4）**: `tests/cli.rs`の方式で、`--freestanding <source>`、引数なしの`--freestanding`、余分な引数、第2引数以降の`--freestanding`、`--freestanding`の繰り返し、flagなしの余分な引数の無視を確かめる。
- **実compiler（2.4, 3.1–3.4, 6.1–6.3）**: FreestandingMatrixの1–3。
- **回帰（6.5）**: 標準検証の14段（hostedのsnapshot 120件の不変を含む）、fmt・clippy、変更Rustファイルのcccc。

## Security Considerations

handlerが戻った場合の無限loopは、意図した停止であっても電力やwatchdogに影響しうる。handlerの実装、`[[noreturn]]`の不一致、handlerからの再入、compilerの補助関数はCytlusでは検査できず、文書で利用者の責任として示す。
