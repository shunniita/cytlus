# Design Document

## Overview

**Purpose**: Cyanの固定長配列を、structと同じく値としてコピーできるようにする。配列型の値を初期値、代入値、配列リテラルの要素、structリテラルのfieldに書いた場合、その格納先はコピー元から独立したコピーを持つ。
**Users**: Cyanで配列を扱うsourceを書く開発者と、生成Cを標準Cとしてコンパイルする開発者。
**Impact**: 現在は、配列リテラル以外の配列型の値を初期値やリテラルの中に書くと、診断なしに不正なCが出る。配列型の代入は、`binding-mutability-and-assignment`の要件3.8（D7）が暫定的に拒否している。本設計は、固定長配列のC表現をstruct wrapperへ変える。これにより、上の形の生成Cを標準Cとしてコンパイルできるようにし、D7を撤去する。

### Goals

- 要件2・3の対象となるすべての書き方について、C99以降の標準Cとしてコンパイルできるコードを生成する（5.1）
- 不変localを、配列リテラル以外の配列値で初期化しても、`const`宣言を保つ（5.2、5.3）
- 配列型の代入で、右辺の評価を終えてから書き込む（4.1）。左辺の場所を、添字を左から順に確定してから、右辺より先に評価する（4.2）
- 関数呼出しの結果からの読み取りを、C99の寿命制約に触れない形で生成する（1.1、2.1、5.1）
- D7を撤去し、配列型の代入先も既存の可変性規則で判定する（3.1〜3.6）

### Non-Goals

- 配列parameter、配列return、値としての`if`、配列同士の比較の受理
- 配列リテラル・structリテラルの要素の評価順序、配列型でない代入の評価順序（`expression-evaluation-order`）
- slice、参照、alias、所有権、bounds check、配列長の上限
- 生成Cの字面の保存。受理結果と実行結果だけを保存する（6.1、6.2）

## Boundary Commitments

### This Spec Owns

- Cyanの固定長配列型のC表現。配列型1層ごとに1つのstruct wrapper、その型名、要素member名
- 型定義（structとwrapper）のC出力順
- 配列型の代入の意味（右辺の評価後に書き込む）と、代入の評価順序（代入先の添字を左から順に確定し、その後で右辺を評価する）
- 配列型の代入の計画（`ArrayAssignPlan`）と、それを`ValidatedProgram`から引く経路
- 関数呼出しの結果を起点とするアクセス列の生成形（`CallResultPlan`）。C99の寿命制約を避けるため、要素の型によらず一時変数で受ける
- D7の撤去と、それに伴うsemanticテストの書き換え
- 配列全体の代入を「未対応」と書いている利用者向け文書の更新

### Out of Boundary

- 配列parameterと配列returnの受理。`collect_params`と`collect_globals`の未対応診断は変更しない
- 値としての`if`、配列同士の`==`に対する既存の拒否
- 配列リテラル・structリテラルの要素の評価順序、配列型でない代入の評価順序、代入先の外にある添字同士の評価順序（`let r = m[f()][g()];`の`f()`と`g()`など。`expression-evaluation-order`が所有する）
- 配列型でない代入への順序保証の追加。`xs[i] = v`のような要素代入も、添字のwrapper表現と、添字・右辺の中にある呼出し結果のアクセス変換は共通に適用する
- parser、AST、型の解決規則、型推論規則

### Allowed Dependencies

- semantic analysis（`src/semantic.rs`、`src/semantic/typing.rs`）の既存の型付け結果、`AssignTarget`、`BindingOrigin`
- `src/struct_graph.rs`の循環検査とstruct順序
- `src/cnames.rs`の`NameRegistry`。コンパイラ導入識別子は、すべてここから割り当てる
- Codegenは`ValidatedProgram`の公開経路だけを読む。semanticの内部表を直接読まない
- 新しい外部crateと新しいCヘッダを追加しない

### Revalidation Triggers

- **`c-target-name-safety`**: wrapper型名、member名、ポインタの一時変数を追加し、既存の値一時変数を呼出し結果にも使う。一時変数は既存の割当てフェーズに統合し、wrapper型名とmember名だけを既存の割当ての後に追加する。新しい一時変数が必要なsourceでは従来の番号が変わりうる。識別子の安全性と決定性を同specのテスト群で再確認する。
- **`binding-mutability-and-assignment`**: 要件3.8を撤去し、要件2.1、3.1、3.2の「配列型でない」という限定を本specの要件3が置き換える。承認済み文書は書き換えず、roadmapのSuperseded Ownershipへ読み替えを記録する。`binding-mutability-and-assignment`の要件5.3（変更不能宣言）は、`const`付きのwrapperで引き続き満たす。
- **`array-parameter-semantics`**: 配列型はwrapperとして値渡しできる。コピーの意味で渡すならwrapperの値渡しを、読み取り専用viewの意味で渡すならwrapperへのconstポインタを使う。どちらを選んでも、本specのwrapper型名を使う。
- **配列return（担当未決定）**: wrapperは値として返せる。担当specが決まったら、この表現を前提にできるか確認する。
- **`expression-evaluation-order`**: 配列型でない添字代入や、代入先の外にある添字同士に順序を与える際は、本specのanchorの形（順序付けの要る添字アクセスごとにポインタの一時変数で確定する）と判定条件を使えるか確認する。配列リテラルの要素に順序を与える際は、初期化子リスト内では順序を強制できない（C11 §6.7.9p23）ことを前提にする。関数呼出しの結果は本specが一時変数で受けるので、同specはその一時変数の設定位置を順序の起点として扱える。
- **将来のbounds check、C ABI公開、`target-array-length-limits`**: 添字の出力は`.cyan_items[index]`の1箇所に集まる。C ABIへ配列を公開する場合は、wrapperの末尾paddingが観測可能になる。

## Architecture

### Existing Architecture Analysis

- semanticは、宣言位置を鍵にした型表と、演算位置を鍵にした計画表（`ArithmeticTable`、`CastTable`）を作る。Codegenは`ValidatedProgram`越しにそれを引き、式の型は持たない。
- `c_declarator`は配列層を剥がし、名前の後ろに`[N]`を並べる。配列の値を扱うのは、初期化子の文脈の`generate_initializer`だけである。
- 一時変数は`CNames`が関数ごとに割り当て、関数本体の先頭で宣言する。
- struct定義の出力順は`struct_graph`が決め、配列fieldを通した包含も考慮する。

### Architecture Pattern & Boundary Map

```mermaid
graph TB
    Typing[typing assignment] --> AssignTable[ArrayAssignmentTable]
    Access[typing member and index] --> CallTable[CallResultTable]
    CallTable --> Model
    StructGraph[struct graph] --> DefOrder[type definition order]
    DeclTypes[declaration types] --> DefOrder
    AssignTable --> Model[SemanticModel]
    DefOrder --> Model
    Model --> Validated[ValidatedProgram]
    Validated --> Names[CNames]
    Validated --> Codegen[CodeGenerator]
    Names --> Codegen
```

**Architecture Integration**:

