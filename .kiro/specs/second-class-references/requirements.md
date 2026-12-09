# Requirements Document

本書は2026-11-09の工程進行委任（[workflow-delegation.md](workflow-delegation.md)）に基づく担当agentの仮決定である。規則の元になる`.kiro/steering/ownership-review.md`の`OWN-REF`も仮決定で、利用者の正式承認を受けていない。外部Cとの境界に参照を許すかどうかは、利用者の判断を待つ点として残す。

## Project Description (Input)
Cytlusで関数に呼び出し元の値を更新させたい開発者は、いまは値を返して代入し直すしかなく、大きな配列を読むだけの関数でもコピーが起きる。`.kiro/steering/ownership-review.md`の`OWN-REF`（仮決定）に従い、仮引数にだけ書ける`&T`（読み取り専用）と`&mut T`（可変）の参照と、呼び出しの参照の実引数どうしの排他性の検査を導入する。初版はCytlus同士の呼び出しに限り、`extern "C"`・`#[export]`への参照は利用者の判断を待つ。詳細は[brief](brief.md)を参照。

## Introduction

関数の仮引数の型に`&T`・`&mut T`を書くと、呼び出し元は場所への`&x`・`&mut x`を渡し、呼び出し先はその仮引数を型`T`の変数として読み書きする。`&mut T`の仮引数への書き込みは呼び出し元の場所を更新する。参照は呼び出しの外へ出ないので、参照先より長く生きる参照は作れない。

## 用語

- **参照の仮引数**: 型が`&T`（読み取り専用）または`&mut T`（可変）の仮引数。`T`は参照でない型。
- **場所**: 束縛の名前（root）と、それに続くfieldのアクセス・配列の添字の列。`x`、`x.f`、`x[i]`、`x.items[i].f`。呼び出しの結果、literal、演算の結果、`str`のbyte（`s[i]`）と長さ（`s.len`）は場所ではない。
- **参照の実引数**: 呼び出しの実引数として書いた`&場所`または`&mut 場所`（括弧で囲んでもよい。`g((&x))`は`g(&x)`と同じ）。`&`は後ろの場所全体にかかる（`&x.f[i]`は`x.f[i]`への参照）。
- **重なる**: 2つの場所の経路をrootから1段ずつ比べ、どこかの段で異なるfield、または値の異なる整数定数式（整数literal・括弧・単項の`-`だけの式。`array-bounds-checks`と同じ定義）の添字なら、重ならない。そうでない段（同じfield、値の同じ定数の添字、どちらかが整数定数式でない添字）が続き、一方の経路がもう一方の経路の先頭部分になれば、重なる。rootが異なる束縛なら重ならない。例: `a[i].x`と`a[0].y`は重ならない（field）。`m[i][0]`と`m[0][1]`は重ならない（2段目の定数）。`a[i]`と`a[0]`、`a`と`a[1].x`は重なる。
- **Cytlus同士の呼び出し**: 呼び出し先が、Cytlusで本体を書いた関数（`extern "C"`の宣言でも`#[export]`の関数でもないもの）である呼び出し。

## Boundary Context

- 対象: 通常の関数の参照の仮引数、参照の実引数、呼び出し先での参照の仮引数の読み書き、権限と排他性の診断、`defer`の中での参照の使用、生成C（hosted・freestanding）、文書と検証。
- 対象外: 参照の変数・field・配列の要素・戻り値・`let`の型（第一級の参照）、参照の参照、pointer・unsafe、lifetimeの注釈、move型、`*p`のような間接参照の構文、`str`のbyteと長さへの参照。
- 利用者の判断を待つ点（本specの初版では誤りとして拒否し、許すかどうかを決めない）: `extern "C"`関数と`#[export]`関数の仮引数の参照、Cから`NULL`が渡された場合の扱い、C側のprototypeの書き方。
- 隣接契約: 評価順序（実引数は左から各1回、場所→右辺→store）、可変性（root-binding方式の`let mut`、仮引数は不変）、配列の値の表現とコピー、境界検査（整数定数式の範囲外の診断と実行時の停止）、`defer`の規則、生成Cへ出力する宣言の選択は変えない。仮引数は不変という規則の例外は、`&mut T`の仮引数を通した参照先の更新だけ（仮引数の束縛そのものは別の場所を指し直せない）。
- 互換性: 参照を使わない入力の受理・診断・生成Cは変えない。二項の`&`（bit積）と論理の`&&`は従来どおり。

