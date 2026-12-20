# Requirements Document

本書は要件の草案で、利用者の承認を受けていない。正式承認済みの `module-reachability` の保持規則を改訂し、既存の利用者の C とのリンクに影響するため、設計へ進む前に利用者の承認を受ける。

## Project Description (Input)
**困っている人:** Cytlus の生成 C を、ほかの C ファイルと一緒にリンクする利用者。

**現状:** `main` と `#[export]` 以外の定義済み関数（std の非汎用関数、利用者の通常関数・`pub fn`）が、`static` も接頭辞もない外部名で出力される。Cytlus から見えない別の C 翻訳単位が同じ名前の関数を定義すると、リンクが多重定義で失敗する（2026-12-21 に gcc で再現）。`c-target-name-safety` の改名は、同じ翻訳単位から見える名前だけを対象にしている。

**変えること:** `main` と `#[export]` 以外の定義済み関数を内部リンケージ（`static`）で出力する。`static` にすると、使われない関数が `-Werror=unused-function` に触れる。そこで、到達しない非 export 関数は root module のものも含めて意味解析だけ行い、生成 C から除外する。このため、root の関数を常に保持するという `module-reachability` の保持規則を改訂する。`str-operations` より前に独立して行い、既存の生成 C との差分が意図したものだけであることを確かめてから、新しい比較基準を固定する。

## Introduction

Cytlus の関数を C から呼べるのは、`#[export]` を付けた関数と、root module の `main` だけにする。それ以外の関数は生成 C の翻訳単位の内側に閉じ、別の C ファイルの同名の関数と衝突しないようにする。合わせて、保持の起点から到達しない関数は、root module のものでも生成 C に出力しない。受理・診断・出力する識別子の綴り・実行結果は変えない。

`pub` は Cytlus の module 間の公開範囲、`#[export]` は C への公開範囲を表し、両者を区別する。

## 用語

- **定義済み関数**: 本体を持つ関数。`extern "C"` の宣言は含まない。生成 C が補助のために作る関数（検査・変換の helper、無名関数、callback の入口など）は含まない。
- **公開関数**: `#[export]` を付けた関数と、root module の `main`。
- **非公開関数**: 公開関数以外の定義済み関数。std の関数、`pub fn`、`#[callback]` を付けた関数、汎用関数の具体化、`impl` のメソッドを含む。
- **保持の起点**: すべての module の公開関数。`module-reachability` の起点のうち「root module のすべての関数定義」を、root module の `main` に置き換える。
- **到達可能**: 保持の起点から、出力する関数の本体に書かれた呼び出しと、`#[callback]` 関数を外部関数へ渡す引数を0回以上たどって行けること。呼び出しが実行されるかどうかは問わない（`module-reachability` の定義と同じ）。
- **保持する関数**: 保持の起点の関数と、到達可能な定義済み関数。
- **比較基準**: `9808ecd`（`char-type` のマージ）の `cytlusc` で、同じ入力を同じ profile で compile した結果。

## Boundary Context

- 対象: 定義済み関数の C でのリンケージ、root module を含む全 module の関数の出力の選択、hosted と freestanding の両方の出力、利用手順の文書、検証。
- 対象外: `#[export]` 関数の名前と ABI、`--emit-header` が出力する header の内容、struct と外部関数の prototype の出力の選択（`module-reachability` の規則を維持し、root module のものは従来どおりすべて出力する）、使わない関数への警告・診断、DLL visibility、分割 compile、関数 pointer、`#[export]` 以外に出力を強制する属性、C 名の接頭辞の変更。
- 隣接仕様の読み替え:
  - `module-reachability` の「保持の起点」を本書の定義に置き換える。同 AC 1.1（root の全関数を出力）・6.1（root の宣言がすべて出力されることを説明）・6.11 のうち「root module の宣言の除外を提供する機能として説明しない」は、関数について本書の Requirement 2・5 に置き換える。AC 4.8（`import` を含まない入力は比較基準と同じ出力）は、本書の Requirement 3 に置き換える。struct・外部関数・helper・型定義の選択規則は維持する。
  - `c-export-functions` AC 4.7（公開指定の追加を理由に未指定の関数を削除しない）は維持する。本書が除くのは保持の起点から到達しない関数であり、`#[export]` の有無を理由に除くのではない。同要件 81行目の「未指定関数を非公開にする保証を提供する機能として説明しない」は、本書の Requirement 1・5 に置き換える。
  - `extern-c-functions` AC 4.4 と `c-export-functions` AC 5.6 の「未使用の関数内の外部参照も link 依存になる」は、保持する関数にだけ当てはまる。