- Selected pattern: 既存の「semanticが計画を位置で記録し、CNamesが名前を配り、Codegenは読むだけ」を踏襲する
- Domain boundaries:
  - 意味（どの代入が配列型で、順序付けが要るか）はsemanticが決める
  - 名前はCNamesが配る
  - Cの字面はCodegenが組み立てる
- Existing patterns preserved: 位置鍵の計画表、`ValidatedProgram`の単一構築経路、registry経由の命名、関数先頭の一時変数宣言
- New components rationale:
  - `ArrayAssignmentTable`: Codegenが配列型の代入と、その代入先で順序付けの要る添字を識別するため
  - `CallResultTable`: Codegenが関数呼出しの結果を起点とするアクセス列を識別するため
  - 型定義順: wrapperとstructの依存を解くため
- Steering compliance: C99以降の標準C、外部crateなし、`EO-ASSIGN-ORDER`、一時変数は順序を観測できる箇所だけ

### Technology Stack

| Layer | Choice / Version | Role in Feature | Notes |
|-------|------------------|-----------------|-------|
| Compiler | Rust（既存crate構成） | semantic・命名・Codegenの変更 | 新規crateなし |
| Target | 標準C99以降 | struct wrapper、コンマ演算子 | 新規ヘッダなし。新たにcompound literalを導入しない |
| Verification | gcc / clang（CI: GCC 14、Clang 18） | E2Eでの実行確認 | 新規ケースはC99でも実行する |

## C表現

### 型

Cyanの固定長配列型は、配列層ごとに1つのstruct wrapperになる。

| Cyan | C |
|------|---|
| `[i32; 3]` | `typedef struct cyan_array_i32_3 { i32 cyan_items[3]; } cyan_array_i32_3;` |
| `[[i32; 3]; 2]` | 上記に加えて `typedef struct cyan_array_i32_2x3 { cyan_array_i32_3 cyan_items[2]; } cyan_array_i32_2x3;` |
| `[Point; 2]` | `typedef struct cyan_array_Point_2 { Point cyan_items[2]; } cyan_array_Point_2;` |

- **型名の候補**: `cyan_array_{base}_{dims}`。
  - `base`は、最内の要素型の名前である。スカラならpreludeの型名、structならCyan上の名前を使う。
  - `dims`は、外側から内側への長さを`x`でつないだものである。
  - 最終的な名前は`NameRegistry`が割り当てる。候補が既存の名前と衝突した場合や63文字を超えた場合は、registryの既存規則で接尾辞を付ける。
- **member名**: `cyan_items`を候補とし、registryから`NamePosition::Member`で1つ割り当てる。すべてのwrapperで共有する。
- **const**: `const cyan_array_i32_3 xs`の要素は、C側から変更できない。これで5.2・5.3を満たす。

### 式と文

| Cyan | 生成C |
|------|-------|
| `let xs: [i32; 2] = [1, 2];` | `const cyan_array_i32_2 xs = { { 1, 2 } };` |
| `let m: [[i32; 2]; 2] = [[1, 2], [3, 4]];` | `const cyan_array_i32_2x2 m = { { { { 1, 2 } }, { { 3, 4 } } } };` |
| `let zs = ys;` | `const cyan_array_i32_2 zs = ys;` |
| `let v = make().values;` | `const cyan_array_i32_2 v = (cyan_temp0 = make(), cyan_temp0.values);` |
| `let r = make().grid[index()];` | `const cyan_array_i32_2 r = (cyan_temp0 = make(), cyan_temp0.grid.cyan_items[index()]);` |
| `let row = m[0];` | `const cyan_array_i32_2 row = m.cyan_items[0];` |
| `[ys, ys]` | `{ { ys, ys } }` |
| `Box { values: ys }` | `(Box){ .values = ys }` |
| `xs[i]` | `xs.cyan_items[i]` |
| `xs = ys;` | `xs = ys;` |
| `xs = [xs[1], xs[0]];` | `cyan_temp0.cyan_items[0] = xs.cyan_items[1], cyan_temp0.cyan_items[1] = xs.cyan_items[0], xs = cyan_temp0;` |
| `m = [[1, 2], row];` | `cyan_temp0.cyan_items[0].cyan_items[0] = 1, cyan_temp0.cyan_items[0].cyan_items[1] = 2, cyan_temp0.cyan_items[1] = row, m = cyan_temp0;` |
| `m[f()] = row;` | `cyan_temp0 = &m.cyan_items[f()], *cyan_temp0 = row;` |
| `m3[f()][g()] = row;` | `cyan_temp0 = &m3.cyan_items[f()], cyan_temp1 = &(*cyan_temp0).cyan_items[g()], *cyan_temp1 = row;` |
| `ps[f()].values = ys;` | `cyan_temp0 = &ps.cyan_items[f()], (*cyan_temp0).values = ys;` |
| `m[pick().i] = make().values;` | `p = &m.cyan_items[(ti = pick(), ti.i)], *p = (tv = make(), tv.values);` |

表の一時変数は説明用の名前であり、実際にはすべて`CNames`が割り当てる。`p`は行wrapperへのポインタ、`ti`と`tv`はそれぞれの戻り値struct型の値である。関数自体が配列を返す形は、引き続き受理しない。

- 配列リテラルは、どの文脈でも中身を`{ { e1, …, en } }`として出す。外側の波括弧はwrapper、内側は`cyan_items`である。
- 配列リテラルが代入の右辺にある場合だけ、初期化子ではなく、一時変数への要素ごとの代入として組み立てる。入れ子の配列リテラルの要素は同じ規則で内側へ降り、それ以外の要素は値ごと代入する。全要素を組み立ててから、一時変数を代入先へコピーする。compound literalは使わない。compound literalの寿命は囲むブロックの終わりまで続き（C99 §6.5.2.5p6）、`-O0`では代入文の数だけ領域が積み上がるからである（research.md「一時領域の比較」）。要素は左から順に評価される。これは配列リテラルの要素の順序を新たに約束するものではない（6.4）。配列リテラルは期待型が`Array`の場合だけ型付けできる。初期化子の外では配列型代入の右辺だけがこれに該当し、配列parameter・配列return・値としての`if`は既存の診断が拒否する。`[1, 2][0]`や単独の`[1, 2];`も配列literalへの期待型がないため受理しない。`Box { values: [1, 2] }.values`のliteralにはfieldの期待型が届くが、C生成はstructの初期化子経由になる。この境界を変えるspecでは、literalの型記録と一般式としての生成を再検討する。
- 場所から場所へのコピーは、Cの代入・初期化そのものである。一時領域は要らない。

### 重なりの不変条件

Cyanには参照・alias・unionがない。同じ配列型の2つの場所は、完全に同じ場所か、互いに重ならないかのどちらかになる。

- 完全に同じ場所への代入（`m[0] = m[0]`）は、C11 §6.5.16.1p3により定義された動作である。
- 配列リテラルを右辺とする代入では、組み立て用の一時変数は代入先と別のオブジェクトである。代入先を読む要素（`xs[1]`、`xs[0]`）は、代入先への書込みより前に評価を終える。一時変数は同じ文の中で他の用途と共有しない（「一時変数の共有と領域の上限」）。

この不変条件により、4.1は代入そのものの意味で満たされる。

