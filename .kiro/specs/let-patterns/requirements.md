# Requirements Document

## Project Description (Input)
Cytlusの利用者は、`match` では入れ子のタプル・struct・固定長配列・`_`・`..` による省略などの一般のpatternを使える。一方、`let` 宣言と関数仮引数では平らな名前列の分割宣言 `let (a, b) = expr;` しか書けず、`let (a, (b, c)) = ..`・`fn f((a, b): (i32, i32))` のような形は match-patterns Task 3.3 が置いた未対応診断で拒否され、`let Point { x: x, .. } = p;` のような構造体patternは `=` や `:` の欠落という汎用の構文エラーになる。値を分解するだけのために1armの `match` を書く必要がある。

これを変え、`let pattern = expr;` と `fn f(pattern: T)` に反駁不能（irrefutable）なpatternを許す。反駁可能なpattern（literal、複数variantのenumのvariant、範囲など）は網羅性判定で診断する。既存の `let x = ..`・`let (a, b) = expr;`（tuple-let-bindings）・通常の仮引数の挙動と生成Cは変えない。

## Introduction

値を分解するだけのために1armの `match` を書かずに済むよう、`let` 宣言と関数仮引数に、`match` と同じpatternを書けるようにする。次の例の期待する終了値は42である。

```cytlus
struct Point { x: i32, y: i32 }

fn sum((a, b): (i32, i32)) -> i32 {
    return a + b;
}

fn main() -> i32 {
    let (p, (q, _)) = (Point { x: 30, y: 2 }, (8, true));
    let Point { x: x, .. } = p;
    let [first, .., last]: [i32; 4] = [1, 0, 0, 1];
    return sum((x, q)) + first + last + 2;
}
```

patternの文法・型の規則・束縛の規則は[match-patterns](../match-patterns/requirements.md)と後続のpattern仕様が定めたものを使う。本仕様が定めるのは、patternを書ける位置、反駁可能なpatternの拒否、評価と所有の規則である。

## Boundary Context

- **In scope**: 通常関数のブロック内の `let P = expr;` と `let P: T = expr;`。通常関数（汎用関数を含む）の仮引数 `P: T`。
- **Out of scope**: `mut`・`ref`・参照の束縛（`let mut (a, b)` を含む）、`let P = expr else { .. }`、右辺を `&place` と書く観察、C形式の `for (let ..; ..; ..)` の初期化節、`#[export]` 関数と外部関数の仮引数、参照型 `&T`・`&mut T` の仮引数、`for x in` の変数位置、分割代入 `(a, b) = rhs;` の左辺。いずれも従来どおり診断する。
- **Adjacent expectations**: patternの構文・型検査・網羅性判定は `match` と共有し、本仕様で意味を変えない。[tuple-let-bindings](../tuple-let-bindings/requirements.md) の要件2.3（入れ子・末尾カンマ・型注釈・`_` の拒否）は本仕様の要件で置き換える。同要件1.1〜1.3と2.1〜2.2は維持する。

## Requirements

### Requirement 1: `let` 宣言でpatternを束縛する
**Objective:** As a Cytlusの利用者, I want `let` の左辺に反駁不能なpatternを書くこと, so that 値の分解に1armの `match` を書かずに済む

#### Acceptance Criteria
1. When 型注釈のない `let P = expr;` のPが右辺の型に対して反駁不能である場合, the Cytlus compiler shall Pが束縛する各名前を、その位置の型の不変ローカル変数として宣言し、右辺の対応する部分の値で初期化する。
2. When `let P: T = expr;` と型注釈を書いた場合, the Cytlus compiler shall 右辺の型を通常の `let x: T = expr;` と同じ規則でTと照合し、PをTに対して検査する。
3. The Cytlus compiler shall Pの位置で `match` のarmと同じpattern構文（入れ子、`_`、`..` による省略、`|` による候補を含む）を読み、要件3の反駁不能性と型の検査に掛ける。guardは書けない。`let (a) = e;` と `let () = e;` は `match` と同じく、要素数が足りないタプルpatternとして診断する。
4. When patternを持つ `let` を実行する場合, the Cytlus compiler shall 右辺を1回だけ評価し、その結果を全ての束縛に使う。右辺で停止した場合、宣言に続く文は実行しない。
5. The Cytlus compiler shall Pが束縛する名前に、通常の不変な `let` と同じブロックスコープ・初期化・再代入・再宣言の規則を適用する。新しい名前は右辺の評価中はすべて初期化前とする。
6. When 型注釈がなく、Pが名前1つ、`_`、または2個以上の名前だけを並べたタプルである場合, the Cytlus compiler shall 従来の `let x = expr;`・`let _ = expr;`・`let (a, b) = expr;` と同じ診断と、バイト単位で同じCを出力する。

