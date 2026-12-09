# Linux での浮動小数点の target 認定

## Project Description (Input)
Cytlusのプロジェクト（release認定の担当者）は、浮動小数点のtarget認定（`c-target-fidelity` の `float`・`float-release` 段）をLinux x86_64で通せない。v0.1.0の条件に含めると2026-12-05に決めている（roadmap.mdのv0.1リリース計画「並行する作業」）。

現状、`tests/float/run_float.ps1` は通常16構成と独立校正2件の数値観測をすべて成功させた後、Cランタイムの識別で停止する。識別はWindows PEのimport table（`objdump -p`）にしか対応しておらず、Windows以外では `C runtime identification currently observed only on Windows PE; other hosts unverified` を投げて全recordを `unverified` にする。受け入れ判定 `tests/float/FloatRelease.psm1` もhost OSがWindows・X64・LLP64であることとCRTのDLL名を必須にしており、記録内のpathも `.exe` を前提にしている。2026-11-04のLinux実測では、標準検証の当時の14段のうち `float`・`float-release` の2段が失敗した。Ubuntu CIはこの2段を実行していない。

ELFの動的依存（`libc.so.6`）とglibcの版でCランタイムを識別し、LP64のデータモデルを受理して、WSL2 UbuntuでLinux x86_64の完全候補（16構成と校正2件）を作り、認定できるようにする。Ubuntu CIに `float`・`float-release` の2段を加える。Windowsの既存認定の条件と意味は変えない。

## 背景

`c-target-fidelity` は、浮動小数点の意味を保証するtarget構成を、C処理系・C言語版・コンパイル設定・実行環境の組み合わせとして定め、OSを限定していない。しかし現行の認定ランナーとRelease受入は、実行環境の識別をWindows x64に限って実装している。2026-12-06にWSL2 Ubuntu 26.04で `gcc`・C11・`-O2` の1構成を実行したところ、数値の観測は通常構成の492件、校正の362件がすべて成功した。それでもCランタイムを識別できず、CPU名も取得できないため、両recordとも `unverified` になった。

2026-12-06に利用者が次の範囲を決めた。対象はx86_64のglibc環境に限る。認定記録のrepository掲載はこの仕様に含めず、v0.1.0のrelease作業でWindowsとLinuxの記録をまとめて扱う。CIでは、pull requestごとに既存の検証とは別のチェックとして実行する。

## 用語

- **対象Linux構成**: 数値検証の実行fileがglibcへ動的にリンクする、Linux x86_64のtarget構成。WSL2上のLinuxを含む。
- **候補**: 認定ランナーの1回の実行で作る、通常16構成の記録と、それらが参照する校正2件の記録の組。
- **Linuxの必須観測**: 対象Linux構成の記録に必要な次の観測。distribution名と版、kernelの版、CPUの型名、processとOSのarchitecture（いずれもx86_64）、データモデル（`int` 4バイト、`long` 8バイト、pointer 8バイト、`CHAR_BIT` 8のLP64）、数値検証の実行fileが動的に依存するCランタイムのlibrary名、その実行fileが実行時に使ったglibcの版。

## Boundary Context

- **In scope**:
  - 対象Linux構成での候補の作成（gcc・clang × C99・C11・C17・C23 × `-O0`・`-O2` の通常16構成と、compilerごとの独立校正の計2件）
  - 候補の記録への、Linuxの必須観測の記録と、構成の識別への反映
  - Release受入での、対象Linux構成の記録の受理と拒否
  - Linuxの標準検証で `float`・`float-release` の2段が成功すること
  - Ubuntu CIでの2段の実行
  - 認定手順の文書のLinux対応