### 代入先の評価順序（4.2、4.3）

配列型の代入先の中で、整数リテラルでも識別子でもない添字を「順序付けの要る添字」と呼ぶ。代入先は、次の順に評価する。

1. 順序付けの要る添字を持つ添字アクセスを、ソース上の左（外側の配列）から順に1つずつ確定する。k番目の添字アクセスは、その結果を指すポインタの一時変数`t_k`へ`t_k = &…`として退避する。k番目の式の中で、k−1番目までに確定した部分は`(*t_{k-1})`として書く。
2. すべての添字を確定した後に、右辺を評価して、最後の一時変数を起点とする場所へ書き込む。

順序付けの要る添字がなければ、`place = value`をそのまま出す。

- 一時変数の型は、その添字アクセスの結果の型へのポインタである。結果がwrapperのこともstructのこともある（`ps[f()].values`では`Point`）。
- 各添字の式、右辺の式は、生成Cにそれぞれ1回だけ現れる（4.3）。
- 一時変数の設定はコンマ演算子で順序付くので、添字同士も`EO-POLICY`の左から右の順に評価される。`m3[f()][g()] = row`は、`f()`、`g()`、`row`の順に評価される。
- 整数リテラルと識別子の添字は退避しない。Cyanの関数は呼出し側のlocalを変えられないので、これらの値は他の部分式の評価に影響されない。
- anchorの対象は、bindingから代入先へ至るfield・添字アクセスの主経路だけである。添字式の内部は主経路に含めない。`m[indices[f()]] = row`のanchorは`m[indices[f()]]`だけである。
- 主経路のrootはbindingだが、添字の内部には関数呼出しの結果が現れる。`m[pick().i] = make().values`では、左辺のanchorを設定する式の中で`pick().i`の`CallResultPlan`を描画し、最後の書込みの右辺で`make().values`の計画を描画する。2種類の計画は排他的ではなく、式の包含関係に従って合成する。

### 関数呼出しの結果からの読み取り（1.1、2.1、5.1）

C99では、関数呼出しの結果に次の順序点より後でアクセスすると、未定義動作になる（§6.5.2.2p5）。

- 添字の評価（`make().grid[index()]`の`index()`の呼出し）が間に入る場合や、同じ式の別の呼出しと評価が交互になる場合（`make().x + g()`）に、この制約に触れる。
- 要素がwrapperでも、この制約は変わらない（WG14 N1253）。C11は一時オブジェクトの寿命（§6.2.4p8）でこれを改めたが、本specの下限はC99である。

そこで、関数呼出しの結果を起点とするfield・添字のアクセス列は、要素の型によらずすべて、次の形で出す。

- `(t = call, t.field…)`
- `t`は、呼出しの戻り値の型（struct）の一時変数である。
- アクセス列の中の`call`を`t`に置き換えるので、呼出しの結果そのものへのアクセスは残らない。
- 呼出しは1回だけ評価される（4.4）。
- 関数先頭へ移すのは宣言だけで、設定式は元の式の位置に置く。短絡で未評価の枝は呼び出さず、ループでは到達するたびに設定し、再帰呼出しでは別の関数activationの変数を使う。どの変数を使うかは、次節の共有規則で決める。

呼出しの結果を丸ごと使う形（`let b = make();`、`return make();`）は、アクセスを伴わないので変えない。既存のcorpusには、呼出しの結果を起点とするアクセス列がない。そのため、この規則で既存のsnapshotは変わらない（2026-09-26確認）。

### 一時変数の共有と領域の上限

本specが導入する一時変数は3種類ある。代入先のanchorを指すポインタ、関数呼出しの結果を受ける値、配列リテラルを組み立てる値である。これらは、呼出し位置ごとに別の変数を作らず、次の規則で共有する。

- **完全式**: 次をそれぞれ1つの完全式とする。
  - `let`の初期化式
  - `return`の値
  - `while`と`if`の条件式
  - 上記以外の式文（`Statement::Expression`）の式全体
- **文としての`if`**: 既存のASTでは、文としての`if`も`Statement::Expression`の中の`Expression::If`であり、内部に文を持つ（`src/ast.rs`）。この`if`全体は完全式に数えない。条件式を1つの完全式とし、各分岐の中の文からは同じ規則で再帰的に完全式を取り出す。`else if`も同様である。`while`の本体も、本体の中の文から再帰的に取り出す。
- **所属**: 上記の規則で取り出した完全式は、ほかの完全式を含まない。値としての`if`は拒否されるので、`if`以外の式が文を含むことはない。そのため、一時変数の鍵は、それを含む完全式ちょうど1つに、spanの包含で対応付けられる。
- **slot**: 関数ごとに、一時変数の種類（`CTempType`）と、同じ完全式の中でその種類が現れた順番`k`の組を1つのslotとする。完全式の中のk番目の一時変数は、slot `(種類, k)`の変数を使う。
- **安全性**: 一時変数の値は、設定した完全式の中で読み終える。完全式の終わりは順序点であり、次の完全式の評価は前の完全式の評価と重ならない。同じ完全式の中では、同じ種類でも番号の異なる別の変数を使う。そのため、入れ子の呼出し（`make(pick().i).values`）や、同じ式に並ぶ2つの呼出し結果が、互いの値を上書きしない。
- **上限**: 型`T`の一時変数の個数は、その関数の中で「1つの完全式が同時に使う`T`の一時変数の最大数」に等しい。文の数、呼出し位置の数、ループの反復回数には比例しない。この上限は生成Cの構造で決まり、Cコンパイラの最適化に依存しない。
- **戻り値の領域**: 呼出し結果の一時変数とは別に、Cコンパイラが戻り値の受け渡し領域を確保することがある。これは一時変数を導入する前の生成Cにもあるコストで、本specの上限の対象外である。clangの`-O0`では、戻り値の領域と一時変数の両方が確保される。そのため、関数全体で型ごとに一時変数1つ分（slotの数だけ）増える。

既存の算術・bitwise・浮動小数除算の一時変数（スカラ）は、この共有規則の対象外で、従来どおり演算位置ごとに割り当てる。

## File Structure Plan

### Modified Files

- `src/types.rs` — `ArrayAssignPlan`、`PlaceAnchor`、`CallResultPlan`、`TypeDefinition`を追加する
- `src/semantic/typing.rs`
  - `check_place_update`からD7を削除する
  - `type_assign`で、配列型の代入の計画（順序付けの要る添字アクセスの列を含む）を記録する
  - field・添字アクセスの型付けで、関数呼出しの結果を起点とするアクセス列を記録する
  - `ArrayAssignmentTable`と`CallResultTable`を追加する
- `src/semantic/scopes.rs` — 型付け済みrootの型を、診断を発生させずに読む`resolved_binding_type`を追加する
- `src/semantic.rs`
  - `analyze_bodies`の戻り値に`ArrayAssignmentTable`と`CallResultTable`を加える
  - `SemanticModel`の`struct_emission_order`を`type_definitions`へ置き換える
  - D7の3テストを、ArrayAssignmentRecorderのValidationの期待へ書き換える
