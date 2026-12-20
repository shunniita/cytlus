# Requirements Document

2026-12-21 に shunniita が `67a9c80` の版を承認した。Neon（Gemini）と Astra（Codex）の独立レビューを2巡受け、2巡目の指摘を反映した版を Astra が GO と判定した。設計では、保持が変わる入力で生成名の違いを正規化し、保持する関数の本体もできるだけ比較する方法を検討する（Astra の申し送り）。

## Project Description (Input)
**困っている人:** Cytlus の生成 C を、ほかの C ファイルと一緒にリンクする利用者。

**現状:** `main` と `#[export]` 以外の定義済み関数（std の非汎用関数、利用者の通常関数・`pub fn`）が、`static` も接頭辞もない外部名で出力される。Cytlus から見えない別の C 翻訳単位が同じ名前の関数を定義すると、リンクが多重定義で失敗する（2026-12-21 に gcc で再現）。`c-target-name-safety` の改名は、同じ翻訳単位から見える名前だけを対象にしている。

**変えること:** `main` と `#[export]` 以外の定義済み関数を内部リンケージ（`static`）で出力する。`static` にすると、使われない関数が `-Werror=unused-function` に触れる。そこで、到達しない非 export 関数は root module のものも含めて意味解析だけ行い、生成 C から除外する。このため、root の関数を常に保持するという `module-reachability` の保持規則を改訂する。`str-operations` より前に独立して行い、既存の生成 C との差分が意図したものだけであることを確かめてから、新しい比較基準を固定する。

## Introduction

C の別の翻訳単位から外部名で直接参照できる Cytlus の関数を、`#[export]` を付けた関数と公開関数の `main` だけにする。それ以外の関数は生成 C の翻訳単位の内側に閉じ、別の C ファイルの同名の関数と衝突しないようにする。合わせて、保持の起点から到達しない関数は、root module のものでも生成 C に出力しない。

`pub` は Cytlus の module 間の公開範囲、`#[export]` は C への公開範囲を表し、両者を区別する。

関数を除くと、その関数だけが必要としていた出力（include、型定義、helper など）と、保持する宣言に依存する内部の生成名や診断も変わり得る。本書はその変化を、比較基準の既存の規則を新しい保持する関数に当てはめた結果（保持に従う出力）に限る。

## 用語

- **定義済み関数**: 本体を持つ関数。`extern "C"` の宣言は含まない。生成 C が補助のために作る関数（検査・変換の helper、無名関数、callback の入口など）は含まない。
- **公開関数**: `#[export]` を付けた関数と、root module のトップレベルで定義した型引数のない通常関数 `main`（以下「公開関数の `main`」）。型引数を持つ `main` や `impl` のメソッドの `main` は含まない。
- **非公開関数**: 公開関数以外の定義済み関数。std の関数、`pub fn`、`#[callback]` を付けた関数、汎用関数の具体化、`impl` のメソッドを含む。
- **保持の起点**: すべての module の公開関数。`module-reachability` の起点のうち「root module のすべての関数定義」を、公開関数の `main` に置き換える。
- **保持する関数の本体**: 関数の本体と、そこに書かれた無名関数の本体（入れ子を含む）。
- **到達可能**: 保持の起点から、保持する関数の本体に書かれた呼び出しと、`#[callback]` 関数を外部関数へ渡す引数を0回以上たどって行けること。呼び出しが実行されるかどうかは問わない（`module-reachability` の定義と同じ）。
- **保持する関数**: 保持の起点の関数と、到達可能な定義済み関数。
- **保持に従う出力**: 生成 C と header のうち、比較基準の既存の規則が、保持する関数（とそれが使う型・機能）に応じて有無・内容・綴り・順序を決める部分。本書の新しい保持する関数にその規則を当てはめた結果を正とする。例: include、処理系の検査とその前処理指令、helper とそれに専用の型・状態変数・定数、停止の入口と freestanding の handler の宣言、無名関数・callback の入口と thunk、非 root と汎用の struct・enum の定義、tuple・配列・slice・`str`・callable・無名関数の環境の型定義、不透明な struct の前方宣言、非 root module の外部関数の prototype、節の見出しの注釈、生成 C が作る連番の名前、条件付きで include する標準ヘッダとの衝突を避ける改名、header の include guard。例は網羅ではなく、規則に従うかどうかで判断する。
- **比較基準**: `9808ecd`（`char-type` のマージ）の `cytlusc` で、同じ入力を同じ profile で compile した結果。
- **保持が変わる入力**: 比較基準の規則が出力に選んでいた定義済み関数のうち、本機能で出力しないものがある入力。比較基準が拒否した入力は、比較基準の規則が選んでいたはずの関数で判断する。
## Boundary Context

