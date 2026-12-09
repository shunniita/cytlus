# hostedプログラムを起動するmain関数の設計

## Overview

引数なしのCytlusの `main` をhosted C99以降で起動できるようにする。Cytlusの関数本体とCランタイムの起動関数を分け、`Unit` の正常復帰を0へ、`i32` の正常復帰を対象Cの `int` へ変換する。

設計時のHEADは `3e5558aef9a807ca4fe2635cd3e31d4b2e8940e1`。生成Cの調査基点は `30254aa30bcfdad7e98954d389ba3b5b4abd41e4` で、両版間のsrc・testsに差はない。要件SHA-256は `813cb02ad8a78f016876f6172edfc2bccfc092501ba72b3c096f6b41f66fcafc`。要件の仮承認に基づく設計案であり、人による正式承認と設計の独立レビューは別途行う。

### Goals

- hostedのrootで引数なしの `main` を `Unit` または `i32` として定義し、標準Cの `int main(void)` から起動する。
- Cytlusからの直接呼び出しでは、宣言どおりの戻り型、後始末、非復帰の挙動を保つ。
- 無効なhosted署名と全対応C規格で衝突する固定名を、公開コンパイルAPIとCLIで位置付き診断にする。
- i32起動に必要なヘッダの名前衝突を、生成対象と対象C環境に限定して扱う。

### Non-Goals

コマンドライン引数、freestanding startup、終了ステータスのOS間統一、Cへの公開署名の拡張、一般的な関数値・無名関数は扱わない。

## Boundary Commitments

### This Spec Owns

- hostedのroot通常関数 `main` に対する署名検査と、検査済みの起動計画。
- hosted起動用C関数、Cytlus本体用C名、両者の戻り値の変換。
- 上記の変更に伴う公開コンパイルAPI・CLIの接続、保持される固定ABI名の診断、起動時だけの内部名の安全化、回帰差分の分類。

### Out of Boundary

- 関数本体の型付け、return式の評価、deferの登録・実行、停止・外部非復帰・無限ループは既存処理が所有する。
- root以外の `main`、`#[export] main`、generic `main`、extern宣言の既存の受理・拒否規則を変更しない。
- ライブラリに起動関数を足さず、freestandingの署名・C名・出力を変更しない。
- 隣接仕様の凍結済み承認記録や意味論oracleは更新対象に含めない。

### Allowed Dependencies

`ValidatedProgram` の解決済み署名、`FunctionId`、`ModuleId`、ASTの位置情報、`CNames` の既存レジストリ、既存の診断・SourceMap・KeepSetを使う。整数限界の名前一覧は `src/cmacros.rs` のlimits.h行を起点とし、起動計画専用の分類として使う。全体の名前拒否・予約集合は拡張しない。起動用コードはC99標準の `int`、`<stdint.h>`、`<stdlib.h>`、必要時の `<limits.h>` に依存し、新しいRust依存を追加しない。

依存方向は、既存意味解析 → 検証済み境界 → 既存KeepSet → 起動計画と名前衝突検査 → C名割当 → コード生成。起動計画は型推論や本体の再解析をせず、名前割当と生成器は意味解析のscopeを再参照しない。CLIは計画を作らず公開コンパイルAPIの結果を描画する。

### Revalidation Triggers

- 起動計画の選択条件、戻り型、診断位置、limits.hの名前分類・条件付きguard、C名・リンケージ、生成部の順序を変える場合は、このspecの両プロファイル比較をやり直す。
- defer、return capture、通常関数呼び出し、到達可能性、C予約名の割当が変わる場合は、直接呼び出しと一回実行の試験を再実行する。
- ほかのfeatureを統合してhostedの生成Cが変わる場合は、そのfeatureの凍結oracleを保持したまま起動関数由来の差分を再分類する。

## Architecture

### Existing Architecture Analysis

`compile` は `compile_with_profile` のhosted既定。importなしではParser → `validate_for_compilation` → `CodeGenerator` を通る。importありの単一入力APIは `compile_program` へ委譲する。`compile_program` はloaderとSourceMapを作り、意味解析後にKeepSetを計算する。CLIはimportの有無にかかわらず `compile_program` を呼ぶ。

