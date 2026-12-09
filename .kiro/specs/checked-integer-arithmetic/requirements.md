# Requirements Document

## Project Description (Input)

### 誰の問題か

Cyan で書いたプログラムを C へ変換して使う開発者。Cyan のソースを通したのに、
出てきた C が C コンパイラと最適化設定によって違う結果を出す。ソースを読んでいる限り
予測できない。

### 現状

`core-type-checking-and-inference` の完了により型に関わる規則は揃ったが、実行時の意味は
まだ C へ委ねたままである。実バイナリで確認した現在の挙動:

| 入力 | 生成された C | 問題 |
|---|---|---|
| `let a: i32 = 2147483647; a + 1` | `(a + 1)` | C の符号付きオーバーフローは未定義動作 |
| `let d: i32 = 0; 1 / d` | `(1 / d)` | 実行時のゼロ除算は未定義動作 |
| `MIN / -1`、`MIN % -1` | `(m / n)`、`(m % n)` | 商が表現できず未定義動作 |

いずれも診断なしで受理され、終了コード 0 で C を出力する。生成されるのは
「処理系と最適化設定で結果が変わる C」である。

steering の Numeric Semantics Policy は「以下の規則は Cyan 上で常に定義済みである。生成 C が
C の未定義動作へ依存してはならない」と定めており、現状はこの方針に対する不適合である。

### 何を変えるか

整数演算の未定義動作を Cyan 上で定義済みにし、検査に失敗した実行経路を停止させる。

## Introduction

オーバーフロー、ゼロ除算とゼロ剰余、`MIN / -1` と `MIN % -1` は、いま C の未定義動作へ
落ちている。これらを Cyan 上で定義済みにし、検査に失敗した実行経路を停止させる。
停止したときの意味は、C 処理系にもビルド profile にも依存しない。

検査を挟むと、演算のオペランドがいつ何回評価されるかが問題になる。C は通常の二項演算子と
関数呼び出しの実引数について部分式の評価順序を順序付けないため、検査を素朴に挟むと
処理系差が残る。本仕様は評価の回数と順序も定める。

`tech.md` の Numeric Semantics はオーバーフローを debug=trap / release=wrap と定めるが、
ビルド profile を選ぶフラグは Phase 3 まで実装されない。それまでコンパイラは debug 相当として
振る舞うため、本仕様が実装するのは trap 側だけである。

## Boundary Context

- **In scope**:
  - 整数オーバーフロー（`+`、`-`、`*`、単項 `-`）の検査
  - 整数のゼロ除算とゼロ剰余の検査
  - `MIN / -1` と `MIN % -1` の検査
  - 検査を挟む形での、各オペランドの評価回数と評価順序
  - 検査に失敗した実行経路の停止と、その観測可能な意味

- **Out of scope**:
  - 生成 C の識別子の命名（`c-target-name-safety` が持つ）
  - 値域内の浮動小数リテラルの丸め、`f32` リテラルの C 表現、浮動小数のゼロ除算、
    prelude の `typedef void Unit;` の削除、配列長の target 依存上限（`c-target-fidelity`）

- **Adjacent expectations**:
  - 本仕様がコンパイラ導入識別子（算術ヘルパ、停止の入口、一時変数）を必要とすることは
    `c-target-name-safety` の Requirement 2 criterion 9 が既に定めている。本仕様は
    同仕様の命名レジストリから名前を受け取り、命名規則を自前で持たない
  - 停止が置き換えられないことは、`abort` が改名する名前の集合の要素であることに依存する。
    この集合は `c-target-name-safety` が所有する
  - ビルド profile を選ぶコンパイラフラグは Phase 3 の管轄である。本仕様は debug 相当の
    挙動だけを定め、フラグの構文も release 側の wrap も定めない
  - `wrapping_*` / `checked_*` / `saturating_*` の明示演算は本仕様の対象外である
    （`checked_*` は `Option` を要する）
  - 整数定数式の範囲は `core-type-checking-and-inference` が定めた用語をそのまま使う。
    本仕様はその範囲を広げない
  - 明示変換 `as` の範囲検査は `core-type-checking-and-inference` が実装済みであり、
    本仕様は同じ停止の意味をそこと共有する
  - freestanding 環境での停止機構は Phase 3 の profile 作業に属する。現在の生成 C は
    hosted 前提のみである

## Requirements