- `src/struct_graph.rs` — `definition_order`を追加する。struct順序と配列型の集合から、structとwrapperを合わせた出力順を返す
- `src/validated.rs` — `struct_emission_order`を削除し、`type_definitions`、`array_assignment_at`、`array_assignment_sites`、`call_result_at`、`call_result_sites`を追加する
- `src/cnames.rs`
  - wrapper型名とmember名を割り当てる
  - 一時変数の宣言型を、値とポインタの2種へ分ける
  - 順序付けの要る添字アクセス（ポインタ）と、関数呼出しの結果（値）に一時変数を割り当てる
- `src/codegen.rs`
  - `c_declarator`・`c_base_type`をwrapper型名へ切り替える
  - 型定義を`type_definitions`の順に出す
  - wrapper定義を追加する
  - 添字を`.cyan_items[..]`にする
  - 配列リテラルを`{ { .. } }`で出す
  - 配列型の代入を生成する
  - 関数呼出しの結果を起点とするアクセス列を`(t = call, t…)`で生成する
- `src/codegen/tests.rs` — 配列を含むfixtureの期待値を更新し、C表現の単体テストを追加する
- `tests/snapshot/expected/{10_array,11_array_assign,12_loop_array,57_float_literals,59_float_division,63_expression_parentheses,74_bitwise_operators}.c` — 再生成する
- `tests/e2e/cases/78_array_value_copies.cyan` 〜 `83_array_call_result_composition.cyan` — 新規E2Eケース（Testing Strategy参照）
- `docs/LANGUAGE_SPEC.md` — 80行目と390〜391行目にある「配列全体の代入は未対応」を、配列の値コピーの説明へ置き換える
- `README.md`、`README.ja.md` — 機能表の「Whole-array assignment is not supported yet」を削除する
- `.kiro/steering/roadmap.md`
  - Specs一覧の`array-value-semantics`から「未起票」を外す
  - seam 5を解消済みにする
  - Superseded Ownershipに、`binding-mutability-and-assignment`の要件3.8、2.1、3.1、3.2の読み替えを追加する

## System Flows

```mermaid
graph TB
    Assign[assignment typed] --> IsArray{target is array}
    IsArray -- no --> Existing[existing mutability check]
    IsArray -- yes --> Mut[mutability check]
    Mut --> Rhs[rhs type check]
    Rhs --> Ok{no diagnostic}
    Ok -- yes --> Record[record ArrayAssignPlan]
    Record --> Walk[walk place from left]
    Walk --> Idx{index is literal or identifier}
    Idx -- no --> Anchor[append PlaceAnchor]
    Idx -- yes --> Walk
    Anchor --> Walk
```

- D7が消えるので、配列型の代入先も`Mut`で既存の可変性診断を受ける（3.2、3.3）。
- 計画は、代入先と右辺の型検査がともに成功した場合だけ記録する。診断が1件でもあればC生成へ進まないので、失敗時の計画は使われない。

## Requirements Traceability

| Requirement | Summary | Components | Interfaces | Flows |
|-------------|---------|------------|------------|-------|
| 1.1 | 格納先がコピー元の全要素を持つ | WrapperRepresentation、CallResultRecorder | `c_declarator`、`generate_initializer`、`CallResultPlan` | C表現、関数呼出しの結果からの読み取り |
| 1.2 | 格納先の更新がコピー元に及ばない | WrapperRepresentation | Cのstruct代入・初期化 | 重なりの不変条件 |
| 1.3 | コピー元の更新が格納先に及ばない | WrapperRepresentation | 同上 | 同上 |
| 1.4 | 内側の配列も独立する | WrapperRepresentation | wrapperを入れ子にする | C表現 |
| 2.1 | let初期値 | CodeGenerator、CallResultRecorder | `generate_initializer`、`CallResultPlan` | C表現、関数呼出しの結果からの読み取り |
| 2.2 | 配列リテラルの要素 | CodeGenerator | `generate_initializer` | C表現 |
| 2.3 | structリテラルのfield | CodeGenerator | `StructLiteral`の生成 | C表現 |
| 2.4 | 型推論を変えない | 既存の型推論（変更しない） | `resolve_let_type`は不変 | E2E 78 |
| 2.5 | 型不一致の既存診断 | 既存の型検査 | `type_assign`、`type_array_literal` | — |
| 2.6 | 各出現が独立したコピー | WrapperRepresentation | 初期化子の各要素がコピー | C表現 |
| 3.1 | 可変rootの配列型代入を受理 | ArrayAssignmentRecorder | `check_place_update` | System Flows |
| 3.2 | 不変rootの診断 | ArrayAssignmentRecorder | `check_place_update` | System Flows |
| 3.3 | parameter rootの診断 | ArrayAssignmentRecorder | `check_place_update` | System Flows |
| 3.4 | 未対応診断を出さない | ArrayAssignmentRecorder | D7の削除 | System Flows |
| 3.5 | 解決失敗時の派生診断抑止 | 既存の`type_assign` | `operand_type`の`Poisoned` | — |
| 3.6 | 型不一致の独立報告 | 既存の`type_assign` | — | — |
| 4.1 | 右辺評価後に書き込む | WrapperRepresentation | 代入の生成、配列リテラルの組み立て用一時変数 | 重なりの不変条件 |
| 4.2 | 場所を先に評価 | ArrayAssignmentRecorder、ArrayNames、WrapperRepresentation | `ArrayAssignPlan.anchors`、`temp_at` | 代入先の評価順序 |
| 4.3 | 場所と右辺を各1回 | WrapperRepresentation | 代入の生成 | 代入先の評価順序 |
| 4.4 | 初期化元を1回 | WrapperRepresentation、CallResultRecorder | `generate_initializer`、`CallResultPlan` | 関数呼出しの結果からの読み取り |
| 5.1 | C99以降でコンパイル | WrapperRepresentation、TypeDefinitionOrder、CallResultRecorder | `definition_order`、wrapper定義、`CallResultPlan` | 関数呼出しの結果からの読み取り |
| 5.2 | 不変localの変更不能宣言 | CodeGenerator | `const`付きwrapper | C表現 |
| 5.3 | struct経由でも変更不能 | CodeGenerator | `const`付きstruct | C表現 |
| 6.1 | 配列リテラル初期化の互換 | 全体 | — | Testing Strategy |
| 6.2 | structコピーの互換 | 全体 | — | Testing Strategy |
| 6.3 | 既存診断の不変 | Out of Boundary | `collect_params`等は変更しない | — |
| 6.4 | 評価順序の範囲外 | Out of Boundary | — | — |
| 6.5 | slice等の範囲外 | Out of Boundary | — | — |

## Components and Interfaces

| Component | Domain/Layer | Intent | Req Coverage | Key Dependencies | Contracts |
|-----------|--------------|--------|--------------|------------------|-----------|
| ArrayAssignmentRecorder | semantic | 配列型の代入を可変性規則へ通し、計画を記録する | 3.1–3.6, 4.2 | TypingContext (P0) | Service, State |
| CallResultRecorder | semantic | 関数呼出しの結果を起点とするアクセス列を記録する | 1.1, 2.1, 4.4, 5.1 | TypingContext (P0) | Service, State |
| TypeDefinitionOrder | semantic | structとwrapperのC出力順を決める | 5.1 | struct_graph (P0) | Service |
| ArrayNames | naming | wrapper型名、member名、一時変数を割り当てる | 4.2, 5.1 | NameRegistry (P0) | Service |
| WrapperRepresentation | codegen | 配列型・配列値・添字・代入・呼出し結果のアクセスをC表現へ写す | 1.x, 2.x, 4.1–4.4, 5.x | ValidatedProgram (P0), CNames (P0) | Service |