- 対象: 定義済み関数の C でのリンケージ、`import` の有無によらず全 module の関数の出力の選択、それに伴う保持に従う出力と条件付きの診断の変化、hosted と freestanding の両方の出力、利用手順の文書、検証。
- 対象外: `#[export]` 関数の名前と ABI の規則、`--emit-header` の対象と形式、struct・enum と外部関数の出力の選択規則（`module-reachability` の規則を維持する。root module の型引数のない struct・enum と外部関数の prototype は従来どおりすべて出力する）、使わない関数への警告・診断、DLL visibility、分割 compile、関数 pointer、`#[export]` 以外に出力を強制する属性、C 名の接頭辞の変更。
- 隣接仕様の読み替え:
  - `module-reachability`: 「保持の起点」を本書の定義に置き換える。適用範囲を `import` を含む入力に限る規定（Boundary Context）、AC 1.1（root の全関数を出力）、AC 1.3–1.4（到達可能性で選ぶのは非 root の関数）、AC 4.8 と 7.13（`import` を含まない入力は比較基準と同じ出力）は、関数について本書の Requirement 2・3 に置き換える。AC 4.4–4.6（識別子・内容・順序の不変）とその検証の AC 7.4–7.6 は本書の 3.3–3.5 と 6.7 に、AC 1.5–1.6 の外部関数の選択は新しい保持する関数に適用する。AC 6.1・6.3・6.4・6.7・6.11 の文書の要件は、本書の Requirement 5 に置き換える。struct・enum・helper・型定義の選択規則そのものは維持する。
  - `c-export-functions`: AC 4.6（69行目。属性を含まない既存入力の受理・診断・C 出力を維持）は本書の Requirement 3 に置き換える。AC 4.7（70行目。公開指定の追加を理由に未指定の関数を `static` にしたり、隠したり、削除したりしない）は維持する。本書は `#[export]` の有無によらずすべての非公開関数に同じ規則を適用し、公開指定の追加を理由にはしない。AC 5.5（81行目。未指定関数を非公開にする保証を提供する機能として説明しない）は、本書の Requirement 5 に置き換える。
  - `c-callbacks`: AC 4.6（56行目。callback を使わない既存の E2E 入力の生成 C と診断を維持）は本書の Requirement 3 に置き換える。callback を C 側が関数ポインターで呼ぶ契約（要件1–3）は変えない。
  - `freestanding-profile`: 対象外としていた `main` は、本書で公開関数として外部リンケージで出力する。それ以外の freestanding の契約は変えない。
  - `extern-c-functions` AC 4.4 と `c-export-functions` AC 5.6 の「未使用の関数内の外部参照も link 依存になる」は、保持する関数にだけ当てはまる。

## Requirements

### Requirement 1: 非公開関数の内部リンケージ

**Objective:** As a 生成 C をほかの C ファイルとリンクする利用者, I want Cytlus の非公開関数が翻訳単位の外へ見えないこと, so that 別の C ファイルに同じ名前の関数があってもリンクが失敗しない。

#### Acceptance Criteria
1. When 非公開関数を出力する, the Cytlus compiler shall その関数の prototype と定義を内部リンケージで出力する。
2. When `#[export]` 関数を出力する, the Cytlus compiler shall その関数を比較基準と同じ固定名の外部リンケージで出力する。
3. When hosted 出力で公開関数の `main` がある, the generated C shall 比較基準と同じく、外部リンケージを持つ C の `main` をちょうど1つ含む。
4. Where `--freestanding` を指定し、公開関数の `main` がある, the Cytlus compiler shall その `main` を宣言どおりの仮引数と戻り値の型で、外部リンケージで出力する。
5. When 別の C 翻訳単位が、生成 C が出力する非公開関数と同じ C 名の外部リンケージの関数を定義し、両者を同じ target でリンクする, the generated C shall 多重定義によるリンクの失敗を生じず、それぞれの関数は自分の翻訳単位からの呼び出しで実行される。
6. When 外部関数の prototype を出力する, the Cytlus compiler shall その宣言の名前・型・リンケージを比較基準から変えない。仮引数名は保持に従う出力に従う。

### Requirement 2: 到達しない関数の除外

**Objective:** As a Cytlus で program を書く開発者, I want 使わない関数が root module のものでも生成 C に残らないこと, so that 内部リンケージにした関数が C コンパイラの未使用の警告を招かず、使わない関数だけが呼ぶ外部関数の実装を用意しなくて済む。

