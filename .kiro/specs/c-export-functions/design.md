# Design Document

## Overview

C側のアプリケーションからCyan関数を呼ぶため、通常の関数定義に`#[export]`を付けてscalar ABIと固定symbolを検証する。既存の通常関数出力は別translation unitからlinkできるため、その生成経路を使う。属性なしの関数を隠す機能は加えない。

### Goals

8固定幅整数・boolの値渡し、Unit戻り値、ゼロ引数の互換prototypeと固定名を提供する。Cからの呼出しでも、通常のCyan本体・呼出し・評価順序・停止の契約を保つ。

### Non-Goals

公開main、repr(C)、pointer・参照・str・aggregate・floatの公開ABI、variadic、外部変数、alias、生成header、DLL属性、visibility/module/reachability、library CLI、C側の安全性の証明は扱わない。

## Boundary Commitments

### This Spec Owns

- 通常関数へ付ける`#[export]`の構文・位置・重複・回復と、属性位置を持つAST。
- 公開signature・公開main・固定symbolの検証、既存の外部名と併用した31文字の名前安全化。
- 別TUのC mainから未改変の生成Cを呼ぶfixture、利用文書、全16構成の実行証拠。

### Out of Boundary

通常関数の意味論、既存の予約名集合、未指定関数のlinkage、CLI引数、評価計画の契約は変更しない。C callerの互換prototype、同じtarget ABI、Cの未定義動作の回避、Cyan本体が必要とするFP環境等は利用側が満たす。

### Allowed Dependencies

Token/Span/TypeSyntax、通常関数AST、既存のparser回復、global宣言索引・signatureと型検査、creservedの分類、CNames/NameRegistry、ValidatedProgram、既存のC描画とE2E sidecarを使う。新crate・汎用属性framework・別call lookupは追加しない。

### Revalidation Triggers

公開型や属性対象の拡大、main/別名/visibilityの追加、予約名集合や有意長の変更、call/評価計画の変更時は、extern・Ctarget名前安全化・評価順序・互換prototype・利用例を再検証する。

## Architecture

### Existing Architecture Analysis

ParserがProgramを作り、semanticがglobal signatureと本体を検証し、ValidatedProgramだけをcodegenへ渡す。CNamesはsource名と導入名を管理する。通常関数のprototype・body出力はすでに外部linkageを持ち、ゼロ引数には`void`を出す。externのscalar型・固定名の検証を同じ規則として再利用する。

### Architecture Pattern & Boundary Map

```mermaid
flowchart LR
    Lexer --> Parser
    Parser --> Program
    Program --> Semantic
    Semantic --> ValidatedProgram
    ValidatedProgram --> CNames
    ValidatedProgram --> CodeGenerator
    CNames --> CodeGenerator
    CodeGenerator --> GeneratedC
    GeneratedC --> CCompiler
    CCaller --> CCompiler
```

依存はToken/AST → Parser → semantic/ValidatedProgram → CNames/codegenの既存方向を保つ。属性の有無による分岐は構文と公開契約の検査に置く。本体の型検査、callの値capture、短絡、loop、再帰localのloweringへexport専用経路を加えない。

### Technology Stack

| Layer | Choice | Role | Notes |
|---|---|---|---|
| Compiler | 既存Rust 2024と標準library | 属性・公開契約の検証 | 依存追加なし |
| Target | 標準C99以降 | 固定幅整数・bool・void関数 | gcc/clang、C99/C11/C17/C23、O0/O2 |
| Validation | 既存Rust test、PowerShell runner、CapturedCommand | 診断・生成C・別TUの実行 | 標準14段を維持 |

## File Structure Plan