## Requirements

### Requirement 1: 参照の型を書ける位置

**Objective:** As a Cytlus開発者, I want 参照を仮引数にだけ書けること, so that 参照が呼び出しの外へ出ず、danglingが起きない。

#### Acceptance Criteria
1. When Cytlusで本体を書いた関数（`extern "C"`の宣言でも`#[export]`でもない）の仮引数の型に`&T`または`&mut T`を書く, the Cytlus compiler shall それを参照の仮引数として受理する。
2. If 参照の型を、戻り値の型・`let`の型注釈・structのfieldの型・配列の要素の型に書く, the Cytlus compiler shall その`&`の位置に診断を1件出し、Cを出力しない。
3. If 参照の型の`T`に参照を書く（`& &T`、`&&T`、`&mut &T`）, the Cytlus compiler shall 内側の参照の位置（`&&T`では`&&`の位置）に診断を1件出し、Cを出力しない。
4. If `extern "C"`関数または`#[export]`関数の仮引数の型に参照を書く, the Cytlus compiler shall その`&`の位置に、外部Cとの境界では参照を使えないことを示す診断を1件出し、Cを出力しない。
5. The Cytlus compiler shall 参照の型の`T`に、仮引数として値で受け取れる型（整数・bool・浮動小数・`str`・struct・固定長配列）を許す。

### Requirement 2: 参照の実引数

**Objective:** As a Cytlus開発者, I want 呼び出し元で参照を明示して渡すこと, so that どの呼び出しが値を更新しうるかを読める。

#### Acceptance Criteria
1. When `&T`の仮引数に対応する実引数として`&場所`を、`&mut T`の仮引数に対応する実引数として`&mut 場所`を書く, the Cytlus compiler shall その呼び出しを受理する。
2. If 参照の仮引数に対応する実引数が参照の実引数でない（参照の仮引数`p`をそのまま渡す`g(p)`を含む）、または`&T`の仮引数へ`&mut`・`&mut T`の仮引数へ`&`を渡す, the Cytlus compiler shall その実引数の位置に診断を1件出し、Cを出力しない。
3. If 値の仮引数に対応する実引数として参照の実引数を書く, the Cytlus compiler shall その実引数の位置に診断を1件出し、Cを出力しない。
4. If 前置の`&`・`&mut`を、呼び出しの実引数として書く以外の位置（`let`の初期値、演算のoperand、`return`の値、代入の右辺など）に書く, the Cytlus compiler shall その`&`の位置に診断を1件出し、Cを出力しない。
5. If `&`・`&mut`の対象が場所でない（呼び出しの結果、literal、演算の結果、`str`のbyte・長さ）, the Cytlus compiler shall その`&`の位置に診断を1件出し、Cを出力しない。
6. If `&mut 場所`の場所のrootが、`let mut`でない局所変数、値の仮引数、または`&T`の仮引数である, the Cytlus compiler shall その場所の位置に、変更できない場所であることを示す診断を1件出し、Cを出力しない。
7. When 場所のrootが`&mut T`の仮引数である, the Cytlus compiler shall `&mut 場所`と`&場所`の両方を受理する（`g(&mut p)`、`g(&mut p.x)`、`g(&p)`）。
8. When 場所のrootが`&T`の仮引数である, the Cytlus compiler shall `&場所`を受理する。
9. If 参照の実引数の場所の型が、仮引数の参照の`T`と一致しない, the Cytlus compiler shall その実引数の位置に、既存の実引数の型の不一致と同じ形の診断を1件出し、Cを出力しない。

