# Requirements Document

本書は2026-11-07の工程進行委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮決定である。利用者の正式承認を受けておらず、human_reviewed=falseのまま次工程へ進む。生成Cから宣言を除く規則は利用者の書くCとのlinkに影響するため、実装の前に利用者の確認を受けることが望ましい。

## Project Description (Input)
Cytlusでlibraryのmoduleを書く開発者は、importしたmoduleのうち使った関数とstructだけを生成Cに含めたい。現行の`cytlusc`は、importした全moduleの全宣言を1つのtranslation unitへ出力し、使わない関数の本体、その本体だけが呼ぶ外部関数への参照、検査用のhelper、停止の入口もそのまま残す。rootのmoduleの宣言と全moduleの`#[export]`関数から呼び出しと型の参照でたどれる宣言だけを、root以外のmoduleから出力するようにする。詳細は[brief](brief.md)を参照。

## Introduction

`import`を含むprogramでは、rootのmoduleの宣言をすべて出力し、root以外のmoduleからは、保持の起点から呼び出しと型の参照でたどれる宣言だけを出力する。helper、停止の入口、配列と`str`を表す型定義も、出力する関数と型が使うものに限る。受理・診断・C名・実行結果は変えず、生成Cから使わない部分が消えるだけとする。

## 用語

- **非root**: rootのmodule以外のmodule。
- **保持の起点**: rootのmoduleのすべての関数定義と、すべてのmoduleの`#[export]`関数。`pub`の有無は起点の判断に使わない。
- **到達可能**: 保持の起点から、関数の本体に書かれた呼び出しを0回以上たどって行けること。呼び出しが実行されるかどうか（`if`の分岐、短絡する右辺、実行されないloopの本体など）は問わない。
- **保持する関数**: 保持の起点の関数と、到達可能な非rootの関数。
- **外部関数**: 同じ固定名と同じsignatureで統合された`extern "C"`宣言の群（宣言が1つだけの場合を含む）。
- **型が含む型**: その型自身、配列の要素の型（入れ子の配列の全階層）、structのfieldの型を、この規則で繰り返したどった先の型。
- **使用される型**: 保持する関数の仮引数・戻り値・本体の式と部分式・束縛の型、出力する外部関数の仮引数と戻り値の型、rootのstructのfieldの型、およびこれらが含む型。型注釈の有無と、そのstructのmoduleをimportしているかどうかは問わない。
- **比較基準**: `9077957`（module-imports）の`cytlusc`で、同じ入力を同じprofileでcompileした結果。

## Boundary Context

- 対象: 非rootの関数・struct（`#[repr(C)]`を含む）・外部関数の出力の選択、helper・停止の入口・配列と`str`の型定義の選択、hostedとfreestandingの両方の出力、検証と利用手順。
- 対象外: rootのmoduleの宣言の除外、分割compile、関数pointer、`#[export]`以外に出力を強制する属性、使わない宣言やimportへの警告・診断、inline化などの最適化、headerのincludeと基本型の定義の選択。
- 適用範囲: Requirement 1–3の出力の選択は`import`を含む入力にだけ適用する。`import`を含まない入力の出力は4.8に従う。
- 隣接仕様の読み替え: `import`を含む入力について、module-imports AC 3.3のprototypeの出力条件を本仕様の1.5–1.6へ、AC 4.8の「各moduleの宣言」を本仕様のRequirement 1–3が選ぶ宣言へ読み替える。外部関数の同一性、1つのtranslation unit、型の依存の順序は維持する。module-imports AC 3.4（固定名の一意性）と4.7（単一ファイルの互換性）は変えない。 module-imports AC 5.3のうち未使用コードの除外を説明しない制限は、本仕様のRequirement 6へ読み替え、ほかの対象外の事項は維持する。
- 隣接仕様との区別: c-export-functions AC 4.7（公開指定の追加を理由に未指定の関数を削除しない）は維持する。本仕様が除くのは、非rootの関数のうち保持の起点から到達できないものであり、`#[export]`の有無を理由に除くのではない。extern-c-functions AC 4.4とc-export-functions AC 5.6が示す「未使用の関数内の外部参照もlink依存になる」制約は、rootの関数・`#[export]`関数・到達可能な関数には引き続き当てはまる。
- 後続への申し送り: 関数を値として扱う構文（関数pointer）を導入するspecは、値として使った関数を保持の起点または到達の辺に加える必要がある。