### semantic

#### ArrayAssignmentRecorder

| Field | Detail |
|-------|--------|
| Intent | 配列型の代入先をD7なしで既存の可変性規則へ通し、成功した代入を計画として記録する |
| Requirements | 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.2 |

**Responsibilities & Constraints**

- `check_place_update`は、代入先の型によらず、root bindingの可変性だけで判定する。
- 計画を記録するのは、代入先（左辺）が配列型であり、左右両辺の型付けに成功して型が一致した場合だけである。
- `anchors`は、代入先の主経路を左（root側）からたどり、添字が整数リテラル・識別子のどちらでもない添字アクセスを、出現順に並べたものである。添字式の内部へは降りない。空なら順序付けは要らない。

**Contracts**: Service [x] / State [x]

##### Service Interface

```rust
// src/types.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrayAssignPlan {
    /// 代入先と右辺に共通の配列型。常に`ResolvedType::Array`。
    pub ty: ResolvedType,
    /// 順序付けの要る添字アクセス。root側から出現順。空なら`place = value`。
    pub anchors: Vec<PlaceAnchor>,
    /// 右辺が配列リテラルなら、そのspan。組み立て用の一時変数の鍵になる。
    pub literal: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceAnchor {
    /// 添字アクセス式（`Expression::IndexAccess`）全体のspan。
    pub access: Span,
    /// その添字アクセスの結果の型。wrapperのこともstructのこともある。
    pub ty: ResolvedType,
}

// src/semantic/typing.rs
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct ArrayAssignmentTable {
    entries: Vec<(Span, ArrayAssignPlan)>,
}
impl ArrayAssignmentTable {
    pub(crate) fn plan_at(&self, assignment: Span) -> Option<&ArrayAssignPlan>;
    pub(crate) fn sites(&self) -> &[(Span, ArrayAssignPlan)];
}

fn place_anchors(place: &Expression, cx: &TypingContext<'_>) -> Vec<PlaceAnchor>;

// src/semantic/scopes.rs — 既存lookupを使う、診断を発生させない読み取り専用API。
impl ScopeStack {
    pub(super) fn resolved_binding_type(&self, name: &str) -> Option<&ResolvedType>;
}
```

- Preconditions: `place`は`assignment_place`が`AssignTarget::Place`と判定し、同じscope内で型付け・可変性検査に成功した配列型の式である。
- Postconditions:
  - 鍵は、代入式全体（`Expression::Assign`）のspanである。
  - 同じspanを2回記録しない。
  - `ty`は必ず配列型である。
- Invariants: 記録した位置は、`ArithmeticTable`の位置と重ならない。代入式は二項演算式ではないため。

**型を確定する手順**: `place_anchors`は、root bindingの解決済み型を読み、主経路のfieldで`StructSchema`のfield型へ、添字で`ResolvedType::Array`の要素型へ進む。その時点の型を必要なanchorへ記録する。これは型付け結果からの投影であり、`type_expression`や添字の型付けを再実行せず、診断や演算計画を増やさない。前提を満たした式で型を引けない場合は内部の不変条件違反とする。全式の型表や新しい型付きASTは導入しない。

**Implementation Notes**

- Integration: `analyze_bodies`の戻り値の組に表を加え、`SemanticModel`へ格納する。
- Validation: D7の3テストを次のように書き換える。
  - 可変で型が一致する直接代入、fieldへの代入、行への代入は受理する。
  - 不変rootは`cannot assign to immutable variable`、parameter rootは`parameters are immutable`で拒否する。
  - 長さ不一致は型不一致の1件だけを報告する。
- Risks: D7があった間は、配列型の代入先に可変性の診断を重ねなかった。撤去後は重なる。これは3.2・3.3のとおりである。

#### CallResultRecorder

| Field | Detail |
|-------|--------|
| Intent | 関数呼出しの結果を起点とするfield・添字のアクセス列を記録し、Codegenが名前付き一時変数で受けられるようにする |
| Requirements | 1.1, 2.1, 4.4, 5.1 |

**Responsibilities & Constraints**

- 記録するのは、`Expression::Call`を起点（root）とするfield・添字アクセスの連なりのうち、最も外側のアクセス式である。要素の型によらない（配列型、struct、スカラのいずれも対象）。
- 連なりの内側のアクセス式は、別に記録しない。1つの連なりに一時変数は1つである。
- 添字の中にある別の連なり（`make().grid[pick().i]`の`pick().i`）は、独立した連なりとして記録する。
- 通常の再帰的な型付けの完了順に記録する。アクセスのbaseが`Call`なら、そのbaseの型付けで既に得た戻り値型を使って計画を作る。baseがfield・添字アクセスで、その**base全体のspan**を鍵とする計画があれば、それだけを取り出して現在のアクセスのspanへ移す。これにより主経路の計画が外側へ昇格し、添字の中の別の計画は残る。ASTや呼出しを再型付けしない。

**Contracts**: Service [x] / State [x]

```rust
// src/types.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallResultPlan {
    /// 起点の関数呼出し式のspan。生成Cではこの位置を一時変数の名前に置き換える。
    pub call: Span,
    /// 関数の戻り値の型。一時変数の宣言型になる。
    pub ty: ResolvedType,
}

// src/semantic/typing.rs
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct CallResultTable {
    /// 鍵は最も外側のアクセス式のspan。
    entries: Vec<(Span, CallResultPlan)>,
}
impl CallResultTable {
    pub(crate) fn plan_at(&self, chain: Span) -> Option<&CallResultPlan>;
    pub(crate) fn sites(&self) -> &[(Span, CallResultPlan)];
}
```

- Postconditions:
  - 鍵のspanは、対応する`call`のspanを含む。
  - 同じ鍵を2回記録しない。
  - `ty`は現在の受理範囲では`ResolvedType::Struct`である。配列returnは未対応で、スカラや`Unit`の結果はfield・添字アクセスを型付けできない。
- Invariants: 1つの主経路には最大のアクセス式を鍵とする計画だけが残る。`ArrayAssignPlan`の添字の内部や別の`CallResultPlan`の添字・引数には、独立した計画が存在しうる。

#### TypeDefinitionOrder

| Field | Detail |
|-------|--------|
| Intent | structとwrapperを、Cが完全型を要求する順に並べる |
| Requirements | 5.1 |

**Responsibilities & Constraints**

- 対象の配列型は、struct fieldとlocal宣言の解決済み型に現れる全配列層である。行の型（内側の層）も値になるので含める。
- 構造的に等しい配列型は、1つのwrapperにまとめる。
- 順序の規則は次のとおりである。
  - `struct_graph::build`が返すstruct順序を保つ。
  - 各structの直前に、そのfieldが必要とするwrapperのうち未出力のものを、内側の層から置く。
  - local宣言だけに現れる配列型は、全structの後にソース出現順で置く。入れ子の型は、ここでも内側の層を先に置く。
