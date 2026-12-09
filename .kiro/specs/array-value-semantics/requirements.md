# Requirements Document

## Project Description (Input)

**誰が困っているか**: Cyanで固定長配列を値として扱うsourceを書く利用者と、生成Cを標準Cとしてコンパイルする利用者。

**現状**: Cの配列は値として代入も初期化もできない。`binding-mutability-and-assignment`は配列型の代入先（`xs = ys`、`xs = [2]`、`arrays.values[0] = [4]`）を未対応として暫定的に拒否している（同spec要件3.8）。配列リテラル以外の配列型の式（変数、配列型field、多次元配列の行）を初期値、配列リテラルの要素、structリテラルのfieldに書く形（`let zs = ys;`、`let v = b.values;`、`let row = m[0];`、`[ys, ys]`、`Box { values: ys }`）は、診断されずに不正なCを生成する。

**何を変えるか**: 配列を値としてコピーする意味と、そのC表現を定める。代入、初期値、配列リテラルの要素、structリテラルのfieldに配列型の値を書く形を、標準Cとしてコンパイルできるようにする。そのうえで要件3.8の暫定拒否を撤去し、配列型の代入先も他の代入先と同じroot bindingの可変性規則に従わせる。

**制約**:
- 不変localには`const`が付くため、宣言後の`memcpy`では初期化できない。C表現はこの`const`宣言と両立する形を選ぶ（`binding-mutability-and-assignment` design Revalidation Triggers、roadmap seam 5）。
- 配列parameterは`array-parameter-semantics`が所有し、本specの表現を使う。配列returnの担当specは未決定で、本specの対象外とする（Boundary Context参照）。

## Introduction

Cyanの固定長配列を、structと同じく値として扱えるようにする。配列型の値を別の場所へ書くと、その場所は元の値の独立したコピーを持つ。この規則を初期値、代入、配列リテラルの要素、structリテラルのfieldのすべてに適用する。いま診断されずに不正なCへ流れている形は、標準Cとしてコンパイルできる形で生成する。`binding-mutability-and-assignment`が置いた配列型代入の暫定拒否は撤去し、配列型の代入先も他の代入先と同じ可変性規則で判定する。

## Boundary Context

- **In scope**: 配列型の値のコピーの意味。配列リテラル以外の配列型の式（local binding、配列型field、多次元配列の行、関数呼び出しの結果が持つ配列型field）を、`let`の初期値、代入値、配列リテラルの要素、structリテラルのfieldに書く形。配列型の代入先（binding自身、配列型field、多次元配列の行）の受理と可変性判定。配列型の代入における評価順序。これらを含む生成Cの妥当性と、不変localの変更不能宣言の維持
- **Out of scope**: 配列parameter（`array-parameter-semantics`）、配列return（担当specは未決定。`array-parameter-semantics`のbriefが含めるかどうかを人間判断待ちとしている。本specはこの判断を先取りせず、既存の暫定拒否を維持する）、値としての`if`、配列同士の比較、slice・参照・alias・所有権、bounds check、配列長の上限（`target-array-length-limits`）、配列リテラルとstructリテラルの要素の評価順序、配列型でない代入の評価順序（いずれも`expression-evaluation-order`）
- **Adjacent expectations**: `binding-mutability-and-assignment`の要件3.8（配列全体の代入の暫定拒否）は本specの完了をもって撤去する。同specの要件2.1、3.1、3.2にある「配列型でない」という限定は、本specの要件3が配列型の代入先について置き換える。承認済み文書の原文は書き換えず、読み替えをroadmapのSuperseded Ownershipへ記録する。評価順序は steering の`EO-ASSIGN-ORDER`（2026-09-15承認）に従う
- **既に成立している形**: 配列型fieldを含むstruct全体のコピー（`let b2 = b;`、`b = c;`）は現在も受理され、標準Cとして正しくコピーされる。本specはこの挙動を変えず、配列単体のコピーを同じ意味に揃える

## Requirements

### Requirement 1: 配列値のコピーの意味

**Objective:** As a Cyanを書く開発者, I want 配列を別の場所へ書いたときに独立したコピーが作られること, so that structと同じ感覚で配列を値として扱える

#### Acceptance Criteria

1. When 配列型の値を格納先（local binding、配列型field、多次元配列の行、配列リテラルの要素、structリテラルのfield）へ初期化または代入した, the Cyan Compiler shall 格納先がコピー元と同じ長さの全要素を、入れ子の全次元を含めて同じ値で持つ実行結果を生成する
2. When コピー元と異なる格納場所へコピーした後で格納先の要素を更新した, the Cyan Compiler shall コピー元の値を変えない実行結果を生成する
3. When コピー元と異なる格納場所へコピーした後でコピー元の要素を更新した, the Cyan Compiler shall 格納先の値を変えない実行結果を生成する
4. When 要素型がstructの配列、または配列型fieldを含むstructをコピー元と異なる格納場所へコピーした, the Cyan Compiler shall 内側に含まれる配列もコピー元から独立した値として扱う

### Requirement 2: 配列型の値を書ける位置

**Objective:** As a Cyanを書く開発者, I want 配列リテラル以外の配列型の式を初期値やリテラルの中に書くこと, so that 既存の配列から新しい値を組み立てられる

#### Acceptance Criteria