現在の `format_signature` はCytlusの解決済み戻り型をそのままCへ出し、CNamesはrootの `main` をC名 `main` に保つ。Unitの `void main(void)` がhostedで拒否される根本原因は、この同一視にある。i32も `int32_t` の別名なので、対象によって `int` と同じ型とは限らない。

`generate_return` はdeferがあるreturn値を宣言型のlocalへ先に保存し、その後deferを出す。これを起動用変換へ置き換えず、その関数が正常に戻った後だけ変換する。KeepSetはroot通常関数を既に保持するので、新しい到達可能性のrootを作らない。

### Architecture Pattern & Boundary Map

公開compile経路では通常関数と起動アダプタを分ける。hostedの有効なroot `main` には常にアダプタを生成し、i32がCのintと同幅の環境でも同じ構造を使う。

```mermaid
graph LR
    Sources[Source input] --> Semantic[Existing semantic validation]
    Semantic --> Keep[Existing retained set]
    Keep --> Entry[Entry plan and name checks]
    Entry --> Names[C name assignment]
    Names --> Body[Typed Cytlus body]
    Names --> Startup[C startup]
    CytlusCall[Cytlus direct call] --> Body
    Startup --> Body
    Startup --> Conversion[Startup result conversion]
```

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|---|---|---|---|
| Compiler | 既存Cargo.lockのRust構成 | 起動計画と診断 | 新規crateなし |
| C target | C99 / C11 / C17 / C23 | `int main(void)` と整数範囲 | Rustをビルドしたホストのint幅をC targetへ流用しない |
| Validation | 既存PowerShell runner、GCC、Clang | API・CLI・生成C・実行検証 | 実targetによる狭いintの検証を区別する |

## File Structure Plan

### Directory Structure

新規の起動計画は `src/entry_point.rs`、起動用Cの描画は `src/codegen/entry_point.rs` に置く。通常の文・式・deferの描画は既存ファイルの責任を保つ。

### Modified Files

| Path | Component | Responsibility |
|---|---|---|
| `src/entry_point.rs` 新規 | EntryPointPlan | profile・解決済みroot署名・KeepSetから計画、固定名診断、条件付きguardを返す |
| `src/lib.rs` | CompileGateway | 起動計画の失敗を既存のCompileFailure / ProgramFailureへ接続する |
| `src/codegen.rs` | CStartup | 既存constructorを保つ追加の計画受渡し経路、通常本体の内部リンケージ、末尾の起動用描画への接続 |
| `src/codegen/entry_point.rs` 新規 | CStartup | Unitとi32の起動用C、i32専用header、宣言元を含む条件付きguardを描画する |
| `src/cnames.rs` | EntryNames | 既存名の割当後に起動本体・結果名を配賦し、必要時だけ内部名へ安全な写像を足す |
| `src/cmacros.rs` | EntryPointPlan | limits.hの既存行へAllDialects / TargetConditionalの区別を持つ内部accessorを追加する。名前集合・既存判定結果は変えない |
| `src/codegen/tests.rs`、`src/codegen/reachability_tests.rs`、`src/validated.rs` | CompileGateway / CStartup | 既存の低水準描画契約を保ち、新しいcompile経路との対照を検証する |
| `tests/hosted_entry_point.rs` 新規 | EntryVerification | 公開API、診断span、CLI、保持固定名、profile・library境界を検証する |
| `tests/hosted_entry_point/run_matrix.ps1`、同ディレクトリのcases・C観測host 新規 | EntryVerification | 厳密Cと起動・直接呼び出し・defer・狭いint・規格別固定名guardの独立oracleを検証する |
| `tests/run_compact.ps1` | EntryVerification | 起動用の検証を既存の直列実行へ接続する |
| `tests/snapshot/expected/*.c`、`src/cnames.rs` 内の名前assertion | EntryVerification | 対象差分を個別照合し、必要な期待Cだけを更新する |
| `README.md`、`docs/LANGUAGE_SPEC.md`、`src/lib.rs` のprofile説明 | UsageContract | hosted署名と正常復帰・freestandingとの差を公開する |