### Requirement 1: 整数オーバーフロー

**Objective:** As a Cyan を書く開発者, I want 桁あふれが黙って別の値にならないこと, so that 計算結果が C の処理系と最適化設定に左右されない

#### Acceptance Criteria

1. If 加算、減算、または乗算 (`+`、`-`、`*`) の数学的な結果が、両オペランドの整数型で表現できないとき, then the Cyan Compiler shall その実行経路を停止させる
2. The Cyan Compiler shall criterion 1 の規則を、符号付き整数と符号なし整数のどちらにも同じように適用する
3. If 単項マイナスの数学的な結果が、オペランドの符号付き整数型で表現できないとき, then the Cyan Compiler shall その実行経路を停止させる
4. When 数学的な結果がオペランドの整数型で表現できるとき, the Cyan Compiler shall その値をそのまま演算の結果とする
5. The Cyan Compiler shall 桁あふれた結果を切り詰めた値、wrap した値、または上下限へ丸めた値として返すことをしない

criterion 2 は `tech.md` の Numeric Semantics が「Integer Overflow: Traps in debug builds」と
符号を区別せずに定めていることに従う。符号なしの桁あふれは C では未定義動作ではないが、
Cyan 上の意味としては符号付きと同じに揃える。`0 - u`（`u` は符号なし）の桁下がりはこの criterion
の対象である。

criterion 3 が符号付きに限るのは、`core-type-checking-and-inference` criterion 1.14 が符号なし
整数への単項マイナスを型の段階で拒否するためである。符号なしのオペランドはここへ到達しない。

### Requirement 2: 整数のゼロ除算とゼロ剰余

**Objective:** As a Cyan を書く開発者, I want 0 での除算が未定義動作にならないこと, so that 実行結果が処理系ごとに変わらない

#### Acceptance Criteria

1. If 除算または剰余の右オペランドの値が実行時に 0 であるとき, then the Cyan Compiler shall その実行経路を停止させる
2. The Cyan Compiler shall criterion 1 の規則を、すべてのビルド profile で同じように適用する
3. If 右オペランドが整数定数式であり、その値が 0 であるとき, then the Cyan Compiler shall `core-type-checking-and-inference` が定めたコンパイル時の診断だけを報告し、同じ誤りへ本仕様の診断を追加しない
4. The Cyan Compiler shall 整数定数式でない右オペランドを、0 になり得ることを理由にコンパイル時に拒否しない

### Requirement 3: 表現できない商と剰余

**Objective:** As a Cyan を書く開発者, I want 最小値を -1 で割る場合が未定義動作にならないこと, so that 境界値の計算が処理系に左右されない

#### Acceptance Criteria

1. If 除算の左オペランドがその整数型の最小値であり、右オペランドが -1 であるとき, then the Cyan Compiler shall その実行経路を停止させる
2. If 剰余の左オペランドがその整数型の最小値であり、右オペランドが -1 であるとき, then the Cyan Compiler shall その実行経路を停止させる
3. The Cyan Compiler shall criteria 1-2 の判定を、オペランドの値が実行時に決まる場合にも行う

criterion 2 が無いと `MIN % -1` が残る。数学的な剰余は 0 だが、C では商が表現できないことを
理由に `/` と同じく未定義動作である。

### Requirement 4: 停止の観測可能な意味

**Objective:** As a Cyan で書いたプログラムを動かす人, I want 検査が失敗したときの振る舞いが環境によらず決まっていること, so that 失敗を見落とさずに済む

#### Acceptance Criteria

1. When 検査が失敗するとき, the Cyan Compiler shall オペランドを評価した後、演算を行う前に失敗させ、その実行経路で後続する Cyan の文を実行させない
2. When 検査が失敗するとき, the Cyan Compiler shall その演算を含む関数から呼び出し元へ復帰させない
3. While hosted 環境で実行するとき, when 検査が失敗するとき, the Cyan Compiler shall プログラムを起動した環境が正常終了と区別できる終了状態を観測できるようにする
4. The Cyan Compiler shall 検査の有無と結果を、C 処理系と最適化設定によって変えない
5. The Cyan Compiler shall 検査に失敗した演算の結果を、後続の計算へ渡さない
6. While ビルド profile を選ぶコンパイラフラグが実装されていないとき, the Cyan Compiler shall debug 相当として振る舞い、Requirement 1 と Requirement 3 の検査を常に行う
7. The Cyan Compiler shall 検査の失敗による停止を、コンパイルするプログラム中のどの定義によっても置き換えられないようにする