- wrapperの要素がstructなら、そのstructは必ずwrapperより前に出力される。struct順序は配列fieldを通した包含を考慮済みであり、localだけに現れる型はすべてのstructより後に置くからである。
- 呼出し側でlocal型を宣言spanの順に整列してから`definition_order`へ渡す。型表のHashMapの列挙順には依存しない。structのfieldはschemaの宣言順にたどる。

**Contracts**: Service [x]

```rust
// src/types.rs
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeDefinition {
    Struct(StructId),
    /// 常に`ResolvedType::Array`。
    Array(ResolvedType),
}

// src/struct_graph.rs
pub(crate) fn definition_order<'t>(
    schemas: &[StructSchema],
    struct_order: &[StructId],
    local_types: impl IntoIterator<Item = &'t ResolvedType>,
) -> Vec<TypeDefinition>;
```

- Postconditions:
  - 各配列型と各structは、ちょうど1回ずつ現れる。
  - 各定義の依存先は、その定義より前にある。
  - 同じ入力には同じ順序を返す。
- `SemanticModel::struct_emission_order`と`ValidatedProgram::struct_emission_order`は削除する。既存のテストは、`type_definitions`のうち`Struct`だけを取り出す形へ移す。

### naming

#### ArrayNames（`CNames`の拡張）

| Field | Detail |
|-------|--------|
| Intent | wrapper型名、共有member名、順序付けの要る添字アクセスのポインタ一時変数、関数呼出しの結果の値一時変数を、registryから割り当てる |
| Requirements | 4.2, 5.1 |

**Contracts**: Service [x]

```rust
// src/cnames.rs
#[derive(Debug, Clone, PartialEq)]
pub enum CTempType {
    /// 値を退避する一時変数。
    Value(ResolvedType),
    /// 場所を指す一時変数。宣言は`T *name`になる。`T`はwrapperかstruct。
    PlacePointer(ResolvedType),
}

impl CNames {
    /// `ty`は配列型。`type_definitions`に現れない型を渡すとpanicする。
    pub fn array_type(&self, ty: &ResolvedType) -> &str;
    pub fn array_items(&self) -> &str;
    pub fn temps_of(&self, function: Span) -> &[(String, CTempType)];
    // temp_at は変更なし。鍵は、既存の演算位置に加えて、
    // PlaceAnchor.access、ArrayAssignPlan.literal、CallResultTable の鍵（アクセス列のspan）。
    // 新しい3種の鍵は、共有規則により複数の鍵が同じ名前を返しうる。
}
```

- Preconditions: 新しい一時変数は、既存の一時変数の割当てフェーズで、その関数の既存の演算用一時変数の後に割り当てる。wrapper型名と共有member名は、既存のすべての割当て（source名、cast、arithmetic、float、trap、一時変数、bitwise）が終わった後に割り当てる。
- Postconditions:
  - 型名の候補は`cyan_array_`で、member名の候補は`cyan_items`で始まる。どちらも`NamePosition::FileScope`と`Member`でregistryが割り当てる。
  - 既存の演算用一時変数は、従来どおり演算位置ごとに、`(span.start, Reverse(span.end))`順に振る。
  - 新しい3種は、「一時変数の共有と領域の上限」のslotごとに1つの名前を割り当てる。関数内の完全式をソース順に走査し、初めて使われた順にslotへ名前を振る。各鍵は、その完全式の中での種類ごとの出現順`(span.start, Reverse(span.end))`でslotへ対応付ける。
  - 番号はプログラム全体で通し番号とする。新しい計画を含まない入力の一時変数名は変わらない。新しい計画を含む関数でも、既存の演算用一時変数の番号は、その関数より前の関数に新しいslotがなければ変わらない。番号の変化は受理結果・実行結果の変更ではない。
- Implementation Notes: `many_temps_keep_portable_bounded_names`など、一時変数のテストは宣言型の表現だけを追従させる。

### codegen

#### WrapperRepresentation（`CodeGenerator`の変更）

| Field | Detail |
|-------|--------|
| Intent | 配列型・配列値・添字・配列型代入・呼出し結果のアクセス列を、C表現節の形で出す |
| Requirements | 1.1–1.4, 2.1–2.3, 2.6, 4.1–4.4, 5.1–5.3 |

**Responsibilities & Constraints**

- `c_declarator(ty, name)`は常に`{c_base_type(ty)} {name}`を返す。`c_base_type`の配列の分岐は`names.array_type(ty)`になる。これまでは、Cの配列宣言で長さが名前の後ろへ回る（`T name[N]`）ため、宣言全体を1関数で組み立てていた。wrapperの導入でこの非対称がなくなるので、`c_declarator`の説明コメントもこれに合わせて書き直す。
- 型定義は`type_definitions`の順に出す。見出しは既存の`// Struct Definitions`のままとする。wrapperもCのstructであるため。structを持たず配列だけを使うプログラムにも、この見出しが新たに出る。
- 添字は`{array}.{items}[{index}]`として出す。
- `generate_initializer`は、配列リテラルを`{ { e1, …, en } }`として出す。各要素は再帰的に`generate_initializer`へ渡す。
- 配列型の代入（`array_assignment_at(span)`が`Some`）:
  - 生成する式は、次の3つの部分をこの順にコンマでつないだものである。空の部分は省く。
    1. **anchorの確定**: 各anchorについて順に`{t_k} = &{access_k}`。`access_k`の中では、確定済みのanchorの位置を`(*{t_{k-1}})`として書く。
    2. **配列リテラルの組み立て**（`literal`が`Some`の場合だけ）: 組み立て用の一時変数`{l}`（`temp_at(literal)`）の各葉へ、`{l}.cyan_items[i]… = {要素}`を左から順に出す。入れ子の配列リテラルの要素は内側へ降り、それ以外の要素は値ごと代入する。
    3. **書込み**: `{place} = {rhs}`。`rhs`は、`literal`が`Some`なら`{l}`、`None`なら右辺の式そのものである。`place`の中では、最後のanchorの位置を`(*{t_last})`として書く。
  - 部分が書込みだけなら`Assign`形、そうでなければ`Comma`形になる。compound literalは出さない。
  - 例: `m[f()] = [m[0][1], 5]`は`t0 = &m.cyan_items[f()], l.cyan_items[0] = m.cyan_items[0].cyan_items[1], l.cyan_items[1] = 5, *t0 = l`になる。代入先の場所、右辺の要素、書込みの順に評価される（4.1、4.2）。
- 関数呼出しの結果のアクセス列（`call_result_at(span)`が`Some`）は、`({t} = {call}, {chain})`（`Comma`形）として出す。`chain`の中では、`call`の位置を`{t}`として書く。
- 位置による置き換え（anchor → `(*t)`、呼出し → `t`）は、式の描画に渡す局所的な置き換え表で行う。値は文字列ではなく、既存の`CExpr`として扱う。`t`と括弧付きの`(*t)`は`Atom`、計画全体は`Comma`とし、`AssignmentValue`や`Postfix`等の既存の文脈別括弧規則を適用する。
- 一時変数の宣言は、`CTempType::PlacePointer(ty)`なら`{c_base_type(ty)} *{name};`を出す。
- 左辺の各添字・右辺・初期化元・呼出しの式は、生成Cの中にそれぞれ1回だけ現れる（4.3、4.4）。