`src/semantic.rs`、`src/semantic/generic_types/functions.rs`、`src/reachability.rs`、`src/creserved.rs` は既存契約の確認先。新しいhosted制約をここへ広く注入せず、範囲外の変更を避ける。

## System Flows

```mermaid
flowchart TD
    Validated[Semantic success] --> Profile{Hosted}
    Profile -->|No| Legacy[Existing freestanding output]
    Profile -->|Yes| Candidate{Root ordinary main exists}
    Candidate -->|No| Library[Existing library output]
    Candidate -->|Yes| Signature{No parameters and Unit or i32}
    Signature -->|No| Diagnostic[Positioned diagnostics and no C output]
    Signature -->|Yes| NameCheck{Retained fixed names collide in all dialects}
    NameCheck -->|Yes| Diagnostic
    NameCheck -->|No| Guards[Plan target conditional guards and internal names]
    Guards --> Body[Generate one typed body]
    Body --> Startup[Append int main]
    Startup --> Invoke[Call body once]
    Invoke --> Normal{Returned normally}
    Normal -->|No| ExistingFlow[Existing control flow continues]
    Normal -->|Yes| Result[Convert only startup result]
```

非復帰の分岐は追加の実行時検査を表さない。本体が戻らなければ、起動用関数の後続処理も実行されない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1 | Unitのhosted起動署名 | EntryPointPlan、CStartup | Unit plan、`int main(void)` | 有効署名から起動生成 |
| 1.2 | Unit本体とdeferの一回実行、0 | CStartup | void本体呼び出しの後で0 | 正常復帰後だけ変換 |
| 1.3 | i32結果をintへ渡す | CStartup | i32 capture、範囲内cast | i32起動 |
| 1.4 | 範囲外はEXIT_FAILURE | CStartup | 対象Cの上下限 | 本体・deferの正常復帰後 |
| 2.1 | 引数付きrootの診断 | EntryPointPlan | paramsのspan | 起動計画失敗 |
| 2.2 | 解決済み戻り型の診断 | EntryPointPlan | TypeSyntaxのspan | 起動計画失敗 |
| 2.3 | API・CLIのエラー契約 | CompileGateway | 既存failure型・render_in | C出力前で停止 |
| 3.1 | Cytlus呼び出しの型と制御フロー | EntryNames、CStartup | FunctionIdから本体名 | 起動変換を経由しない |
| 3.2 | mainのないlibrary | EntryPointPlan、CompileGateway | None plan | wrapperなし |
| 3.3 | freestanding不変 | EntryPointPlan、EntryNames、CStartup | None plan | 従来経路 |
| 3.4 | module・export・genericの既存規則 | CompileGateway、EntryPointPlan | 既存意味解析が優先 | 意味解析成功後に計画 |
| 4.1 | 保持固定名の標準共通診断と対象C限定失敗 | EntryPointPlan、CStartup、CompileGateway | KeepSet、名前分類、宣言span、条件付き#error | i32起動の名前検査 |
| 4.2 | 内部名の改名と除外範囲 | EntryNames、EntryPointPlan | role付き名前表、None plan | 固定名を除外して参照を統一 |

## Components and Interfaces

| Component | Domain/Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|---|---|---|---|---|---|
| EntryPointPlan | 検証済み境界の後段 | profile固有の起動署名を選ぶ | 1.1, 2.1, 2.2, 3.2, 3.3, 3.4, 4.1, 4.2 | ValidatedProgram、KeepSet P0 | Service |
| CompileGateway | API | 診断とC出力の排他 | 2.3, 3.2, 3.4, 4.1 | SourceMap P0 | Service |
| EntryNames | C名割当 | 通常本体の同一性と衝突回避 | 3.1, 3.3, 4.2 | NameRegistry P0 | Service |
| CStartup | C生成 | 一回呼び出しと起動結果変換 | 1.1, 1.2, 1.3, 1.4, 3.1, 3.3, 4.1 | EntryPointPlan、EntryNames P0 | Service |
| EntryVerification | 検証 | 意味論と差分の独立確認 | 1.1, 1.2, 1.3, 1.4, 2.1, 2.2, 2.3, 3.1, 3.2, 3.3, 3.4, 4.1, 4.2 | 既存runner P1 | Batch |
| UsageContract | 公開文書 | 起動と通常呼び出しの違いを伝える | 1.1, 1.4, 3.1, 3.3, 4.1, 4.2 | 本設計 P1 | 文書 |

