# Requirements Document

本書は2026-11-05の工程進行委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮決定である。flag名・handler名・出力形式は利用者の正式承認を受けておらず、human_reviewed=falseのまま次工程へ進む。

## Project Description (Input)
組み込み向けのCプロジェクトの保守者は、標準Cライブラリのない環境（freestanding実装）でCytlusの生成Cを使いたい。現行の生成Cは常に`<stdio.h>`と`<stdlib.h>`をincludeし、停止の入口が`abort()`を呼ぶため、freestanding実装ではbuildできない。`cytlusc --freestanding <source>`で、freestanding実装だけで受理されるCを出力し、停止時は利用者が定義する関数を呼ぶようにする。詳細は[brief](brief.md)を参照。

## Introduction

`cytlusc`に`--freestanding`を指定すると、生成Cはfreestanding実装が提供するheaderだけをincludeし、標準libraryの関数を呼ばない。Cytlusの検査（整数のオーバーフロー、ゼロ除算、範囲外のshift量・変換・添字等）に失敗したときは、利用者が定義する`cytlus_trap_handler`を呼び、その後は戻らずに停止し続ける。指定しない場合の出力は従来と同じである。

## Boundary Context

- 対象: CLIの`--freestanding`、freestanding出力のheader・handlerの宣言・停止の入口、handler名と利用者の宣言の衝突回避、全既存入力のfreestanding出力の検査、handlerの実行検証、利用手順。
- 対象外: debug/releaseのビルドprofile、恒常的なC99検証lane、module/import・到達可能性、hosted出力からの未使用の`<stdio.h>`の削除、handlerのheader生成、freestanding向けのlibrary、`main`の有無やstartupの扱い。
- 隣接契約: 停止の入口を1つに集める既存の規則（整数算術・shift・変換・添字・浮動小数のゼロ除算が同じ入口から停止する）、評価順序、名前安全化、extern/export/repr(C)の固定名を維持する。予約名の集合と診断はprofileによって変えない。
- 利用者の前提: `cytlus_trap_handler`をCで`void cytlus_trap_handler(void)`として（`[[noreturn]]`・`_Noreturn`を付けずに）定義してlinkし、そこで停止・reset・記録などの処置を行う。handlerはCytlusからは宣言・定義・呼び出しできない。handlerから生成Cの関数を再び呼ぶことは利用者の責任とする。handlerが戻った場合も、Cytlusは検査に失敗した処理の後続を実行しないが、そのときの停止のしかた（無限loop）は利用者の環境の電力・watchdog等に影響しうる。compilerが生成するobject上の補助関数（構造体のコピーに使う`memcpy`等、64bit除算などの`libgcc`・`compiler-rt`の関数）は利用者のtoolchainが提供する。

## Requirements

### Requirement 1: freestandingの指定

**Objective:** As a 組み込み開発者, I want CLIでfreestanding向けの出力を選ぶこと, so that 同じCytlusのソースから標準libraryのない環境向けのCを得られる。

#### Acceptance Criteria
1. When `cytlusc --freestanding <source>`を実行する, the Cytlus compiler shall そのソースをfreestanding向けの出力でcompileする。
2. When `--freestanding`を含まずに`cytlusc <source> ...`を実行する, the Cytlus compiler shall 従来と同じ受理・診断・C出力と、第2引数以降を無視する従来の引数の扱いを維持する。ただし`cytlus_trap_handler`という名前の宣言は要件4に従う。
3. If `--freestanding`の後にsourceがない、`--freestanding <source>`の後に余分な引数がある、または`--freestanding`が第1引数以外の位置にある（繰り返しを含む）, the Cytlus compiler shall 使い方を示すmessageを出し、Cを出力せず、非0で終了する。
4. When freestanding向けにcompileする, the Cytlus compiler shall hosted向けと同じ受理・診断（内容・位置・件数）を返す。

### Requirement 2: freestanding出力

**Objective:** As a 組み込み開発者, I want freestanding実装だけで受理される生成Cを得ること, so that 標準libraryのないtoolchainでbuildできる。

#### Acceptance Criteria
1. When freestanding向けに出力する, the generated C shall C99・C11・C17・C23のいずれでもfreestanding実装が提供するheaderのうち`<stdint.h>`と`<stdbool.h>`だけをincludeする。
2. When freestanding向けに出力する, the generated C shall 標準libraryの関数を呼ばず、未宣言の関数を呼ばない。
3. When freestanding向けに出力する, the generated C shall 型の別名・struct・関数・評価順序・検査をhosted向けと同じ形で出力し、違いはheader・handlerの宣言・停止の入口の本体だけにする。
4. When hosted向けにcompileできる既存の全入力をfreestanding向けに出力する, the generated C shall gcc・clangの`-ffreestanding -fno-builtin -pedantic-errors`と未宣言関数をerrorにする設定で、C99・C11・C17・C23のすべてで構文・型の検査を通る。

### Requirement 3: 停止のhandler

**Objective:** As a 組み込み開発者, I want 検査の失敗時に自分の処理を呼ばせること, so that reset・記録・debugger停止など環境に合った停止ができる。