criteria 1-3 が「終了する」ではなく観測できる形で書かれているのは、単に「結果を返さない」だけでは
終了コード 0 の正常終了でも満たせてしまうためである。criteria 1-2 が定める意味は環境によらない。
freestanding 環境で実行をどう停止するかの具体的な機構だけが本仕様の対象外である。

criterion 4 は C 処理系と最適化設定だけを対象にし、ビルド profile を含めない。`tech.md` の
Numeric Semantics はオーバーフローを debug=trap / release=wrap と定めており、profile によって
結果が変わることを認めているためである。ゼロ除算とゼロ剰余は Requirement 2 criterion 2 が
profile を問わず適用すると定めている。criterion 6 は、フラグが未実装である現在の振る舞いを固定する。

criterion 7 は実測に基づく。現在の停止は生成 C が `abort()` を呼ぶ形で実現しているが、
`fn abort() { }` と書いたプログラムは互換シグネチャの `void abort(void)` を出力するため
その定義が呼ばれる。gcc と clang のどちらでも停止はしたが、終了状態が処理系ごとに変わり、
停止するという保証そのものが C の実装依存になっていた。`c-target-name-safety` の改名は
この経路に効くが、本仕様は停止の入口を 1 点へ集約し、その入口がランタイムの依存する
標準ライブラリ識別子を通じてのみ外へ出ることを自分の責務として定める。

### Requirement 5: オペランドの評価回数と評価順序

**Objective:** As a Cyan を書く開発者, I want 検査が入っても式の評価が変わらないこと, so that 副作用のある式を安心して演算のオペランドに書ける

#### Acceptance Criteria

1. When 検査を伴う二項演算を評価するとき, the Cyan Compiler shall 左オペランドを先に評価する
2. When 左オペランドの評価が正常に完了したとき, the Cyan Compiler shall 続けて右オペランドを評価する
3. If オペランドの評価中に検査が失敗したとき, then the Cyan Compiler shall 残りのオペランドを評価せず、外側の演算の検査も行わない
4. When 演算そのものの検査へ到達したとき, the Cyan Compiler shall その演算のオペランドがそれぞれちょうど1回だけ評価済みであるようにする
5. The Cyan Compiler shall criteria 1-4 を、演算が入れ子になっている場合にも各段の演算について守る
6. The Cyan Compiler shall 評価の回数と順序を、C 処理系と最適化設定によって変えない

criterion 1-2 が無いと副作用の意味が決まらない。C は通常の二項演算子と関数呼び出しの実引数に
ついて部分式の評価順序を順序付けないため、検査を挟む形をそのまま書くと処理系差が残る。

criteria 3-4 は「失敗しても各オペランドを1回評価する」と書けないためにこの形になっている。
`(2147483647 + 1) + side_effect()` では左オペランドの評価中に検査が失敗し、Requirement 4
criterion 2 により呼び出し元へ復帰しないので、右の `side_effect()` は評価できない。評価回数の
保証は「その演算の検査へ到達した場合」に限って意味を持つ。

### Requirement 6: 既存の受理と実行結果の維持

**Objective:** As a Cyan コンパイラを利用する開発者, I want 本仕様の追加が既存の結果を変えないこと, so that 対象外のソースを同じ結果でコンパイルできる

#### Acceptance Criteria

1. When リポジトリに含まれる既存の E2E テスト入力の Cyan ソースをコンパイルするとき, the Cyan Compiler shall それらすべてを診断なしに受理し、同じ終了コードで実行できる C コードを生成する
2. The Cyan Compiler shall `core-type-checking-and-inference` が定めた型検査の受理と拒否を変えない

criterion 1 は生成 C の文字単位の一致を求めない。本仕様は算術演算そのものに検査を挟むため、
`+` や `*` を含むほぼすべての fixture で生成 C が変わる。snapshot の期待出力は本仕様の作業で
更新される。維持を求めるのは、受理の可否と実行したときの終了コードである。

criterion 2 は、桁あふれをコンパイル時に拒否しないことを含む。`2147483647 + 1` は整数定数式
なので静的に判定できるが、これを拒否するとこれまで受理していた入力が拒否へ変わる。
Requirement 1 criterion 1 が求めているのは実行経路の停止である。