### EntryPointPlan

Contracts: Service [x]。

Service契約の概念型を以下に示す。フィールド名は実装時に既存命名へ合わせる。

```rust
enum EntryPointPlan {
    None,
    HostedUnit { function: FunctionId },
    HostedI32 { function: FunctionId, names: LimitsNamePolicy },
}
fn plan_entry_point(
    validated: &ValidatedProgram<'_>,
    profile: TargetProfile,
    keep_set: &KeepSet,
    locate: &dyn Fn(Span) -> String,
) -> Result<EntryPointPlan, Vec<Diagnostic>>;
```

InboundはCompileGatewayとCStartup、OutboundはValidatedProgramの署名・定義と既存KeepSetの読み取りで、いずれもP0。`None` はfreestandingまたはroot通常mainなしを表す。外部宣言 `extern "C" fn main` を候補にしない。意味解析が診断0件になってから、非instance、root、名前main、通常定義のFunctionIdを調べる。generic・export・重複・non-rootはこの前に既存診断で止まる。

hosted候補のparamsが空でなければ、最初の仮引数名から最後の仮引数型の終端までを診断spanにする。戻り型は解決済みのUnitまたは符号付き32ビット整数だけを受理する。ほかの解決済み型は明記した `return_type.span()` を指す。引数と戻り型が両方不正なら2件をsource順に返す。未知型や本体の既存エラーを、新しい署名診断で覆わない。

診断文は `hosted entry function main must have no parameters`、`hosted entry function main must return Unit or i32` の情報を持つ。最終的な文面は実装で固定し、正確なstderr期待値は実装したコンパイラの観測から保存する。

#### i32起動の名前方針

LimitsNamePolicyはHostedI32だけが持ち、Unitには型上も追加しない。`limits.h` の名前分類、保持される固定関数のguard、宣言元の安全な表示情報を持つ。分類は次の2種類とし、標準版の一覧と対応をテストする。

- AllDialects: C99から存在する必須macro名。`CHAR_BIT`、`SCHAR_MIN`、`SCHAR_MAX`、`UCHAR_MAX`、`CHAR_MIN`、`CHAR_MAX`、`MB_LEN_MAX`、`SHRT_MIN`、`SHRT_MAX`、`USHRT_MAX`、`INT_MIN`、`INT_MAX`、`UINT_MAX`、`LONG_MIN`、`LONG_MAX`、`ULONG_MAX`、`LLONG_MIN`、`LLONG_MAX`、`ULLONG_MAX`。
- TargetConditional: C23追加の `BOOL_MAX`、`BOOL_WIDTH`、`CHAR_WIDTH`、`SCHAR_WIDTH`、`UCHAR_WIDTH`、`SHRT_WIDTH`、`USHRT_WIDTH`、`INT_WIDTH`、`UINT_WIDTH`、`LONG_WIDTH`、`ULONG_WIDTH`、`LLONG_WIDTH`、`ULLONG_WIDTH`、`BITINT_MAXWIDTH`、`__STDC_VERSION_LIMITS_H__`。Rust実行ホストのheaderから存在を決めない。

固定名は生成器と同じ集合から選ぶ。exportは `keeps_function(id)` を満たす定義、externは `canonical_function(id) == id && keeps_extern(id)` を満たす宣言だけが対象。externが統合された場合はcanonical宣言の名前と位置を使う。sourceにあるだけの未保持externを診断しない。KeepSet::Allなら実際に描画される未使用root宣言も対象となる。rootの未呼出externは対象、未到達moduleの未保持externは対象外、未呼出でも保持されるmoduleのexportは対象であり、呼び出し件数を代用しない。