- **Out of scope**:
  - 認定記録の `tests/float/qualification/` への掲載と、対応一覧の公開（v0.1.0のrelease作業で扱う）
  - x86_64・glibc以外のLinux（AArch64、musl、32ビット環境など）、glibcへ静的にリンクする構成、macOSなどほかのOS
  - 浮動小数点の意味、固定oracle、観測ケース、校正の合格条件の追加・変更
  - Cytlusコンパイラ本体と生成Cの変更
  - WSL2と通常のLinuxを別の認定区分にすること（記録上のkernelの版で区別できればよい）
- **Adjacent expectations**:
  - `c-target-fidelity` Requirement 1の記録・認定条件（1.3、1.4、1.6、1.8）と、その設計が定める通常構成の検査、FMA校正の実行条件・合格条件・候補との関連付けを、対象Linux構成にもそのまま適用する
  - 候補の状態は認定ランナーが決め、掲載とreleaseの判断はmaintainerが行う、という `c-target-fidelity` の責務分担を保つ
  - Windows x64の記録に対する必須観測と判定は変えない

## Requirements

### Requirement 1: Linuxの実行環境を記録する

**Objective:** As a release認定の担当者, I want 対象Linux構成の記録から実行環境とCランタイムを特定できること, so that 認定した構成を後から再現・照合できる

#### Acceptance Criteria

1. When 対象Linux構成で候補を作るとき, the 認定ランナー shall 各記録に、Linuxの必須観測のすべてを、観測の原本とともに記録する
2. The 認定ランナー shall glibcの版として、候補の数値検証で実際に実行した実行fileが実行時に使った版を記録し、hostにinstallされているlibraryの版を調べただけの値を記録しない
3. If Linuxの必須観測のいずれかを観測できないとき, then the 認定ランナー shall その記録を `unverified` とし、欠けた観測を理由に示す
4. If 数値検証の実行fileがglibcへ動的にリンクしていないとき, then the 認定ランナー shall その記録を `unverified` とし、対象外のCランタイムであることを理由に示す
5. While WSL2上で候補を作るとき, the 認定ランナー shall 通常のLinuxと同じ条件で検証し、WSL2であることを判別できるkernelの版を記録に残す
6. When 2つの記録で、ほかの構成要素が同じでCランタイムのlibrary名またはglibcの版が異なるとき, the 認定ランナー shall 両者を別の構成として識別する

### Requirement 2: Linuxで完全な候補を作る

**Objective:** As a release認定の担当者, I want 対象Linux構成で16構成と校正2件の完全な候補を作れること, so that Windowsと同じ基準でLinuxの構成を認定できる

#### Acceptance Criteria

1. When 対象Linux構成で候補の作成を実行したとき, the 認定ランナー shall 通常16構成にWindowsと同じ検査（既存の固定oracleによる数値検査、停止、literal、括弧、Unit、形式・ABIの観測、保存する証拠）を行い、校正2件に `c-target-fidelity` の設計が定める校正の合格条件を適用する
2. When 通常構成の記録で全検査が成功し、対応する校正記録が合格していて、両者の関連付けが一致したとき, the 認定ランナー shall その通常構成の記録を `qualified` とする
3. The 認定ランナー shall Windows以外のOSで実行したことだけを理由に、対象Linux構成の記録を `unverified` にしない
4. If 通常構成の検査のいずれかが失敗するか欠けたとき, then the 認定ランナー shall `c-target-fidelity` Requirement 1.4に従って記録を `unverified` または `nonconforming` とし、失敗した検査を理由に示す
5. If 対応する校正記録が欠けるか、校正の合格条件を満たさないか、関連付けが一致しないとき, then the 認定ランナー shall その通常構成の記録を `qualified` にせず、候補全体を完全な候補として扱わない
6. When 通常16構成と校正2件のすべてが `qualified` になったとき, the 認定ランナー shall 候補全体を `qualified` として報告する

### Requirement 3: Release受入でLinuxの記録を受理する

**Objective:** As a release認定の担当者, I want 対象Linux構成の完全な候補をRelease受入に通せること, so that v0.1.0の認定にLinuxの構成を含められる