#### Acceptance Criteria
1. When freestanding向けの生成Cで検査に失敗する, the generated C shall 検査が失敗するたびに、失敗した処理の後続より前に、利用者が定義する`void cytlus_trap_handler(void)`を1回呼ぶ。
2. If `cytlus_trap_handler`が戻る, the generated C shall 検査に失敗した処理の後続（演算の結果の使用、後続の文、呼び出し元への復帰）を実行せず、そこで停止し続ける。
3. The generated C shall freestanding向けでも停止の入口を1つにし、整数算術・shift・変換・添字・浮動小数のゼロ除算など既存の停止規則のすべてが同じ入口を通るようにする。
4. When freestanding向けの生成Cが検査に失敗しない, the generated C shall `cytlus_trap_handler`を呼ばない。
5. When 生成Cに停止の入口が要らない（検査を含まない）, the generated C shall hosted向けと同じく停止の入口とhandlerの宣言を出力しない。

### Requirement 4: 名前の安全性

**Objective:** As a Cytlus開発者, I want handler名と自分の宣言が衝突しないこと, so that freestanding向けにしても既存のソースが壊れない。

#### Acceptance Criteria
1. When 利用者の関数・struct・その他のファイルスコープの宣言が`cytlus_trap_handler`という名前を持つ, the Cytlus compiler shall hosted・freestandingの両方でその宣言を生成C上で別の名前へ改名し、handlerと衝突させない。
2. If `extern "C" fn`・`#[export]`関数・`#[repr(C)]` structが`cytlus_trap_handler`という名前を持つ, the Cytlus compiler shall 既存の固定名の規則（改名対象の名前の拒否）に従って名前の位置に診断を出し、Cを出力しない。
3. The Cytlus compiler shall 予約名の集合と既存の診断をprofileによって変えない。

### Requirement 5: 利用手順

**Objective:** As a 組み込み開発者, I want freestanding出力の使い方を知ること, so that 自分のtoolchainへ組み込める。

#### Acceptance Criteria
1. When freestanding出力の使い方を説明する, the project documentation shall `--freestanding`の指定、生成Cのheader、handlerの定義例、`-ffreestanding`でのcompile commandを示す。
2. When 利用前提を説明する, the project documentation shall handlerをCで`[[noreturn]]`・`_Noreturn`なしに定義することと停止の処置が利用者の責任であること、handlerをCytlusから宣言・定義できないこと、handlerが戻った場合は無限loopで停止し続けること、handlerから生成Cを再び呼ぶ場合の扱い、compilerが生成する補助関数（`memcpy`・`libgcc`等）が利用者のtoolchainから提供されること（2.2はCソース上の保証であること）、`main`やstartupの扱いが利用者のtoolchainに従うことを明記する。
3. When 対象範囲を説明する, the project documentation shall debug/releaseのビルドprofile、freestanding向けのlibrary、handlerのheader生成を提供する機能として説明しない。
4. When 名前の規則を説明する, the project documentation shall freestanding向けでも`<stdio.h>`・`<stdlib.h>`由来の予約名（`EOF`、`abort`等）の拒否・改名が変わらないことを示す。

### Requirement 6: 検証

**Objective:** As a Cytlus開発者, I want freestanding出力を実際のcompilerで確かめること, so that headerを外すだけの対応で終わらない。

#### Acceptance Criteria
1. When freestanding出力の構文を検証する, the project validation shall `tests/e2e/cases`の全入力のfreestanding出力を、gcc/clang×C99/C11/C17/C23の8構成で2.4の設定によりcompileし、include行が`<stdint.h>`と`<stdbool.h>`だけであることと、検査を含まない入力のfreestanding出力に停止の入口とhandlerの宣言がないことを確認する。
2. When handlerの呼び出しを検証する, the project validation shall gcc/clang×C99/C11/C17/C23×O0/O2の16構成で、`main`を持つCytlusのfreestanding出力と、handlerだけを定義するhosted環境のCを別translation unitとしてlinkして実行し、検査の失敗でhandlerが1回呼ばれること、失敗しない入力ではhandlerが呼ばれないこと、検査の失敗より前の副作用（handlerの呼び出し前に外部Cへ記録された値）がhosted出力の実行と一致することを確認する。
3. When handlerが戻る場合を検証する, the project validation shall 16構成で、戻るhandlerを持つ実行がtimeoutまで終了せず、検査に失敗した処理の後続に到達しないことと、検査に失敗しない対照が正常に終了することを確認する。
4. When 名前と互換性を検証する, the project validation shall `cytlus_trap_handler`という名前の通常宣言の改名、固定名での拒否、hosted出力の既存snapshotの不変（`cytlus_trap_handler`を使う入力を除く）、`--freestanding`を含まないCLIの不変、1.3の各引数の誤りの拒否、hosted・freestandingで同じ入力の受理と診断（内容・位置・件数）が一致することを確認する。
5. When featureの検証を完了として記録する, the project validation shall 既存の標準検証を成功させ、対象revision・compiler version・完全command・stdout/stderr・終了コードと各構成の結果を保存する。