## Requirements

### Requirement 1: 出力する関数と外部関数

**Objective:** As a Cytlusでlibraryを書く開発者, I want 使った関数だけが生成Cに入ること, so that 使わないlibraryのコードと外部依存が成果物に残らない。

#### Acceptance Criteria
1. When `import`を含むprogramをcompileする, the Cytlus compiler shall rootのmoduleのすべての関数のprototypeと定義を出力する。
2. When `import`を含むprogramをcompileする, the Cytlus compiler shall すべてのmoduleの`#[export]`関数のprototypeと定義を、呼ばれているかどうかと`pub`の有無によらず出力する。
3. When 非rootの関数が到達可能である, the Cytlus compiler shall その関数のprototypeと定義を出力する。
4. If 非rootの関数が到達可能でない, the Cytlus compiler shall その関数のprototypeと定義を出力しない。
5. When 外部関数の宣言の群にrootのmoduleの宣言がある、または保持する関数がその群のいずれかの宣言を呼ぶ, the Cytlus compiler shall その外部関数のprototypeをちょうど1つ出力する。
6. If 外部関数の宣言の群にrootのmoduleの宣言がなく、保持する関数のどれもその群の宣言を呼ばない, the Cytlus compiler shall その外部関数のprototypeを出力しない。

### Requirement 2: 出力するstruct

**Objective:** As a Cytlusでlibraryを書く開発者, I want 使ったstructの定義だけが生成Cに入ること, so that 使わない型の定義が成果物に残らない。

#### Acceptance Criteria
1. When `import`を含むprogramをcompileする, the Cytlus compiler shall rootのmoduleのすべてのstructの定義を出力する。
2. When 非rootのstruct（`#[repr(C)]`を含む）が使用される型に含まれる, the Cytlus compiler shall そのstructの定義を出力する。
3. If 非rootのstruct（`#[repr(C)]`を含む）が使用される型のいずれにも含まれない, the Cytlus compiler shall そのstructの定義を出力しない。

### Requirement 3: helper・停止の入口・型定義

**Objective:** As a Cytlusでlibraryを書く開発者, I want 補助の定義も使う分だけ出力されること, so that 生成Cに呼ばれない関数や参照先のない型が残らない。

#### Acceptance Criteria
1. When `import`を含むprogramをcompileする, the Cytlus compiler shall 整数の検査・変換・浮動小数・ビット演算・wrapping・文字列のhelperのうち、保持する関数の本体に書かれた演算が使うものだけを出力する。
2. When 保持する関数の本体に、既存の停止規則で検査の失敗が停止になる演算（整数の検査付き演算、範囲検査付きの変換とshift、浮動小数の除算、wrappingの除算と剰余、`str`の添字）がある, the generated C shall 停止の入口をちょうど1つ含む。
3. If 保持する関数の本体に、検査の失敗が停止になる演算がない, the generated C shall 停止の入口を含まない。
4. Where `--freestanding`を指定し、生成Cが停止の入口を含む, the generated C shall 既存の契約どおり`cytlus_trap_handler`の宣言を含む。
5. Where `--freestanding`を指定し、生成Cが停止の入口を含まない, the generated C shall `cytlus_trap_handler`の宣言を含まない。
6. When 使用される型が固定長配列の型を含む, the Cytlus compiler shall その配列を値として表す型定義を出力する。
7. If 固定長配列の型が使用される型のいずれにも含まれない, the Cytlus compiler shall その配列を値として表す型定義を出力しない。
8. When 使用される型が`str`を含む、または保持する関数の本体が文字列リテラルを含む, the generated C shall `str`のC表現の型定義をちょうど1つ含む。
9. If 使用される型が`str`を含まず、保持する関数の本体が文字列リテラルを含まない, the generated C shall `str`のC表現の型定義を含まない。
10. The generated C shall 出力しない関数・struct・外部関数・helper・型定義を参照しない。