#### Acceptance Criteria

1. When 対象Linux構成の完全な候補をRelease受入へ渡したとき, the Release受入 shall Windowsの記録と同じ検査と証拠の照合を行い、すべて成功すれば受け入れる
2. If 対象Linux構成の記録で、Linuxの必須観測のいずれかが欠けるか、記録の値が観測の原本と一致しないとき, then the Release受入 shall その記録を受け入れず、欠けた観測または一致しない観測を理由に報告する
3. The Release受入 shall 構成の識別を記録の内容から計算し直し、Linuxの必須観測が異なる記録を別の構成として、同じ記録の重複を同じ構成の重複として扱う
4. If 1つの候補の中に、記録上の実行環境のOSが異なる通常構成の記録または校正記録が含まれるとき, then the Release受入 shall その候補を受け入れず、OSの混在を理由に報告する
5. If 記録上の実行環境がWindows x64でも対象Linux構成でもないとき, then the Release受入 shall その記録を受け入れず、対象外の実行環境であることを理由に報告する

### Requirement 4: Windowsの既存認定を保つ

**Objective:** As a release認定の担当者, I want Linux対応の後もWindowsの認定条件が変わらないこと, so that 既存のWindowsの認定結果の意味を保てる

#### Acceptance Criteria

1. The 認定ランナー shall Windows x64の記録に、既存と同じ必須観測（LLP64のデータモデル、実際に実行した数値検証の実行fileが取り込むCRT）を要求する
2. The Release受入 shall Windows x64の記録に対する既存の受入条件を緩めない
3. When 同じWindows x64環境とC compilerでLinux対応の前と後の版のそれぞれで候補を作ったとき, the 認定ランナー and Release受入 shall 通常16構成と校正2件の各状態、Release受入の成否と終了コードで同じ結果を出す
4. When Linux対応後にWindows x64でRelease受入の拒否例（CRTやABIの観測の欠落、校正の不一致、15構成しかない候補、構成の重複）を実行したとき, the Release受入 shall Linux対応前と同じ理由でそれぞれを拒否する

### Requirement 5: 標準検証とCIで実行する

**Objective:** As a コンパイラ開発者, I want Linuxでも浮動小数点の認定段が標準検証とCIで回ること, so that Linuxでの退行をpull requestの時点で検出できる

#### Acceptance Criteria

1. When 対象Linux構成で標準検証を実行したとき, the 標準検証 shall `float`・`float-release` の2段を実行し、`float-release` では同じ実行の `float` 段が作った候補を使って、Release受入の正常例・拒否例・生成Cの実行確認をすべて行い、両段の成否を全体の終了コードに反映する
2. When pull requestのCIが走ったとき, the CI shall Ubuntuで `float`・`float-release` の2段を、既存のUbuntuの検証とは別のチェックとして、5.1と同じ内容で実行する
3. If 2段のいずれかが失敗するか、`float` 段が完全な候補を作れず `float-release` 段が使う候補を特定できないとき, then the CI shall そのチェックを失敗とする
4. If CIで2段のいずれかが失敗したとき, then the CI shall その時点までに作った候補の記録と実行logを、失敗の原因を調べられる形で取得できるように残す

### Requirement 6: Linuxの認定手順を文書にする

**Objective:** As a release認定の担当者, I want 対象Linux構成で候補を作る手順を文書で確認できること, so that 別のLinux環境でも同じ手順で候補を作れる

#### Acceptance Criteria

1. The Cytlus Project shall 対象Linux構成で候補を作り、Release受入へ通す手順と、必要なツールとその最低版、校正を実行できる環境の前提（FMAを実行できるx86_64のCPU）を `tests/float/README.md` に記載する
2. When 本仕様の実装を完了したとき, the Cytlus Project shall `tests/float/README.md` にある、Linuxの認定段が既存の制約で失敗するという記述を、その時点の状態に改める