AllDialectsと衝突する保持固定名は、その宣言名のspanへ診断を返す。既存の名前検査で既に拒否されるINT_MAX等に二重診断を追加しない。TargetConditionalと衝突する保持固定名はAPIを成功させ、対象Cの `defined(NAME)` でだけ失敗するguardを計画する。固定ABI名を改名しない。

この検査はhosted i32起動だけに適用する。Unit、None計画、freestanding、旧低水準生成器では計画を作らない。内部で改名できる宣言には固定名診断を使わず、EntryNamesへ専用の追加方針を渡す。

### CompileGateway

Contracts: Service [x]。公開インターフェースは次を維持する。

```rust
fn compile<'a>(input: CompileInput<'a>) -> Result<String, CompileFailure<'a>>;
fn compile_with_profile<'a>(
    input: CompileInput<'a>, profile: TargetProfile,
) -> Result<String, CompileFailure<'a>>;
fn compile_program(
    root_path: &str, sources: &dyn ModuleSource, profile: TargetProfile,
) -> Result<String, ProgramFailure>;
```

`compile`、`compile_with_profile`、`compile_program` の引数と戻り型を保つ。単一入力・複数入力とも意味解析と起動計画の失敗で生成を開始しない。既存と同じ条件でKeepSetを先に確定し、起動計画と生成器の両方へ同じ集合を渡す。計画後にKeepSetを差し替えない。compile_programではglobal spanをそのままProgramFailureのSourceMapへ束縛する。単一入力ではCompileFailureのsource_nameを保持する。import付き単一入力APIの既存loader委譲を保つ。

既存の公開 `validated::validate_program` はprofile非依存の意味解析を保証する。`CodeGenerator::new(&ValidatedProgram)`、`CodeGenerator::with_profile(&ValidatedProgram, profile)` と続く `.generate()` は既存の低水準描画APIとして、引数・戻り型・生成形を維持する。これらは起動署名の新しい検証を行わない。既存のconstructorをResultへ変更せず、無効署名へのpanicや条件次第のfallbackを導入しない。

compileの2つの生成到達点には、検査済み計画を受けるcrate-privateの `CodeGenerator::with_entry_plan(&validated, profile, plan)` を追加して用いる。計画は同じvalidatedから同じcompile呼び出し内で作り、外部から構成できない。`None` でもcompile経路で検査を済ませたことを明示し、従来constructorの低水準描画モードとは区別する。CNamesへの追加計画もこの経路だけで渡す。

hosted起動の保証が必要な利用者はcompile系APIを使う。低水準APIの旧出力とcompile系APIの新しい出力を、同じUnit・i32・無効署名の入力で対照する。低水準の既存テストを新しい出力に一律更新しない。

CLIのSourceMap付き描画、stderr、exit 1、stdout空は既存経路を使う。新しいCLI専用検査や別の診断位置計算を作らない。import先の文字数や読み込み順に左右されないroot診断をmulti-source入力で検証する。固定名診断にはroot以外の宣言spanもそのまま用い、対象C guard用の宣言元は同じlocate関数から得る。

### EntryNames

Contracts: Service [x]。

CNamesは既存の全割当を先に完了し、hosted計画がある場合だけ本体名とi32結果local名を追加配賦する。候補名は `cytlus_entry_body` と `cytlus_entry_result`。`NameRegistry::allocate` を使い、sourceに同名の通常関数、extern、export、型、parameter、localがある場合と、有効文字数内で衝突する場合も安全な別名を得る。

既存のroot `main` という割当はC startupの占有として維持し、ほかの既存割当を解放・詰め直ししない。対象FunctionIdの `function_c_name` だけを本体名へ写す。prototype・definition・通常call・再帰callは同じ表を使う。別翻訳単位の同名symbolと衝突しないよう、本体prototypeとdefinitionをともに `static` にする。extern/exportの固定名を起動本体名へ改名しない。