### Requirement 3: 呼び出し先での読み書き

**Objective:** As a Cytlus開発者, I want 参照の仮引数を変数と同じに読み書きすること, so that 新しい構文を覚えずに更新を書ける。

#### Acceptance Criteria
1. When 呼び出し先が参照の仮引数（またはそのfield・要素）を読む, the Cytlus compiler shall それを型`T`の値として型付けする。
2. When 呼び出し先が`&mut T`の仮引数（またはそのfield・要素）へ代入する, the Cytlus compiler shall その代入を受理する。
3. If 呼び出し先が`&T`の仮引数（またはそのfield・要素）へ代入する, the Cytlus compiler shall 既存の仮引数への代入と同じ形の診断を代入先の位置に1件出し、Cを出力しない。
4. If 参照の仮引数の`str`のbyteまたは長さへ代入する, the Cytlus compiler shall 既存の`str`の診断を1件出し、Cを出力しない。

### Requirement 4: 排他性

**Objective:** As a Cytlus開発者, I want 1つの呼び出し先へ同じ場所を指す競合した参照を渡さず、可変参照で書き換えうる場所を同じ式の別の部分で使わないこと, so that 別名による書き換えや評価の順による結果の違いが起きない。

#### Acceptance Criteria
1. If 1つの呼び出しで、`&mut`の参照の実引数の場所が、同じ呼び出しのほかの参照の実引数（`&`・`&mut`）の場所と重なる, the Cytlus compiler shall 後に書いた方の参照の実引数の位置に診断を1件出し、Cを出力しない。
2. When 1つの呼び出しの参照の実引数どうしが重ならない, the Cytlus compiler shall その呼び出しを受理する。
3. When `&`の参照の実引数どうしが重なる, the Cytlus compiler shall その呼び出しを受理する。
4. When 値の実引数が、同じ呼び出しの`&mut`の参照の実引数の場所を読む, the Cytlus compiler shall その呼び出しを受理する（値の実引数は呼び出しの前にコピーとして評価を終える）。
5. When 実引数の中の入れ子の呼び出しが参照の実引数を持つ, the Cytlus compiler shall その入れ子の呼び出しの参照を、外側の呼び出しの排他性の判定に含めない。
6. If 1つの完全式（`let`の初期値、`return`の値、条件、式文、forの各節、代入の左辺と右辺を含む）の中で、ある呼び出しの`&mut`の参照の実引数の場所と重なる場所を、その呼び出しの実引数の外で読む・代入する・参照の実引数にする, the Cytlus compiler shall その外側の使用の位置に診断を1件出し、Cを出力しない（例: `g(x, update(&mut x))`、`update(&mut x) + x`、`x = update(&mut x)`、`a[update(&mut a)]`。呼び出し先が場所を書き換えうるので、同じ完全式の中の読み書きの結果が評価の順に左右されるため）。

### Requirement 5: 実行時の意味

**Objective:** As a Cytlus開発者, I want 参照を通した読み書きが呼び出し元の場所に効くこと, so that 値を返して代入し直さずに更新できる。