#### Acceptance Criteria
1. When 定義済み関数が保持する関数である, the Cytlus compiler shall その関数の prototype と定義を出力する。
2. If 定義済み関数が保持する関数でない, the Cytlus compiler shall root module の関数であっても、その関数の prototype と定義を出力しない。
3. When 入力を compile する, the Cytlus compiler shall 出力しない関数の本体も、比較基準と同じく意味解析する。
4. When `import` を含むかどうかによらず入力を compile する, the Cytlus compiler shall 本 Requirement の規則で出力する関数を選ぶ。
5. Where `--freestanding` を指定する, the Cytlus compiler shall hosted と同じ規則で出力する関数を選ぶ。
6. When どの module にも公開関数がなく、比較基準が受理する入力を compile する, the Cytlus compiler shall 定義済み関数を1つも出力せず、警告も出さずに compile を成功させる。
7. The generated C shall 出力しない関数と、保持に従う出力のうち出力しないものを参照しない。

### Requirement 3: 比較基準との差分の範囲

**Objective:** As a Cytlus 開発者, I want 比較基準との違いが本機能の意図した変更だけであること, so that 生成 C の差分を見て回帰でないと確かめられる。

#### Acceptance Criteria
1. When 入力を compile する, the Cytlus compiler shall 比較基準と同じく受理または拒否する。ただし、条件付きで include する標準ヘッダ（`<limits.h>`・`<stddef.h>`・Windows の CRT ヘッダ）の名前との衝突の診断だけで比較基準が拒否し、新しい保持する関数ではその衝突がすべて生じなくなる入力は受理する。
2. When 入力を拒否する, the Cytlus compiler shall 比較基準と同じ診断の列（内容・path・位置・件数・順序）を返し、C を出力しない。出力しない関数の誤りも含む。ただし、3.1 と同じ理由で生じなくなった衝突の診断は列から除き、残る診断の内容・path・位置と相対的な順序は比較基準と同じにする。
3. When 保持が変わる入力でない入力を受理する, the generated C and header shall 比較基準との差分を、非公開関数の prototype と定義へのリンケージの指定の追加だけにする。
4. When 保持が変わる入力を受理する, the generated C and header shall 比較基準との差分を、非公開関数へのリンケージの指定の追加、保持しない関数の prototype と定義の削除、保持に従う出力の変化に限る。
5. When 入力を受理する, the generated C and header shall 固定名（`#[export]` 関数と外部関数の名前）と、保持に従う出力で改名されない利用者の名前に、比較基準と同じ綴りを使う。
6. When 比較基準と本機能がともに受理した入力の生成 C を、必要な外部実装を備えた同じ環境で build して実行する, the generated program shall 比較基準と同じ終了コードと標準出力を返す。
7. When 保持する関数の検査が失敗する入力を実行する, the generated program shall 既存の停止規則どおりに停止する。
8. When 比較基準が拒否し本機能が 3.1 のただし書きで受理した入力を compile する, the generated C shall 警告を誤りとして build でき、公開関数の呼び出しが Cytlus の意味どおりに実行される。

### Requirement 4: link 依存

**Objective:** As a Cytlus で外部 C 関数を使う開発者, I want 使わない関数だけが呼ぶ外部関数の実装を省けること, so that 使う部分の依存先だけをそろえて build できる。

#### Acceptance Criteria
1. When 保持する関数のどれからも呼ばれない外部関数の定義を link の入力から省く, the generated C shall その省略による未解決の symbol を生じない。
2. When 保持する関数の本体が外部関数を呼ぶ, the generated C shall 従来どおりその呼び出しを含み、利用者がその外部関数の実装を用意する前提とする。C コンパイラが実行されない呼び出しを取り除いた結果、実装なしでリンクできることは妨げない。
3. Where `--freestanding` を指定し、保持する関数に検査の失敗が停止になる演算がない, the generated C shall `cytlus_trap_handler` の定義を link に要求しない。

### Requirement 5: 利用手順

**Objective:** As a Cytlus 開発者, I want C から呼べる関数と生成 C に入る関数の規則を知ること, so that 既存の C 連携を移行し、build の手順を判断できる。