i32起動でのみ、既存割当後の内部識別子をlimits.hの全対応規格の標準名一覧と照合する。衝突する通常関数・型・parameter・local・通常fieldの出力名を、NameRegistryが確保した安全なcytlus_名へ写す。名前のsource位置やFunctionId・StructId等のkeyは変えず、宣言と全参照が同じrole付き表を使う。生成Cの文字列置換は使わない。repr(C)型・fieldやexport/extern等の固定ABI名はこの内部改名の対象外で、既存検査またはEntryPointPlanの固定名契約に従う。

新方針をcreservedの全体classifierやcmacrosの既存判定結果へ足さない。C99でmacroがまだ存在しないC23標準名も、複数dialectで通る同じC出力を得るため内部名だけは安全化できる。既存の非衝突出力名を再割当せず、衝突置換名とstartup用名だけを既存割当の後へ追加する。関数本体の演算、tempの役割、deferと公開ABIを変えない。

freestandingとlibraryでは追加配賦もmapping変更もしない。新しい結果localはwrapper内だけにあり、既存の意味解析用のtemp・deferのreturn localへ割り込まない。

### CStartup

Contracts: Service [x]。

Inboundは検査済みEntryPointPlanとEntryNames、Outboundは既存の関数署名・本文生成、i32専用header・条件付きguard、起動部の描画で、いずれもP0。通常本体は宣言型の `static void body(void)` または `static i32 body(void)` として一度だけ出し、式・文・defer・return capture・plan ledgerは既存の仕組みを使う。

すべての通常関数の定義後に、外部リンケージの `int main(void)` を1個出す。Unitでは `body();` を1回実行してから `return 0;`。i32では `i32 result = body();` を1回実行し、保存した値だけを検査する。resultを再評価せず、bodyの再実行、deferの複製、globalの起動中flag、強制的な `exit` やtrapを追加しない。

範囲検査は次のC契約とする。識別子は配賦済みの名前へ置換する。

```c
int main(void) {
    i32 cytlus_entry_result = cytlus_entry_body();
#if INT_MIN > INT32_MIN
    if (cytlus_entry_result < INT_MIN) { return EXIT_FAILURE; }
#endif
#if INT_MAX < INT32_MAX
    if (cytlus_entry_result > INT_MAX) { return EXIT_FAILURE; }
#endif
    return (int)cytlus_entry_result;
}
```

上下限を別々の前処理条件にする。C99の符号表現やintの幅を仮定せず、比較が必要な側だけを生成Cの処理系に選ばせる。範囲外をcastしてから判定しない。`EXIT_FAILURE` は標準ヘッダの値をそのまま返し、1を埋め込まない。`<stdlib.h>` と `<stdint.h>` は既存hosted preludeを使う。

`<limits.h>` はhosted i32起動のときだけ、既存preludeの後、通常の型・関数宣言の前へ追加する。Unit・library・freestandingには足さない。追加headerのmacroは、内部名の専用改名と保持固定名の検査で処理する。末尾includeや#undefだけで標準の予約規則を回避できるとは扱わない。

TargetConditionalの固定名がある場合は、include後にsource順の `#if defined(NAME)` / `#elif defined(NAME)` を出す。衝突側には宣言名、limits.hとの衝突、元のsource位置を示す `#error` を置く。通常の型・prototype・関数本体・startupは最後の `#else` の中へ置き、成功laneだけで描画されるCとなる。これにより衝突側で固定名のmacro展開による二次エラーを出さない。guardが0件なら条件分岐を足さない。

宣言元を示す `#line` のfilenameと#errorの位置文字列は、公開APIから渡されたsource_nameも含む不信の文字列として直列化する。引用符と逆斜線をC文字列のescapeへ、CR・LF等のcontrol文字を固定長octalへ、各疑問符を `\?` へ変換し、directiveを物理的な1行に保つ。C99 trigraphとbackslash-newlineを発生させない。#errorには元のline・columnも明記する。#lineのC処理系上限を超える位置は安全なsource IDと元のline・columnの表示へ切り替える。衝突分岐でだけ#lineを有効にするので、成功laneの生成Cの位置を誤って書き換えない。

本体からCytlusが `main()` を呼ぶ場合、直接本体を呼ぶ。UnitはUnitとして、i32は65536のような狭いintの範囲外値もi32として戻る。正常に戻らない本体やdeferからwrapperへ制御を戻すための処理を足さない。