| Component | Modified / new files | Responsibility |
|---|---|---|
| ExportSyntax | `src/token.rs`, `src/lexer.rs`, `src/ast.rs`, `src/parser.rs` | `#` tokenと関数属性の解析・回復・位置保持 |
| ExportContract | `src/semantic.rs` | 既存signature検証へ公開型・main・名前の制約を統合 |
| FixedNames | `src/cnames.rs`、必要な既存定数だけ`src/creserved.rs` | import/exportの固定名を占有し導入名を安全化 |
| FunctionEmission | `src/codegen.rs` | 既存のsignature/body描画を再利用。変更は必要な接続だけ |
| ContractTests | 新規`tests/c_export_functions.rs`、`tests/diagnostics.rs`、必要な既存Rust test | 受理・拒否・位置・回復・名前・C同一性 |
| LinkExecution | 新規`tests/e2e/cases/export_*.cyan`と同名`.c`、新規対応`tests/snapshot/expected/*.c` | C mainから別TUの未改変生成物を呼ぶ |
| LinkExecution | 新規`tests/c_export/nonreturn.cyan`, `tests/c_export/nonreturn.c`, `tests/c_export/run_nonreturn.ps1` | 通常E2E corpus外の非復帰probeと有限復帰する対照 |
| UsageAndEvidence | `docs/LANGUAGE_SPEC.md`, `README.md`, `README.ja.md`, 関連steering、本specの検証記録 | 全型のprototype・信頼境界・進捗・証拠 |

既存ASTの構築箇所も新しい属性fieldを初期化する。通常E2Eは既存の同名C sidecar機能を使い、fixtureへ任意のcommand/flag指定を追加しない。非復帰だけは通常E2Eのtimeout失敗と区別する専用の補助probeを置く。codegenが属性を参照する必要がなければ、そのファイルは変更しない。

## Components and Interfaces

| Component | Intent | Requirements | Dependencies | Contracts |
|---|---|---|---|---|
| ExportSyntax | 属性の対象と位置を確定 | 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8 | Token/AST P0 | Service |
| ExportContract | 公開可能なsignatureと固定名を保証 | 1.9, 2.1, 2.2, 2.3, 2.4, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3 | 既存semantic・creserved P0 | Service |
| FixedNames | 固定名を保ち導入名との衝突を防止 | 3.7, 4.6 | CNames/NameRegistry P0 | State |
| FunctionEmission | 既存の型・本体・linkageを維持 | 2.5, 2.6, 4.4, 4.5, 4.6, 4.7, 5.1, 5.2 | ValidatedProgram P0 | Service |
| LinkExecution | 互換C callerによる実生成物の観測 | 6.1, 6.2, 6.3, 6.4, 6.5 | E2E sidecar・CapturedCommand P0 | Batch |
| UsageAndEvidence | 利用手順と信頼境界を公開 | 5.3, 5.4, 5.5, 5.6, 6.5 | 完全実行ログ P0 | Batch |

### ExportSyntax

Service契約。Lexerは`#`を位置付きtokenとして渡す。`export`はkeywordへ追加せず、属性名の位置で`Ident`の字面を照合する。

通常のFunctionDefに`export: Option<Span>`を追加する。Someは正しい引数なし属性が直前に1つ付いた通常関数だけを表す。Spanは`#`開始の属性位置を保持し、name tokenと各TypeSyntaxは従来の位置を保つ。属性なしの構築箇所はNoneとする。別の関数種別・dummy bodyを作らない。

Parserのトップレベルで`#[export]`と通常`fn`の組を読む。未知名は属性名、重複は2つ目の`#`、対象外は属性開始、不足区切りや引数/値は不正tokenへ診断する。対象外のnested位置では既存の構文診断経路で属性位置を指す。`#[export] extern`を通常fnへ変換しない。

診断後は既存の同期処理を使い、後続の独立したfn/extern/structを失わない。同期境界にはトップレベル属性開始も含め、壊れた属性の中身を次の宣言へ結び付けない。未閉鎖の本体を扱うparse_blockでも次の属性付きトップレベル関数を失わず、tokens_readによる前進保証を保つ。解析エラーが1件でもあればcompile APIはCを返さない。

### ExportContract

Service契約。通常関数は既存のglobal登録・型解決・本体検査を通り、FunctionIdと関数列の既存の順序を保つ。公開属性がある関数にだけ、externと同じscalar/Unit-returnの型検査と固定名規則、およびmain除外を加える。mut・variadicは既存の仮引数の構文解析・意味検査による拒否を維持する。公開型の拒否は該当TypeSyntax、main/固定名の拒否は関数名tokenのSpanを使う。