### Requirement 4: 受理・診断・名前・出力の不変

**Objective:** As a Cytlus開発者, I want 出力の選択が受理や診断や名前を変えないこと, so that 宣言を使うかどうかで、ほかの部分の意味と生成Cの読み方が変わらない。

#### Acceptance Criteria
1. When 入力をcompileする, the Cytlus compiler shall 比較基準と同じく受理または拒否する。
2. When 入力を拒否する, the Cytlus compiler shall 比較基準と同じ診断の列（内容・path・位置・件数・順序）を返す。保持しない宣言の誤り、使わないmoduleの読み込みの誤り、保持しない宣言どうしの固定名の衝突も含む。
3. If 入力を拒否する, the Cytlus compiler shall Cを出力しない。
4. When `import`を含むprogramをcompileする, the generated C shall 出力するすべての識別子に比較基準と同じ綴りを使う。
5. When `import`を含むprogramをcompileする, the generated C shall 出力する宣言・定義・helperそれぞれの内容を比較基準から変えない。
6. When `import`を含むprogramをcompileする, the generated C shall 出力する宣言・定義・helperの相対的な順序を比較基準から変えない。
7. If 生成Cのある節（helperの種類ごとの節、struct定義の節、prototypeの節）の内容がすべて出力されない, the generated C shall その節の見出しの注釈も出力しない。
8. When `import`を含まない単一ファイルをcompileする, the Cytlus compiler shall 比較基準と同じC出力を返す。
9. Where `--freestanding`を指定する, the Cytlus compiler shall hostedと同じ規則で出力する宣言・型定義・helperを選ぶ。

### Requirement 5: 実行とlink

**Objective:** As a Cytlusでlibraryを使う開発者, I want 使わない外部関数の実装を用意せずに同じ動作のprogramを作れること, so that libraryの全機能の依存先をそろえなくても使う部分だけでbuildできる。

#### Acceptance Criteria
1. When 比較基準と本機能の生成Cを、必要な外部実装と入口を備えた同じ環境でbuildし、実行が正常に終了する, the generated program shall 比較基準と同じ終了コードを返す。
2. When 比較基準と本機能の生成Cを、必要な外部実装と入口を備えた同じ環境でbuildして実行する, the generated program shall 比較基準と同じ標準出力を出す。
3. When 保持する関数の検査が失敗する入力を実行する, the generated program shall 既存の停止規則どおりに停止し、後続の処理を行わない。
4. When 保持する関数のどれからも呼ばれない外部関数の定義だけをlinkの入力から省く, the generated C shall その省略による未解決のsymbolを生じない。
5. Where `--freestanding`を指定し、保持する関数に検査の失敗が停止になる演算がない, the generated C shall `cytlus_trap_handler`の定義をlinkに要求しない。
6. When c-export-functionsと、該当する場合はrepr-c-structsのC側の利用条件を満たす別のtranslation unitのCを、同じtarget ABIで必要な外部実装と入口とともにlinkする, the generated C shall そのCからの非rootの`#[export]`関数の呼び出しを解決できる。

### Requirement 6: 利用手順

**Objective:** As a Cytlus開発者, I want 生成Cに何が入るかを知ること, so that libraryの書き方とbuildの手順を判断できる。