## Error Handling

既存の構文・宣言・型・制御フロー診断を先に完了する。新しいCytlus診断は、正常に意味解析できたhosted root署名と、hosted i32起動の保持固定名のAllDialects衝突だけに適用する。TargetConditionalはそのC環境のビルド時にだけ失敗させ、対応しないdialectの利用を先に拒否しない。署名エラーで空のC文字列を成功として返したり、不正署名をlibrary扱いに落としたりしない。

生成Cの範囲外結果はコンパイルエラーやtrapにせず、通常本体から戻った後の `EXIT_FAILURE` とする。OSの終了ステータスの切り詰めは、この変換の正否を判定するoracleに使わない。

## Testing Strategy

### API・診断・境界

- `compile`、importなし/ありの `compile_with_profile`、`compile_program`、CLIの実経路でUnit省略・明記、i32、引数付き、bool・配列・struct等の解決済み不正戻り型を確認する。
- multi-sourceはrootとimport先に異なる改行・長さを持たせ、rootのparams/typeのspan、SourceMapによるファイル名と行・桁、診断件数、exit 1、stdout空を確認する。
- non-root・export・generic・extern mainの既存診断、mainなしのexport library+C側main、freestandingで従来受理される引数・戻り型を確認する。構文・型エラーを持つ既存入力へ余分な署名診断を加えない。
- 本体名候補、結果名候補、mainというlocal・field・import先の型、長い名前、extern/export固定名の衝突を確認する。本体の内部リンケージとfreestandingの従来C名も確認する。

### 名前衝突と対象限定の検証

- 保持されるexport/externのCHAR_BITはCytlusの宣言名spanで失敗し、公開APIのfailure型・CLI exit 1・stdout空を確認する。root以外の固定名と統合externのcanonical位置も検証する。
- LONG_WIDTHの保持固定名はCytlusで受理し、GCC/ClangのC99・C11・C17では29を返し、定義されるC23 headerでは#errorと元の宣言位置で失敗する。標準名一覧のC99共通/C23条件付き分類は公式標準と照合し、テスト実行環境のmacro有無だけで一覧を作らない。
- CHAR_BIT/LONG_WIDTHの通常関数、型、local、parameter、通常fieldは受理し、改名後の宣言と参照、実行値を確認する。非衝突名、repr(C)、export/externの固定ABIを自動改名しないことも確認する。
- rootの未呼出extern CHAR_BITとmoduleの未呼出export CHAR_BITは保持により対象である。同じ固定名が未保持のimport先externにある場合、Unit main、mainなしlibrary、freestanding、旧低水準生成器では新しい起動用診断・guard・改名を適用しない。宣言がsourceに存在することと、実際に描画されることを区別する。
- APIのsource_nameに引用符、逆斜線、CR/LF、C99 trigraphになりうる `??/` 等を含め、生成Cの#line/#errorが1物理行のままであることを確認する。既知のsource line・columnで失敗すること、directive・宣言の注入や隣の行の取り込みがないことを実Cコンパイラで検証する。

### 起動と通常呼び出し

GCC/Clang × C99/C11/C17/C23 × O0/O2で厳密コンパイルする。最低限 `-pedantic-errors -Werror=implicit-function-declaration -Werror=unused-function` を使う。小さい起動値は実行終了値も確認し、Cランタイムへ返す値の完全比較はstartupのC名だけを試験時に変更したC観測hostからint値を読む。

Unitの起動と通常呼び出しでは、分岐の各経路が末尾まで到達し、登録したdeferが実行される順序を確認する。既存の文法で書けない `return;` と、Unit関数からの `return 式;` は公開CLIが拒否することも確かめる。i32では分岐内の早期returnと末尾のreturnを区別し、return式の評価後にdeferが状態を変えても元の値が返ることを独立した値とtraceで確認する。Cytlusの呼び元がUnitをUnitの文脈で使う場合とi32の65536を受け取る場合を含める。本体とdeferの各イベントを1回だけ観測する。