1. When 配列リテラル以外の配列型の式を、型の一致する`let`の初期値に書いた, the Cyan Compiler shall その宣言を受理し、要件1のコピーとして生成する
2. When 配列リテラル以外の配列型の式を、要素型の一致する配列リテラルの要素に書いた, the Cyan Compiler shall その配列リテラルを受理し、その要素を要件1のコピーとして生成する
3. When 配列リテラル以外の配列型の式を、型の一致するstructリテラルのfieldに書いた, the Cyan Compiler shall そのstructリテラルを受理し、そのfieldを要件1のコピーとして生成する
4. When 型注釈のない`let`の初期値が配列型の式である, the Cyan Compiler shall 既存の型推論規則が決めるbindingの型を変えない
5. If コピー元とコピー先で要素型または長さが一致しない, the Cyan Compiler shall 既存の型不一致診断を報告し、C sourceを出力しない
6. When 同じ配列型の式が1つの配列リテラルまたはstructリテラルの中に複数回現れた, the Cyan Compiler shall 各出現を互いに独立したコピーとして生成する

### Requirement 3: 配列型の代入先

**Objective:** As a Cyanを書く開発者, I want 変更可能な配列をまるごと置き換えること, so that 要素を1つずつ書き換えずに配列の状態を更新できる

#### Acceptance Criteria

1. When 変更可能bindingをrootとする配列型の代入先（binding自身、配列型field、多次元配列の行）へ型の合う配列値を代入した, the Cyan Compiler shall その代入を受理する
2. If 不変bindingをrootとする配列型の代入先へ代入した, the Cyan Compiler shall 配列型でない代入先と同じ不変bindingの診断を代入先へ報告する
3. If function parameterをrootとする配列型の代入先へ代入した, the Cyan Compiler shall 配列型でない代入先と同じparameter不変の診断を代入先へ報告する
4. The Cyan Compiler shall 配列全体の代入が未対応であることを示す診断を報告しない
5. If 配列型の代入先で名前、field、indexの解決が既に失敗している, the Cyan Compiler shall その原因診断に加えて可変性の派生診断を報告しない
6. If 配列型の代入先と代入値の型が一致しない, the Cyan Compiler shall 既存の型不一致診断を報告し、可変性の診断とは独立した原因として扱う

### Requirement 4: 配列型の代入の評価

**Objective:** As a Cyanを書く開発者, I want 配列の代入が右辺を読み終えてから書き込まれること, so that 自分自身の要素を使った並べ替えや自己代入が期待どおりに動く

#### Acceptance Criteria

1. When 配列型の代入を実行した, the Cyan Compiler shall 右辺の値をすべて評価し終えてから代入先を変更する実行結果を生成する。右辺が代入先自身またはその一部を読む場合も含む（`xs = [xs[1], xs[0]]`は2要素を入れ替え、`m[0] = m[0]`は`m[0]`を変えない）
2. When 配列型の代入を実行した, the Cyan Compiler shall 添字を含む左辺の場所を右辺より先に評価する
3. When 配列型の代入を実行した, the Cyan Compiler shall 左辺の場所と右辺をそれぞれちょうど1回評価する
4. When 配列型の値で`let`、配列リテラルの要素、structリテラルのfieldを初期化した, the Cyan Compiler shall コピー元の式をちょうど1回評価する

### Requirement 5: 生成Cの妥当性

**Objective:** As a 生成Cをコンパイルする開発者, I want 配列値を含むsourceから標準Cとして通るCが出ること, so that Cコンパイラのエラーで初めて問題に気づく事態を避けられる

#### Acceptance Criteria

1. When 配列型の値を含むsourceを診断なしで受理した, the Cyan Compiler shall 標準C99以降としてコンパイルできるC sourceを出力する
2. When 不変なlocal bindingを配列リテラル以外の配列型の式で初期化した, the Cyan Compiler shall そのbindingの要素をC側から変更できない宣言を出力する
3. When 配列リテラル以外の配列型の式を含むstructリテラルで不変なlocal bindingを初期化した, the Cyan Compiler shall そのbindingのfieldと要素をC側から変更できない宣言を出力する

### Requirement 6: 既存sourceと隣接機能の境界

**Objective:** As a Cyanプロジェクトの保守者, I want 配列値の導入による変更範囲を限定すること, so that 既存の受理結果と後続specの責任範囲を区別できる

#### Acceptance Criteria

1. When 既存sourceが配列リテラルだけで配列を初期化する, the Cyan Compiler shall その初期化の受理結果と実行結果を変えない。同じsource内で本specが受理・診断を変える箇所（要件2、要件3の対象）は除く
2. When 既存sourceが配列型fieldを含むstruct全体をコピーする, the Cyan Compiler shall そのコピーの受理結果と実行結果を変えない。同じsource内で本specが受理・診断を変える箇所（要件2、要件3の対象）は除く
3. The Cyan Compiler shall 配列parameter、配列return、値としての`if`、配列同士の比較に対する既存の診断を変更しない
4. The Cyan Compiler shall 配列リテラルとstructリテラルの要素の評価順序、および配列型でない代入の評価順序を、この機能の完了条件に含めない
5. The Cyan Compiler shall slice、参照、alias、所有権、bounds checkの新しい規則を、この機能の完了条件に含めない