#### Acceptance Criteria
1. When 呼び出し先が`&mut T`の仮引数（またはそのfield・要素）へ代入する, the generated program shall 呼び出し元の場所の値を更新する。
2. When 呼び出し先が参照の仮引数を読む, the generated program shall その時点の呼び出し元の場所の値を返す。
3. When 参照の仮引数を値の仮引数・`let`の初期値・`return`の値へ渡す, the generated program shall 参照先の値のコピーを渡す。
4. When 参照の実引数を評価する, the generated program shall 既存の評価順序の規則（実引数を左から各1回、場所の中は配列の式→添字の順）に従って場所を評価し、実行時の添字を既存の境界検査の規則で検査してから呼び出す。
5. If 参照の実引数の場所の実行時の添字が範囲外である, the generated program shall 既存の停止の入口で止まり、その後の添字・実引数を評価せず、呼び出しを行わない。
6. When 呼び出し先が参照の仮引数の配列の要素を添字で読み書きする, the generated program shall 既存の境界検査の規則（整数定数式の範囲外はcompile時の誤り、実行時の範囲外は停止）を参照先の配列の長さで適用する。
7. When `&mut`の参照の仮引数を同じかより弱い権限で別の呼び出しへ渡す, the generated program shall 元の呼び出し元の場所を同じく読み書きする。
8. When 再帰する関数が参照の仮引数を受け取る, the generated program shall 呼び出しごとに、その呼び出しで渡された場所を読み書きする。
9. When `defer`した処理が参照の実引数を持つ呼び出しや参照の仮引数への代入を含む, the generated program shall 既存の`defer`の規則に従い、その処理を実行する時点で場所を評価し、`return`では戻り値を評価した後に実行する。
10. The generated program shall hostedと`--freestanding`で同じ意味を持つ。

### Requirement 6: 互換性

**Objective:** As a Cytlus開発者, I want 参照を使わないprogramが変わらないこと, so that 導入で既存の動作や生成Cが変わらない。

#### Acceptance Criteria
1. When 参照の型も前置の`&`も含まない入力をcompileする, the Cytlus compiler shall 従来と同じ受理・診断・C出力を返す。
2. The Cytlus compiler shall 二項の`&`（bit積）と論理の`&&`の受理・型・生成Cを変えない。

### Requirement 7: 利用手順

**Objective:** As a Cytlus開発者, I want 参照の規則を知ること, so that 参照を正しく使える。

#### Acceptance Criteria
1. The project documentation shall 参照の仮引数・参照の実引数・呼び出し先での読み書きの規則と、仮引数は不変という規則の例外（`&mut T`の参照先の更新）を、例とともに説明する。
2. The project documentation shall 参照を書けない位置（戻り値・変数・field・要素・参照の参照・外部Cとの境界）と、その理由（参照が呼び出しの外へ出ないこと）を説明する。
3. The project documentation shall 排他性の規則（4.1と4.6）と「重なる」の判定を、受理される・拒否される呼び出しの例とともに説明する。
4. The project documentation shall 外部Cとの境界の参照とCからの`NULL`の扱いが未決定であることを説明し、提供する機能として説明しない。

### Requirement 8: 検証

**Objective:** As a Cytlus開発者, I want 参照を実際のcompilerで確かめること, so that 誤った別名や更新の漏れを検出できる。

#### Acceptance Criteria
1. When 診断を検証する, the project validation shall 1.2〜1.4・2.2〜2.6・2.9・3.3・3.4・4.1・4.6の各入力で、診断の位置・件数・C不出力を確認する。
2. When 受理を検証する, the project validation shall 1.1・1.5・2.1・2.7・2.8・3.1・3.2・4.2〜4.5の各入力が受理されることを確認する。
3. When 実行を検証する, the project validation shall 5.1〜5.9の各規則を、更新後の値と実行の順序を記録する出力で、scalar・struct・固定長配列・field・要素の参照、module越しの呼び出し、再帰、`defer`の中の参照について確認する。
4. When 実行の検証を行う, the project validation shall 5.xの実行のcaseを、gcc/clang×C99/C11/C17/C23×O0/O2の16構成で、hostedとfreestandingの両方で実行する。
5. When 互換性を検証する, the project validation shall 既存のsnapshotが変わらないことと、既存の全E2Eの終了コードと標準出力が変わらないことを確認する。
6. When featureの検証を完了として記録する, the project validation shall 既存の標準検証を成功させ、対象revision・compiler version・完全command・stdout/stderr・終了コードと各構成の結果を保存する。