公開名はASCII英字開始の英数字/underscoreで31文字以内、既存`classify_rejected`またはファイルスコープ`is_remapped`に該当しない名前だけ受理する。予約名集合は広げない。Cyan宣言名の重複は既存の共通namespaceで拒否する。

import/exportはどちらも固定symbolとして扱う。固定名と、字面を保持する通常関数名の先頭31文字を全宣言の収集後に比較し、宣言順に依存させない。一方が31文字未満ならその完全名を比較する。公開名に対する衝突は公開関数名で診断し、通常名を改名して救済しない。固定名同士の同名は共通namespaceの重複として拒否する。

共有化は既存の名前・型検査の同じ処理に限る。署名の別索引、export専用type_call、汎用ABI serviceは作らない。正常時だけ既存ValidatedProgramを返し、公開ABIの制限を関数内のlocal型へ適用しない。

### FixedNames

State契約。CNamesの「固定外部名がある」の条件をexternまたはexportへ広げる。この場合だけ導入名/改名結果の上限を既存の外部識別子31文字へ切り替え、sourceの完全名と有意prefixを占有集合へ加える。公開関数名そのものは改名entryを作らず、元の字面を使う。

通常関数名を切り詰めず、生成するhelper/temp/改名結果だけを31文字の範囲内で割り当てる。接尾辞も31文字内に収め、異なる候補が32文字目以降だけで変わる探索を避ける。属性もexternもない入力は従来の63文字上限・割当て順序を保つ。

### FunctionEmission

Service契約。既存の型確定済みsignature描画をそのまま使い、8整数をintN_t/uintN_tに対応する既存typedef、boolをbool、Unitをvoidへ写す。ゼロ引数は`void`。prototypeと定義は同じCNamesを使い、公開関数をstatic化しない。未指定関数も一律static化・削除しない。

通常の本体生成を使うため、mainなしのProgramから関数定義だけを出力できる。C callerが存在しなくてもcompile成功する。互換prototypeの検証はCのcompile/link/runで行い、CLIにcaller探索やlinker操作を加えない。

### LinkExecution

Batch契約。`export_*.cyan`にはCyan mainを置かず、同名C sidecarに実際のC mainと互換prototypeを置く。既存runnerが両sourceを別引数でbuildし、未改変の生成Cを使って終了値を観測する。C側のcounter/oracleで値・順序・短絡・呼出し回数を検証する。

停止fixtureはchecked trapと外部Cのexitを区別し、後続到達を失敗する対照値/markerで観測する。

非復帰は`tests/c_export/nonreturn.cyan`の公開関数が外部Cの非復帰関数を呼び、同ディレクトリの`nonreturn.c`がC main・外部C実装・観測markerを持つ。`pwsh -NoProfile -File tests/c_export/run_nonreturn.ps1`が既存CapturedCommandを使い、全16構成で未改変の生成Cとsidecarを別TUとしてbuild/runする。sidecarだけの定義を有限復帰へ切り替えた対照も同じ16構成で実行する。

原本は期限終了・呼出し前と外部C入口のmarker出力・後続marker不在を全て要求する。対照は正常終了と後続marker到達を要求し、起動が遅く入口未到達のtimeoutを成功にしない。Cyan入力、sidecar、生成C、binary、完全commandと両streamを`target/test-logs/c-export-nonreturn/<run-id>/`へ保存する。補助probeは`tests/e2e/cases`外なので通常E2Eの選択とtimeout失敗の条件を変えない。

### UsageAndEvidence

利用文書では8整数それぞれ、bool、明示/省略Unit、ゼロ引数の互換prototypeとCyan例を示す。同じtarget ABI、Cの未定義動作の回避、必要なFP環境等はC側の責任とする。未使用の通常関数内のextern参照もlink依存になり得る既存制約を引き継ぐ。