停止・戻らないextern・無限ループ・defer内の非復帰では、従来のmarkerとtimeoutを使う。正常終了の0または失敗値を後付けで観測しないことを確認する。mainの再帰を含む通常callもwrapperを経由しない。

### 対象Cのint幅

`INT32_MIN`、`-32769`、`-32768`、`-32767`、`-1`、`0`、`1`、`32766`、`32767`、`32768`、`INT32_MAX` を独立の整数oracleで判定する。int32 targetとint16 targetのClang実targetで生成Cをコンパイルし、IRで変換結果を確認する。試験用失敗値を73として1の埋め込みを検出する。範囲チェック除去と境界値の誤拒否のnegative controlが失敗することも確認する。

実targetでのIR観測は実機実行と区別する。加えてCytlus生成器が出したwrapperそのものを使う統合検証を行い、手書き試作だけで完了にしない。対象toolchainの標準ヘッダ/sysrootを用意できないlaneは、実生成C全体のビルド・実機実行を未実施として記録する。その場合はClangの実targetが提供するint幅とint32型を別に確認し、独立した最小header shimで必要な型・INT_MIN/MAX・INT32_MIN/MAX・試験用EXIT_FAILUREだけを与え、Cytlus生成器から切り出した起動部を実targetのIRへ落とす。shimは型や期待値を実際の生成Cから導かず、full SDKの代替である範囲を明示する。PC上のモデル試験だけを16bit実targetの検証とは呼ばない。

### 生成Cと既存oracleの移行

設計基点でE2E sourceは124件。hosted snapshot124件すべて一致し、両profile計248回の変換が成功した。hostedの115件に `i32 main(void)`、9件に起動定義がない。本設計は115件のhosted生成形を変える。実装では変更前compilerを保存し、全件のstdout/stderr/exit/hashと、関数・helperごとの差分を保存する。

差分の許容範囲は、対象mainのprototype/definitionのC名・static指定、そのFunctionIdを呼ぶ式、i32起動専用header・条件付きguard、末尾の起動部と4.2の衝突内部名の一貫した写像だけ。4.1の保持固定名入力は要件どおりの失敗も許容する。既存の本体の演算・tempの役割・deferと、非衝突のほかの関数・helper・型の順序と名前は不変。library9件とfreestanding124件は完全一致を求める。旧テストがprofile間の受理・診断・名前の一致を要求する場合は、hosted i32起動の保持固定名衝突または内部名安全化に該当する入力だけを意図した例外として追加検証する。Unit・library・未保持externを巻き込んで期待値を緩めない。snapshotの一括更新だけで受入れず、各差分の分類と目視確認を先に行う。

後継の無名関数featureの別系列 `6dead1c` では、旧固定互換636条件の成功hosted283例中183例にi32 mainがあり、100例に起動定義がないという測定がある。この183例も統合時に生成形が変わりうる。Hの124件とは別母集団であり、過去の承認・hashを遡及変更しない。統合版の新しい比較記録で起動部の差と意味論・診断の不変を検証する。

最後に `pwsh -NoProfile -File tests/run_compact.ps1`、fmt、clippy、変更Rustの `cccc --no-cache --table` とJSONの対象数・parse errorを確認する。各群は直列実行し、完全ログを `target/test-logs/<run-id>/` に残す。

## Integration & Migration Notes

freestanding-profileの1.2・1.4・2.3への例外は、hosted root起動署名、起動生成、Cytlusから対象本体を呼ぶ箇所と、要件4.1・4.2のi32起動に必要な名前衝突だけ。既存の他の宣言規則や停止入口の差を変更しない。配列を返す一般関数の契約は維持し、hosted mainの配列戻りだけはこの要件の2.2で拒否する。

生成Cの従来の `i32 main(void)` という形やCNamesのmain固定assertionは、この新しい設計との食い違いである。承認済みの旧specを編集して辻褄を合わせず、今回の限定差分と再検証の証拠を残す。旧来受理された保持export CHAR_BITはi32起動との組合せだけが新しく拒否される。LONG_WIDTHはC99から拒否する期待値へ変更せず、対象Cのmacro有無で分ける。