**計画を合成する描画契約**:

1. 現在の式のspanが置き換え表にあれば、その`CExpr`を返し、元の部分式へは降りない。
2. 配列代入では、k番目のanchorを**それ以前に確定したanchorだけ**の置き換え表で描く。`t_k = &access_k`を生成した後で、`access_k → (*t_k)`を追加する。最終的な左辺だけが全anchorを参照する。右辺はanchorの置き換えを追加する前の文脈で描く。
3. 呼出し結果では、元のcallを自身の`call → t`置き換えを追加する前に描く。その後でchain用の文脈にだけ置き換えを追加し、chainの**現在のノードだけ**計画の判定を迂回して通常のfield・添字を描く。子ノードでは計画の判定を続ける。同じchainの無限再入、`t = t`、添字内の別の計画の欠落を防ぐ。
4. 置き換え表の追加はその再帰呼出しの範囲内に限り、兄弟の式や次の文へ漏らさない。引数・添字・リテラルの各初期化子も、通常の再帰描画を通る。既存の算術・cast・短絡演算の計画を含め、子ノードの変換を無効化しない。

この処理はCodegen内部の描画補助に閉じる。ASTの書換え、文の前への評価の移動、汎用の変換パスは追加しない。

**Implementation Notes**

- Integration: `render_expression`の`ArrayLiteral`分岐の`unreachable!`は残す。初期化子の外の配列リテラルは、`Assign`分岐が自分で処理するため。
- Validation: Testing Strategyの単体テストとsnapshot。
- Risks:
  - 呼出し結果の一時変数は、スカラmemberを読む場合も戻り値のstruct全体を保持する。共有規則により、その個数は完全式あたりの同時使用数で決まり、call siteの数には比例しない。clangの`-O0`では戻り値の受け渡し領域と一時変数が別に確保されるので、slotの数だけ領域が増える。許容量や配列長制限は本設計で新設しない。
  - 配列リテラル代入の組み立ては、要素ごとの代入式を生成する。生成Cの量は、配列リテラルに書いた要素の数に比例する（既存の初期化子と同じ）。
  - 関数呼出しの結果を一時変数で受ける規則は、配列を含まないプログラムにも適用される（`make().x`）。既存のcorpusには該当する形がないので、既存のsnapshotは変わらない。

### ValidatedProgramの完全性

`ValidatedProgram`を構築できるのは診断がない場合だけであり、その時点で次を満たす。

- 受理されたすべての配列型代入に、ちょうど1つの`ArrayAssignPlan`がある。配列型でない代入にはない。
- 呼出し結果を起点とするアクセス列には、主経路ごとの最大のspanにちょうど1つの`CallResultPlan`があり、添字・引数の中の独立した列も漏れなく含む。
- 各anchor・呼出し結果の型が解決済みで、必要なwrapperは`type_definitions`に含まれる。
- `array_assignment_at`・`call_result_at`の`None`は非対象の式を意味する。このAPIだけでは記録漏れと区別できないため、記録処理自身から算出した件数を期待値にせず、fixture内の独立した期待span集合と照合して完全性を検証する。

この`ValidatedProgram`から`CNames`を構築した後には、各`PlaceAnchor.access`、`ArrayAssignPlan.literal`、`CallResultTable`の鍵に、所属関数のslotの名前と`CTempType`が1つずつある。同じ完全式の中の2つの鍵が同じ名前を持つことはない。配列代入式全体には一時変数を割り当てない。名前の割当てはsemanticの構築条件へ持ち込まない。

## Error Handling

- 新しい診断は追加しない。D7の`array assignment is unsupported`を削除する。
- 配列型の代入先の診断は、既存の可変性診断（3.2、3.3）と型不一致診断（3.6）に一本化される。
- 配列parameter、配列return、値としての`if`、配列同士の比較の診断は変更しない（6.3）。
- 必須のwrapper型名・一時変数名を引けない場合は、既存の`temp_at`と同じく内部の不変条件違反としてpanicする。代替の名前や型へ黙って落とさない。
- 計画の`Option`検索で`None`を返す非対象の式は、既存の描画経路へ進む。対象式の記録漏れはこの検索だけでは検出できないため、上記の構築契約と完全性テストで防ぐ。

## Testing Strategy

### Unit Tests

- **semantic（D7の書き換え）**（3.1〜3.6）:
  - 可変で型が一致する直接代入・field代入・行代入は、診断0件で受理する。
  - 不変rootは`cannot assign to immutable variable`、struct parameterのfield経由は`parameters are immutable`の1件だけを報告する。
  - `xs = [1, 2, 3]`は型不一致の1件だけを報告する。
  - 未定義のrootは未定義名の1件だけを報告する。
  - 不変rootと型不一致が同時にある場合は独立した2件を報告し、field・indexの解決失敗時には派生する可変性診断を増やさない。
  - 配列parameter・配列return・値としての`if`・配列比較と、期待型のない配列literalの既存の拒否を維持する。
- **代入の計画**（4.2）:
  - `xs = ys`、`m[0] = r`、`m[i] = r`、`b.values = ys`は、`anchors`が空になる。
  - `m[f()] = r`と`m[i + 1] = r`は、anchorが1つになる。
  - `m3[f()][g()] = r`は、anchorが`m3[f()]`、`m3[f()][g()]`の順に2つになる。
  - `m3[0][g()] = r`は、anchorが`m3[0][g()]`の1つだけになる。
  - `ps[f()].values = ys`は、anchorが1つで、その型が`Point`になる。
  - `m[indices[f()]] = r`は、主経路のanchorだけを1つ記録する。添字内のscalarアクセスを記録しない。
  - shadowingのあるscopeでも、rootの現在のbinding型からfield・行の型を正しく取得する。型の投影によって診断や既存の演算計画を重複させない。
  - 配列型でない代入には計画を記録しない。
- **呼出し結果の計画**（1.1、2.1、5.1）:
  - `make().values`、`make().grid[index()]`、`make().x`は、それぞれ最も外側のアクセス式を鍵として1件ずつ記録する。
  - `make().grid[pick().i]`は、外側の連なりと`pick().i`の2件を記録する。
  - `m[pick().i] = make().grid[other().i]`は、1つのanchorと3つの独立した呼出し結果の計画を持つ。主経路内の非最大アクセスを余分に残さない。
  - `make(pick().i).values`では、外側の呼出し結果と引数内の呼出し結果をそれぞれ記録する。
  - `let b = make();`のようにアクセスを伴わない呼出しは記録しない。
  - 上の各fixtureについて、期待するspan集合を明示し、件数だけでなく鍵・呼出しspan・型・所属関数を照合する。