生成header・DLL visibility・未指定関数の非公開保証は示さない。完全command、stdout/stderr、終了値、入力/生成C/sidecar/binary hash、compiler version、対象revisionまたはdiffを保存し、検証記録から参照する。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|---|---|---|---|---|
| 1.1, 1.2, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8 | 属性・位置・回復・通常識別子 | ExportSyntax | FunctionDef/Span | parse→compile診断 |
| 1.9, 2.1, 2.2, 2.3, 2.4 | 公開mainとsignature | ExportContract | 既存signature | validate→診断またはValidatedProgram |
| 2.5, 2.6 | ABI型・ゼロ引数 | FunctionEmission | 共通C signature | generate→C caller |
| 3.1, 3.2, 3.3, 3.4, 3.5, 3.6 | 固定名・重複・有意長 | ExportContract | 共通namespace/既存名前分類 | 全宣言の収集→検証 |
| 3.7 | 導入名の衝突回避 | FixedNames | 既存registry | reserve→allocate |
| 4.1, 4.2, 4.3 | 本体・Cyan call・再帰 | ExportContract | 通常関数の検査 | 既存経路 |
| 4.4, 4.5, 4.6, 4.7 | EO・停止・互換性・linkage | FunctionEmission, FixedNames | 既存評価計画 | 本体出力→実行 |
| 5.1, 5.2 | mainなし・callerなしの生成 | FunctionEmission | compile API/通常CLI | source→C |
| 5.3, 5.4, 5.5, 5.6 | C組込みと信頼境界 | UsageAndEvidence | 利用文書 | Cyan→C→別TU build/link/run |
| 6.1, 6.2, 6.3, 6.4, 6.5 | 全16構成・負例・回帰と証拠 | ContractTests, LinkExecution, UsageAndEvidence | 既存test entry | 標準14段とfeature検証 |

## Data Models

変更はFunctionDefの属性Spanだけで、永続データはない。既存params/return_type/bodyの意味は保つ。公開指定は通常関数にのみ存在し、extern宣言や他のAST節点へ汎用属性列を付けない。公開signatureが検証されるまではC出力へ進まない。

## Error Handling

構文・型・名前の不正は既存の位置付きDiagnosticとsort/集約の規則へ渡す。未知属性は属性名、重複・対象外属性は属性開始、型は型注釈、公開main・名前衝突は関数名を指す。`#`が新しいtokenになるため、既存の複数未知文字testは`@`と`$`等の引き続き未知の文字で2件を要求し、検査を弱めない。bare `#`と壊れた属性は新しい構文診断の位置・回復testへ分ける。Cコンパイラ/linkerのエラー、実行中のtrap/exit/timeoutはrunnerの既存区別と完全ログを保ち、成功へ変換しない。

## Testing Strategy

- **構文と診断（1.1–1.9, 2.3, 2.4, 6.3）**: 最初のexport受理testを現行compilerで実行してREDを保存する。属性欠落/引数/値/未知名/重複/全対象外位置、公開main、型、mut/variadicについてSpan・後続宣言・C不出力をRust testで確認する。属性外の識別子exportも固定する。
- **名前と通常意味論（2.1–2.6, 3.1–3.7, 4.1–4.7, 6.4）**: 全scalar signature、通常の型エラー・shadowing、前方/直接/相互再帰、非ABI型のlocal利用を確認する。31/32文字、短いprefix、宣言順を逆にしたextern/通常名との衝突、helper/改名結果の回避、属性なしの既存C出力を検査する。
- **実生成物（5.1, 5.2, 6.1, 6.2）**: C mainから全8整数の端値、bool、Unit明示/省略、ゼロ引数、C→公開Cyan→通常Cyan/外部C、Cyan内前方/再帰/相互再帰、順序/短絡/loop/停止を観測する。非復帰はtimeoutと有限復帰の対照を保存する。
- **利用文書（5.3–5.6）**: 文書のCyan・C mainを実際に生成・build/link/runする。全型のprototype、FP環境を含む信頼境界、未使用関数のlink依存、非公開保証等の対象外を照合する。
- **最終回帰（6.5）**: 標準`tests/run_compact.ps1`の14段、export fixtureの全16構成、既存評価順序の全16構成、fmt/clippy、変更Rustファイルのccccを行う。全suiteは1担当が直列実行し、同一sourceの証拠をレビューで再利用する。ccccの対応外/解析失敗/対象ゼロは未計測と記録する。

## Security Considerations

外部translation unitのprototype不一致、ABI差、C側のメモリ不正、FP環境の変更はCyanだけで検出できない。公開属性は安全なforeign interfaceの証明を表さず、利用条件を文書化する。コンパイラ本体やrunnerに任意のfixture command実行口は増やさない。