### Requirement 2: 関数仮引数でpatternを束縛する
**Objective:** As a Cytlusの利用者, I want 仮引数の位置に反駁不能なpatternを書くこと, so that 受け取った値を関数の先頭で分解できる

#### Acceptance Criteria
1. When 通常関数の仮引数を `P: T` と書きPがTに対して反駁不能である場合, the Cytlus compiler shall Pが束縛する各名前を、関数本体で使える不変の仮引数として扱い、実引数の対応する部分の値を持たせる。
2. The Cytlus compiler shall patternを持つ仮引数を含む関数の呼び出し側の書き方・実引数の評価順・型検査を、名前の仮引数と同じにする。
3. When 汎用関数の仮引数にpatternを書いた場合, the Cytlus compiler shall 型仮引数を含む位置に `match` と同じ規則を適用し、その判定を具体化の有無にかかわらず関数の宣言で行う。
4. If 同じ関数の仮引数の間で、patternが束縛する名前が重複する場合, then the Cytlus compiler shall 重複した名前を診断し、Cを出力しない。
5. If 名前1つ以外のpatternを `#[export]` 関数・外部関数の仮引数、または参照型 `&T`・`&mut T` の仮引数に書いた場合, then the Cytlus compiler shall そのpatternを未対応として診断し、Cを出力しない。

### Requirement 3: 反駁可能なpatternと型の合わないpatternを拒否する
**Objective:** As a Cytlusの利用者, I want 失敗しうる分解をコンパイル時に知ること, so that 実行時に照合が失敗する経路を作らない

#### Acceptance Criteria
1. If `let` または仮引数のpatternが位置の型に対して反駁可能である場合, then the Cytlus compiler shall そのpatternを診断し、照合されない値の例を1つ示し、Cを出力しない。整数・浮動小数・文字列のliteral、範囲、bool literalの片方、2個以上のvariantを持つenumのvariantが該当する。
2. When enumのvariantが1個だけであり、そのvariantのpatternの子がすべて反駁不能である場合, the Cytlus compiler shall そのpatternを反駁不能として受理する。
3. If patternの形が位置の型と合わない場合, then the Cytlus compiler shall `match` と同じ規則で該当するpatternを診断し、Cを出力しない。
4. If 同じpatternの中で名前が重複する、または `|` の候補の間で束縛する名前・型が一致しない場合, then the Cytlus compiler shall `match` と同じ規則で診断し、Cを出力しない。
5. The Cytlus compiler shall 1つの宣言または仮引数の誤りを報告した後も、後続の独立した宣言・文の解析と診断を続ける。

### Requirement 4: 所有の規則
**Objective:** As a Cytlusの利用者, I want patternによる束縛でも値の移動が一貫すること, so that 二重の使用や使用後の移動を見落とさない

#### Acceptance Criteria
1. When `let` の右辺がmove型の部分を含む値である場合, the Cytlus compiler shall 所有を持つ `match` の対象と同じく右辺全体を消費し、move型の束縛を移動可能な値として扱う。束縛の後の使用・再移動・未使用の規則は通常の `let` の変数と同じである。
2. The Cytlus compiler shall 右辺の評価に通常の `let x = expr;` と同じ移動の規則を適用する。例えばmove型を含むstructのfieldを右辺に書くと、patternの形にかかわらず従来のfieldからの移動の診断になる。
3. When 仮引数のpatternがmove型の値を束縛する場合, the Cytlus compiler shall その束縛を、同じ型の名前の仮引数と同じ所有の規則で扱う。

### Requirement 5: 既存の挙動と利用者文書
**Objective:** As a Cytlusの保守者, I want 既存のプログラムの意味と出力を保つこと, so that 変更が既存の利用者に影響しない

#### Acceptance Criteria
1. The Cytlus compiler shall patternを使わない既存のプログラムについて、受理・拒否の判定、診断文、生成Cを変更しない。ただし本仕様で受理に変わる形の診断（未対応診断と、構造体patternに対する汎用の構文エラー）を除く。
2. If patternを本仕様の対象外の位置（Boundary Contextに挙げた位置）に書いた場合, then the Cytlus compiler shall 従来どおり該当するtokenで1件診断し、Cを出力しない。
3. When patternが束縛した名前を本体で使わない場合, the Cytlus compiler shall 既存のE2E検証と同じ警告をエラーにする設定のC処理系で、警告なくコンパイルできるCを出力する。
4. The 利用者文書 shall `let` と仮引数で書けるpattern、反駁可能なpatternの拒否、対象外の位置を、検査済みの受理例と拒否例で示す。