- **`definition_order`**（5.1）:
  - 次の各入力で、依存先が先に出ること、重複がないこと、2回実行して同じ順序になることを確かめる。
    - `[Point; 2]`をfieldに持つstruct
    - `[[i32; 3]; 2]`
    - local宣言だけに現れる配列型
    - 同じ配列型がfieldとlocalの両方に現れる入力
    - struct → 配列wrapper → struct → 配列wrapperと依存が交互になる入力
  - local型表への挿入順が違っても、宣言spanが同じなら出力順が一致する。
- **`CNames`**（4.2、5.1）:
  - wrapper型名が`cyan_array_i32_2x3`のような候補になる。
  - sourceに`cyan_array_i32_2`という名前がある場合は、接尾辞付きの名前が割り当たる。
  - 63文字を超える候補は63文字以内に収まる。
  - anchorの一時変数が`PlacePointer`、呼出し結果と配列リテラル組み立ての一時変数が`Value`として列挙される。
  - 既存の算術用一時変数と新しい3種類が混在する場合も、名前の一意性・所属関数・宣言型が一致する。新計画のない入力は従来の番号を保つ。
  - **共有規則**: 別々の文にある同じ型の呼出し結果3か所が、1つの名前を共有する。同じ完全式に同じ型の呼出し結果が2つある場合（`make().x + make().y`、`make(make().x).v`）は、別々の名前になる。ループの条件と本体、`if`の条件と本体は別の完全式として扱う。関数ごとの宣言数が、完全式あたりの最大同時使用数と一致する。
- **Codegen**（1.x、2.x、4.1〜4.4、5.2、5.3）:
  - C表現節の各行について、生成Cが表のとおりになる。
  - 不変localは`const`で始まる。
  - anchorを持つ代入では、各添字の式と右辺の式がそれぞれ1回だけ現れる。一時変数の設定が、添字の出現順に並び、右辺より前にある。
  - 呼出し結果のアクセス列では、呼出しの式が1回だけ現れ、呼出しの結果へ直接アクセスする形（`make().`）が生成Cに残らない。
  - 上記の合成例で、`t = t`、同じcallの重複、無限再入、次の文への置き換えの漏れがない。初期化子・関数実引数・添字・return・算術の各文脈で、コンマ式が必要な括弧を持つ。
  - 短絡の未評価側やループ条件・本体の呼出しを、文の外へ移動しない。同じ完全式の中で同じ型の呼出し結果を2回使うsourceには、別々の一時変数を割り当てる。別々の完全式では、共有規則により同じ一時変数を使う。
  - 生成Cに対し、不変wrapper、struct内の配列、配列内のstruct内の配列を書き換えるC文を追加すると、const違反でコンパイルが失敗する。追加文を除いた対照は成功する。

### Integration（snapshot）

- `tests/snapshot/expected`の配列を含む7件を再生成する。差分がwrapperの導入（型定義、宣言、添字、初期化子）によるものだけであることを目視で確認する。
- 配列を含まないsnapshotの70件は、変わらないことを確認する（6.1、6.2の字面以外の保存を含む）。

### E2E（`tests/e2e/cases`、`// expect:`で判定）

- `78_array_value_copies`（1.1〜1.3、2.1、2.4）: `let zs = ys;`（型注釈なしを含む）の後に、一方を`let mut`経由で書き換える。他方が変わらないことを、終了コードで確かめる。
- `79_array_value_positions`（1.4、2.2、2.3、2.6）: `[ys, ys]`、`Box { values: ys }`、`make().values`、`make().grid[index()]`、`m[0]`をコピーする。要素型がstructの配列もコピーする。内側を書き換えても元が変わらないことを確かめる。
- `80_array_assignment`（3.1、4.1）: `xs = ys`、`xs = [xs[1], xs[0]]`の入替え、`m[0] = m[0]`、`b.values = ys`、`m[1] = [5, 6]`を実行し、期待値を確かめる。
- `81_array_assignment_place_trap_precedes_value_spin`（4.2）: 代入先の添字がtrapし、右辺が停止しない関数を呼ぶ。`// expect: trap`で終わることを確かめる。順序が逆なら停止せず、タイムアウトで失敗する。
- `82_array_assignment_outer_index_trap_precedes_inner_spin`（4.2、`EO-POLICY`）: 三次元配列の行への代入`m3[boom()][spin()] = row`で、外側の添字がtrapし、内側の添字が停止しない。`// expect: trap`で終わることを確かめる。
- `83_array_call_result_composition`（4.2〜4.4、5.1）: 左辺の添字内・右辺・関数実引数内の呼出し結果を組み合わせる。短絡で未評価の側にあるtrap関数を呼ばないこと、ループごとに値を更新すること、再帰呼出しで外側の一時値を壊さないことを確かめる。評価回数と生成形は構造テストでも確認する。
- 呼出し結果の寿命（C99 §6.5.2.2p5）は、実行結果では検出できない。unit testの生成C形状（上記Codegen）で確かめる。
- 既存の`09_struct_assign`、`10_array`、`11_array_assign`、`12_loop_array`は、期待値を変えずに通る（6.1、6.2）。
- 新規の6ケースは、既定のC11に加えて`-Std c99`でも実行する（5.1）。

### 設計段階のC検証と資源量

- [validation/README.md](validation/README.md)と`run_probes.py`に、上記の生成形を手書きしたCと再実行手順を置く。GCC・Clang、C99/C11/C17/C23、O0/O2でコピー・順序・const拒否を確認し、処理系、入力hash、コマンド、終了コードを保存する。
- この検証はC表現の成立確認であり、コンパイラの受理・計画の完全性・実際の生成Cの証拠には流用しない。実装後に上記のsemantic・Codegen・E2Eテストを行う。
- 大きな配列fieldを持つ戻り値について、複数call siteの一時変数の宣言数・型サイズと、O0/O2のスタック使用量を確認する。測定値は処理系と最適化に依存する参考値として記録し、設計承認をメモリ上限の保証としない。生成Cの資源量に関する結果は`target-array-length-limits`の検討材料にする。
- 一時変数の配置方式の比較（関数先頭の個別変数、共有slot、文ごとのブロック、一時変数なし、compound literal、要素ごとの組み立て）は、`validation/stack_strategies.c`を`-fstack-usage -c`でコンパイルして再現する（research.md「一時領域の比較」）。
- 実装後は、同じ比較をCyanの生成Cで行う。別々の文にある3か所の呼出し結果と、3回の配列リテラル代入を含む関数について、生成Cのスタック使用量を確かめる。比較の基準は、一時変数を使わずに戻り値へ直接アクセスする同等のC（戻り値の受け渡し領域だけを持つ参照形）である。GCC・Clangの`-O0`・`-O2`で、生成Cの使用量が「参照形の使用量＋slot数×各slotの型のサイズ」以内に収まることを確かめる。clangの`-O0`は呼出し位置ごとに戻り値の受け渡し領域を確保するので、呼出し1か所の関数と同じ大きさを基準にはしない。

### 全体検証

- `pwsh -NoProfile -File tests/run_compact.ps1`
- `pwsh tests/e2e/run_e2e.ps1 -Compiler gcc -Std c99 -Filter '*array*'`と、`-Compiler clang`での同じ実行。名前に`array`を含む既存ケース（10〜12）も、C99で同時に確かめられる