## Requirements

### Requirement 1: 非公開関数の内部リンケージ

**Objective:** As a 生成 C をほかの C ファイルとリンクする利用者, I want Cytlus の非公開関数が翻訳単位の外へ見えないこと, so that 別の C ファイルに同じ名前の関数があってもリンクが失敗しない。

#### Acceptance Criteria
1. When 非公開関数を出力する, the Cytlus compiler shall その関数の prototype と定義を内部リンケージで出力する。
2. When `#[export]` 関数を出力する, the Cytlus compiler shall その関数を比較基準と同じ固定名の外部リンケージで出力する。
3. When hosted 出力で root module に `main` がある, the generated C shall 比較基準と同じく、外部リンケージを持つ C の `main` をちょうど1つ含む。
4. Where `--freestanding` を指定し、root module に `main` がある, the Cytlus compiler shall その `main` を外部リンケージで出力する。
5. When 別の C 翻訳単位が、生成 C の非公開関数と同じ C 名の外部リンケージの関数を定義し、両者を同じ target でリンクする, the generated C shall 多重定義によるリンクの失敗を生じない。
6. The Cytlus compiler shall `extern "C"` の宣言の出力を比較基準から変えない。

### Requirement 2: 到達しない関数の除外

**Objective:** As a Cytlus で program を書く開発者, I want 使わない関数が root module のものでも生成 C に残らないこと, so that 内部リンケージにした関数が C コンパイラの未使用の警告を招かず、使わない関数だけが呼ぶ外部関数の実装を用意しなくて済む。

#### Acceptance Criteria
1. When 定義済み関数が保持する関数である, the Cytlus compiler shall その関数の prototype と定義を出力する。
2. If 定義済み関数が保持する関数でない, the Cytlus compiler shall root module の関数であっても、その関数の prototype と定義を出力しない。
3. When 入力をcompileする, the Cytlus compiler shall 出力しない関数の本体も、比較基準と同じく意味解析する。
4. The generated C shall 出力しない関数・helper・型定義を参照しない。
5. When `import` を含むかどうかによらず入力を compile する, the Cytlus compiler shall 本 Requirement の規則で出力する関数を選ぶ。
6. Where `--freestanding` を指定する, the Cytlus compiler shall hosted と同じ規則で出力する関数を選ぶ。
7. If どの module にも公開関数がない, the Cytlus compiler shall 定義済み関数を1つも出力せず、診断も出さずに compile を成功させる。

### Requirement 3: 受理・診断・名前・実行の不変

**Objective:** As a Cytlus 開発者, I want リンケージと出力の選択の変更が、受理・診断・名前・実行結果を変えないこと, so that 生成 C の差分が意図した変更だけだと確かめられる。

#### Acceptance Criteria
1. When 入力を compile する, the Cytlus compiler shall 比較基準と同じく受理または拒否する。
2. When 入力を拒否する, the Cytlus compiler shall 比較基準と同じ診断の列（内容・path・位置・件数・順序）を返し、C を出力しない。出力しない関数の誤りも含む。
3. When 入力を受理する, the generated C shall 出力するすべての識別子に比較基準と同じ綴りを使う。
4. When 入力を受理する, the generated C shall 比較基準との差分を次の3種類に限る: 非公開関数の prototype と定義へのリンケージの指定の追加、保持しない関数の prototype と定義の削除、その削除によって使われなくなった helper・型定義・節の見出しの削除。
5. When 比較基準と本機能の生成 C を、必要な外部実装を備えた同じ環境で build して実行する, the generated program shall 比較基準と同じ終了コードと標準出力を返す。
6. When 保持する関数の検査が失敗する入力を実行する, the generated program shall 既存の停止規則どおりに停止する。
7. When `--emit-header` を指定する, the Cytlus compiler shall 比較基準と同じ header を出力する。