#### Acceptance Criteria
1. The project documentation shall 別の C 翻訳単位から外部名で直接参照できる Cytlus の関数は `#[export]` 関数と公開関数の `main` だけであり、それ以外の関数は内部リンケージで出力されることを説明する。
2. The project documentation shall `#[callback]` 関数は内部リンケージになっても、従来どおり C 側から関数ポインターで呼べることを説明する。
3. The project documentation shall `pub` は Cytlus の module 間の公開範囲であり、C への公開には `#[export]` が要ることを説明する。
4. The project documentation shall 保持の起点から到達しない関数は、`import` の有無や root module かどうかによらず生成 C に出力されないが、誤りは報告されることを説明する。
5. The project documentation shall root module の型引数のない struct・enum と外部関数の prototype は、従来どおり使われなくても出力されることを説明する。
6. The project documentation shall freestanding 出力の公開関数の `main` は、宣言どおりの仮引数と戻り値の型を持つ外部リンケージの関数として出力され、保持の起点になることを説明する。
7. The project documentation shall 破壊的な変更として、比較基準までの版で別の C ファイルから外部名で直接呼べていた非公開関数がリンクできなくなること、使わない関数が単一ファイルの入力でも出力されなくなることを説明する。
8. The project documentation shall 移行手順として、C から呼ぶ関数に `#[export]` を付けること、`#[export]` の型の制約に収まらない関数は制約に収まる `#[export]` 関数で包むこと、生成した header と C 側の宣言を更新することを説明する。
9. The project documentation shall どの module にも公開関数がない入力では、関数が出力されないことを説明する。
10. The project documentation shall 保持する関数が呼ばない外部関数の実装は link に要らず、保持する関数が呼ぶ外部関数の実装は従来どおり要ることを説明する。
11. The project documentation shall 使わない関数への警告、DLL visibility、`#[export]` 以外に出力を強制する属性を、提供する機能として説明しない。

### Requirement 6: 検証

**Objective:** As a Cytlus 開発者, I want リンケージと出力の選択を実際の compiler で確かめること, so that 公開しすぎ・除きすぎ・意図しない差分を検出できる。

#### Acceptance Criteria
1. When リンケージを検証する, the project validation shall 保持する非公開関数（std の非汎用関数、root と非 root の通常関数・`pub fn`、`#[callback]` 関数）と同じ C 名の関数を定義する別の C ファイルをリンクし、リンクが成功して双方の関数がそれぞれの呼び出し元から実行されることを確認する。
2. When リンケージを検証する, the project validation shall `#[export]` 関数と freestanding の `main` を別の C ファイルから外部名で呼んでリンク・実行できること、hosted の `main` が別の C ファイルとリンクして起動点として実行されることを確認する。
3. When 出力の選択を検証する, the project validation shall 次を含む入力で、出力する関数が生成 C にあり、出力しない関数が生成 C にないことを確認する: `import` のない単一ファイルの呼ばれない root の関数、到達できない自己再帰と相互再帰、呼ばれない `#[export]` 関数、`#[callback]` としてだけ使う関数、保持する関数の無名関数の本体からだけ呼ぶ関数、`main` も `#[export]` もない program（正常な入力と誤りを含む入力の対）、freestanding の `main`。
4. When link 依存を検証する, the project validation shall 使わない関数だけが呼ぶ外部関数の実装を与えずにリンクできること、freestanding で検査が使わない関数にだけある入力を `cytlus_trap_handler` の定義なしでリンクできることを、実際にリンクして確認する。
5. When 保持に従う出力を検証する, the project validation shall 使わない関数が先に現れ、保持する関数とは別の汎用関数の具体化・無名関数・callback・slice の型・io の入出力・条件付きの標準ヘッダの名前を使う入力で、3.5 の綴りが保たれ、生成 C が警告を誤りとして build でき、実行結果が比較基準と一致することを確認する。`--emit-header` を指定した場合も含める。
6. When 互換性を検証する, the project validation shall `char-type` の互換性比較と同じ全入力（`tests/char_type/compat` の1,174入力）と本仕様で加えた入力について、hosted と freestanding の両方で、受理・拒否と診断の列が 3.1・3.2 を満たすことを確認する。本仕様で加える入力には、条件付きの標準ヘッダとの衝突がすべて消える入力と一部だけ消える入力を含め、前者は 3.8 も確認する。
7. When 出力の差分を検証する, the project validation shall 同じ全入力の生成 C と、`#[export]` を含む入力の header について、保持が変わらない入力では 3.3 を、保持が変わる入力では 3.4 の関数の有無と 3.5 の綴りを確認し、保持が変わる入力の件数を記録する。
8. When 実行の検証を行う, the project validation shall 既存の E2E の全ケースを、各ケースが必要とする外部 C の実装と呼び出し側を含めて、gcc/clang×C99/C11/C17/C23×O0/O2 の16構成で `-Werror=unused-function` を含む警告を誤りとして build・実行し、終了コードと標準出力が比較基準と一致することを確認する。
9. When 検証を完了として記録する, the project validation shall Windows と WSL Ubuntu の標準検証と文書検査を成功させ、対象の版・compiler の版・完全な command・終了コード・各構成の結果を保存する。
10. When 検証を完了として記録する, the project validation shall 本機能の版の出力と診断から、後続の仕様が比較基準として使う一覧を作って保存する。