#### Acceptance Criteria
1. The project documentation shall rootのmoduleの宣言が、使われているかどうかによらずすべて出力されることを説明する。
2. The project documentation shall `#[export]`関数がCytlusから呼ばれていなくても出力されることを説明する。
3. The project documentation shall 保持の起点から到達できず別のtranslation unitのCからだけ呼ぶ非rootの関数を出力に残すには、`#[export]`が要ることを説明する。
4. The project documentation shall 非rootのmoduleからは、保持の起点から到達できる関数、使用される型だけが出力されることを説明する。
5. The project documentation shall 外部関数のprototypeが、宣言の群にrootのmoduleの宣言を含む場合、または保持する関数がその群の宣言を呼ぶ場合に出力されることを説明する。
6. The project documentation shall 保持する関数が呼ばない外部関数の実装はlinkに要らないことを説明する。
7. The project documentation shall rootの関数・`#[export]`関数・到達可能な関数が呼ぶ外部関数の実装は従来どおりlinkに要ることを説明する。
8. The project documentation shall 出力しない宣言の誤りも報告されることを説明する。
9. The project documentation shall 出力しない宣言の名前もC名の割当てに含まれることを説明する。
10. The project documentation shall 出力しない宣言の名前も固定名の一意性の検査に含まれることを説明する。
11. The project documentation shall rootのmoduleの宣言の除外、分割compile、関数pointer、`#[export]`以外の保持を指定する属性、使わない宣言への警告を、提供する機能として説明しない。

### Requirement 7: 検証

**Objective:** As a Cytlus開発者, I want 出力の選択を実際のcompilerで確かめること, so that 除きすぎ・残しすぎを検出できる。

#### Acceptance Criteria
1. When 出力の選択を検証する, the project validation shall Requirement 1–3の各規則について、出力するものが生成Cにあり、出力しないものが生成Cにないことを確認する。入力には、到達できない自己再帰と相互再帰、呼ばれない非rootの`#[export]`関数、同じ外部関数を宣言する2つの非rootのmoduleのうち、読み込み順で後の宣言だけを保持する関数が呼ぶ入力（prototypeがちょうど1つあることを確認する）、rootの外部関数のsignatureだけが使うstruct、型注釈のない束縛の型・入れ子の配列・`str`のfield、宣言のないmoduleのimportを含める。
2. When 互換性を検証する, the project validation shall 比較基準のrevisionにある全module case（`tests/modules/cases`）、本仕様で加えたmodule case、保持しない宣言に誤りや固定名の衝突を含む入力について、受理・拒否が比較基準と一致することを確認する。
3. When 互換性を検証する, the project validation shall 同じ入力について、診断の列が比較基準と一致することを確認する。
4. When 出力の不変を検証する, the project validation shall 比較基準のrevisionにある全module caseと本仕様で加えたmodule caseについて、識別子の綴りが比較基準と一致すること（4.4）を確認する。
5. When 出力の不変を検証する, the project validation shall 同じprogramについて、出力する宣言・定義・helperの内容が比較基準と一致すること（4.5）を確認する。
6. When 出力の不変を検証する, the project validation shall 同じprogramについて、出力する宣言・定義・helperの相対的な順序が比較基準と一致すること（4.6）を確認する。
7. When 出力の不変を検証する, the project validation shall 同じprogramについて、空の節の見出しがないこと（4.7）を確認する。
8. When 実行の検証を行う, the project validation shall 使わない関数・struct・外部関数（実装を与えない）・helperを含むmoduleのprogramと、非rootのmoduleの`#[export]`関数を別のtranslation unitのCから呼ぶprogramが、gcc/clang×C99/C11/C17/C23×O0/O2の16構成で警告を誤りとしてbuildできることを確認する。
9. When 実行の検証を行う, the project validation shall 同じ16構成で、それらのprogramの終了コードが同じ処理を1つのファイルに書いたprogramと一致することを確認する。
10. When 実行の検証を行う, the project validation shall 同じ16構成で、それらのprogramの標準出力が同じ処理を1つのファイルに書いたprogramと一致することを確認する。
11. When freestanding出力を検証する, the project validation shall 検査が非rootの到達できない関数にだけある入力が`cytlus_trap_handler`の定義なしでlinkできることを確認する。
12. When freestanding出力を検証する, the project validation shall 保持する関数の検査が失敗する入力が既存の契約どおりhandlerを呼ぶことを確認する。
13. When 単一ファイルの互換性を検証する, the project validation shall `import`を含まない既存の全入力のC出力（snapshot）が変わらないことを確認する。
14. When featureの検証を完了として記録する, the project validation shall 既存の標準検証を成功させる。
15. When featureの検証を完了として記録する, the project validation shall 対象revision・compiler version・完全command・stdout/stderr・終了コードと各構成の結果を保存する。