### Requirement 4: link 依存

**Objective:** As a Cytlus で外部 C 関数を使う開発者, I want 使わない関数だけが呼ぶ外部関数の実装を省けること, so that 使う部分の依存先だけをそろえて build できる。

#### Acceptance Criteria
1. When 保持する関数のどれからも呼ばれない外部関数の定義を link の入力から省く, the generated C shall その省略による未解決の symbol を生じない。
2. When 保持する関数が外部関数を呼ぶ, the generated C shall 従来どおり、その外部関数の実装を link に要求する。
3. Where `--freestanding` を指定し、保持する関数に検査の失敗が停止になる演算がない, the generated C shall `cytlus_trap_handler` の定義を link に要求しない。

### Requirement 5: 利用手順

**Objective:** As a Cytlus 開発者, I want C から呼べる関数と生成 C に入る関数の規則を知ること, so that 既存の C 連携を移行し、build の手順を判断できる。

#### Acceptance Criteria
1. The project documentation shall C から呼べる Cytlus の関数は `#[export]` 関数と root module の `main` だけであり、それ以外の関数は内部リンケージで出力されることを説明する。
2. The project documentation shall `pub` は Cytlus の module 間の公開範囲であり、C への公開には `#[export]` が要ることを説明する。
3. The project documentation shall 保持の起点から到達しない関数は、root module のものでも生成 C に出力されないが、誤りは報告されることを説明する。
4. The project documentation shall 比較基準までの版で、`#[export]` のない関数を別の C ファイルから呼んでいた利用者向けに、`#[export]` を付ける移行手順を説明する。
5. The project documentation shall どの module にも公開関数がない入力では、関数が出力されないことを説明する。
6. The project documentation shall 保持する関数が呼ばない外部関数の実装は link に要らず、保持する関数が呼ぶ外部関数の実装は従来どおり要ることを説明する。
7. The project documentation shall 使わない関数への警告、DLL visibility、`#[export]` 以外に出力を強制する属性を、提供する機能として説明しない。

### Requirement 6: 検証

**Objective:** As a Cytlus 開発者, I want リンケージと出力の選択を実際の compiler で確かめること, so that 公開しすぎ・除きすぎ・意図しない差分を検出できる。

#### Acceptance Criteria
1. When リンケージを検証する, the project validation shall 非公開関数（std の非汎用関数、root と非 root の通常関数・`pub fn`、`#[callback]` 関数）と同じ C 名の関数を定義する別の C ファイルとリンクして、多重定義が起きないことを確認する。
2. When リンケージを検証する, the project validation shall `#[export]` 関数と hosted の `main` を別の C ファイルから呼び、リンクと実行が成功することを確認する。
3. When 出力の選択を検証する, the project validation shall 呼ばれない root の関数、到達できない自己再帰と相互再帰、呼ばれない `#[export]` 関数、`#[callback]` としてだけ使う関数、使わない関数だけが呼ぶ外部関数、`main` も `#[export]` もない program、freestanding の `main` を含む入力で、出力する関数が生成 C にあり、出力しない関数が生成 C にないことを確認する。
4. When 互換性を検証する, the project validation shall `char-type` の互換性比較と同じ全入力（`tests/char_type/compat` の1,174入力）と本仕様で加えた入力について、受理・拒否と診断の列が比較基準と一致することを、hosted と freestanding の両方で確認する。
5. When 出力の差分を検証する, the project validation shall 同じ全入力について、生成 C の比較基準との差分が 3.4 の3種類だけであることを確認する。
6. When 実行の検証を行う, the project validation shall 既存の E2E の全入力が gcc/clang×C99/C11/C17/C23×O0/O2 の16構成で、`-Werror=unused-function` を含む警告を誤りとして build でき、終了コードと標準出力が比較基準と一致することを確認する。
7. When 検証を完了として記録する, the project validation shall Windows と WSL Ubuntu の標準検証と文書検査を成功させ、対象の版・compiler の版・完全な command・終了コード・各構成の結果を保存する。
8. When 検証を完了として記録する, the project validation shall 本機能の版を、後続の仕様が使う新しい比較基準として固定する。
