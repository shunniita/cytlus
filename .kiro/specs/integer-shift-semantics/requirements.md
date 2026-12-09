# Requirements Document

> 2026-09-16 に、全 8 ゲートと本要件全体（R1〜R7、受入基準 44 件）が承認された。
> 左 shift は A案（レビューの候補 2、ビットモデル）を採用する。
> 不正な量の実行時停止、定数の不正な量の診断、算術右 shift、停止入口の共有も承認済み。
> 承認範囲は [`requirements-review.md`](requirements-review.md) に記録する。
> Requirement 5 criterion 7 は、承認後のレビューで旧算術モデルの検査を含む記述が見つかったため、
> 対象を Requirement 2 の検査に限り、ビルド profile によらず常に行う文言へ改めた。
> 改めた文言は 2026-09-16 に再承認された。

## Project Description (Input)

### 誰の問題か

Cyan でビット操作を書きたい開発者。および、Cyan が出力した C を別の C 処理系・別の
最適化設定でビルドする人。

### 現状

Cyan に shift 演算子は存在しない。実測（`target/debug/cyanc.exe`）:

| 入力 | 結果 |
|---|---|
| `let c: i32 = a << b;` | `error: expected an expression, found `<`` / 終了コード 1 |

字句解析は `<` の次の文字を `=` かどうかだけ見るため（`src/lexer.rs:201-219`）、`<<` は
`Lt` 2 個になる。二項演算子として受理されるのは `+ - * / % < <= > >= == != && ||` だけで
ある（`src/semantic/typing.rs:841-850` の `BinaryKind::of`）。`& | ^ ~` も同様に無い。

したがって roadmap の記述「Cのshiftに残る未定義動作と処理系定義動作を閉じる」は、
既存経路の修復ではない。塞ぐべき既存経路は無く、本仕様は**演算子 2 個の新規導入**である。
この読み替えは本仕様の性質を変える。既存の受理を狭めないという制約が無いため、
定数の shift 量をコンパイル時に拒否する選択が自由に取れる。

C 側の事実。一次資料として C99 N1256 6.5.7、C11 N1570 6.5.7、C23 N3220 6.5.8 の本文を
照合した。3 版で規定は同一であり、C23 で節番号だけが 6.5.7 から 6.5.8 へ動いた。C17 は
本作業では一次資料を参照できていない（N2176 の PDF が読み取り保護されている）。

| 段落 | 規定 |
|---|---|
| p3 | 各オペランドへ**別々に**整数拡張を行う。結果の型は拡張後の左オペランドの型。右オペランドが負、または**拡張後の**左オペランドの幅以上なら未定義動作 |
| p4 | `E1 << E2` は、E1 が符号なしなら結果型の最大値 +1 を法として折り返す。E1 が符号付きで非負かつ `E1 × 2^E2` が結果型で表現できるならその値。それ以外は未定義動作 |
| p5 | `E1 >> E2` は、E1 が符号なしまたは符号付き非負なら `E1 / 2^E2` の整数部。E1 が符号付きで負なら**処理系定義** |

p3 の「拡張後の」が本仕様の核心的な落とし穴である。Cyan の `u8` は C では `int` へ拡張
されるため、`x: u8` に対する `x << 8` は C では幅 32 に対する合法な shift として 256 を
返すが、Cyan の型の幅は 8 なので shift 量として不正である。逆に `3u8 << 7` は C の `int`
では 384 として問題なく計算できるが、`u8` では表現できない。`1i16 << 15` も同様に C の
`int` では 32768 になるが `i16` には収まらない。

### 何を変えるか

`<<` と `>>` を Cyan の演算子として導入し、5 つの境界ケース（負の shift 量、型幅以上の
shift 量、負値の左 shift、左 shift の overflow、負値の右 shift）の意味を Cyan 上で
定義済みにする。生成 C は上表の未定義動作と処理系定義動作へ依存しない。

## Introduction

shift は、1 つの演算子に 3 種類の未規定が同居する整数演算である。shift 量の値域外は
未定義動作、符号付き左 shift の負値と overflow は未定義動作、負値の右 shift は処理系定義で
ある。`checked-integer-arithmetic` が `+`、`-`、`*`、単項 `-`、ゼロ除算、`MIN / -1` について
閉じた経路と同じ形で、shift についても Cyan 上の意味を確定させる。

steering `tech.md` の Integer Overflow は対象を「`+`、`-`、`*`、単項 `-`、および `/` と `%`
における `MIN / -1`」と列挙しており、shift を含めていない。2026-09-10 の `SG-OVERFLOW`
承認も同じ列挙を対象にしている。したがって「bare な演算は trap する」という既存方針は、
左 shift で桁が失われた場合の扱いを先決していなかった。2026-09-16 の
`SHIFT-LEFT-MODEL` 承認により、左 shift は固定幅のビット操作として上位ビットを捨てる。
符号付きでも符号の変化を理由に停止しない。数値の乗算には、従来どおり桁あふれを検査する
`*` を使う。この区別は `tech.md` の Integer Left Shift にも記録する。

幅の意味は本仕様では固定する。判定に使う幅は Cyan のオペランド型の幅であり、C の整数拡張後の
幅ではない。結果の型も Cyan の左オペランドの型であって、拡張後の C の型ではない。これは
選択ゲートではなく、Cyan の型が C の拡張規則に漏れないための必須条件である。

## Boundary Context

- **In scope**:
  - `<<` と `>>` の導入、受理するオペランドの型、結果の型、他の演算子との結合の強さ
  - shift 量が負である場合と、Cyan のオペランド型の幅以上である場合の意味
  - 左 shift のオペランドが負である場合と、結果が Cyan の型で表現できない場合の意味
  - 右 shift のオペランドが負である場合の意味
  - 検査に失敗した実行経路の停止と、その観測可能な意味
  - 検査を挟む形での、左右オペランドの評価回数と評価順序

- **Out of scope**:
  - ビット単位の論理演算 `&`、`|`、`^`、`~`。承認済みの `SHIFT-SCOPE` に従い、
    本 spec の直後に別 spec（`bitwise-logic-operators`、未起票）で導入し、比較との結合の強さも
    その spec で決める
  - 複合代入 `<<=`、`>>=`。Cyan には `+=` を含む複合代入が 1 つも存在しないため、
    代入演算子の一群として別に決める
  - `wrapping_shl` / `wrapping_shr` などの明示演算。`tech.md` が `wrapping_*` を
    予約名としているが、明示演算そのものは将来の `explicit-wrapping-operations`（未起票）が持つ
  - 生成 C の識別子の命名（`c-target-name-safety` が持つ）
  - ビルド profile を選ぶコンパイラフラグ（Phase 3）
  - `i128` / `u128` への shift（Phase 6 の Deferred Decision）

- **Adjacent expectations**:
  - 本仕様がコンパイラ導入識別子（shift 用のヘルパ、一時変数）を必要とすることは
    `c-target-name-safety` の Requirement 2 criterion 9 が既に定めている。本仕様は同仕様の
    命名レジストリから名前を受け取り、命名規則を自前で持たない
  - 停止の入口は `checked-integer-arithmetic` が 1 点へ集約したものを共有する。本仕様は
    新しい停止機構を作らない。停止が置き換えられないことも同仕様の Requirement 4
    criterion 7 に依存する
  - 二項演算のオペランドの型が一致していることの要求は、`core-type-checking-and-inference`
    が実装した暗黙変換禁止が既に持っている。本仕様は承認済みの
    `SHIFT-OPERAND-TYPE` に従い、その規則を shift へ適用する
  - サフィックス無し整数リテラルが文脈の型を取ることは `tech.md` の Unsuffixed Literal
    Typing が定めている。`x: u8` に対する `x << 3` の `3` はこの規則で `u8` になる
  - 定数式の値をコンパイル時に判定する範囲は `core-type-checking-and-inference` が定めた
    ものをそのまま使う。本仕様はその範囲を広げない
  - freestanding 環境での停止機構は Phase 3 の profile 作業に属する

## Requirements

### Requirement 1: shift 演算子の導入と型

**Objective:** As a Cyan を書く開発者, I want ビットを動かす演算子が言語にあること, so that ビット操作を Cyan の中で書ける

#### Acceptance Criteria

1. The Cyan Compiler shall 左 shift を `<<`、右 shift を `>>` として受理する
2. If shift のどちらかのオペランドの型が整数型でないとき, then the Cyan Compiler shall 診断を報告し、C を出力しない
3. The Cyan Compiler shall shift 式全体の型を、左オペランドの Cyan の型と同じにする
4. The Cyan Compiler shall criterion 3 の型を、C の整数拡張後の型によって変えない
5. The Cyan Compiler shall shift の結合の強さを、加算・減算より弱く、比較 (`<`、`<=`、`>`、`>=`) より強くする（`SHIFT-PRECEDENCE`）
6. When `1 + 2 << 3` を評価するとき, the Cyan Compiler shall 24 を結果とする（`SHIFT-PRECEDENCE`）
7. When `1 << 2 + 3` を評価するとき, the Cyan Compiler shall 32 を結果とする（`SHIFT-PRECEDENCE`）
8. The Cyan Compiler shall ビット単位の論理演算子 `&`、`|`、`^`、`~` を本仕様では導入しない（`SHIFT-SCOPE`）
9. If 右オペランドの型が左オペランドの型と異なるとき, then the Cyan Compiler shall `core-type-checking-and-inference` が定めた型不一致の診断を報告する（`SHIFT-OPERAND-TYPE`）

criterion 4 と 3 を分けているのは、C が結果の型を「拡張後の左オペランドの型」と定めている
ためである（C11 6.5.7p3）。`x: u8` に対する `x << 1` の C 上の型は `int` だが、Cyan 上の型は
`u8` である。この差を吸収しないと、`u8` の値が 255 を超えたまま後続の式へ流れる。

criteria 5-7 は観測可能な形で結合の強さを固定する。criterion 5 だけでは実装者が C と Go の
どちらの規則を採ったか判別できない。C と Rust は shift を加算より弱くし、Go は乗算と同じ強さに
する。criteria 6-7 の期待値は C と Rust の規則に一致する。

criterion 9 は `SHIFT-OPERAND-TYPE` の承認済み規則（左右同型）である。
符号なし型での負の shift 量と、リテラルの値域外診断については Requirement 2 の注記に従う。

### Requirement 2: shift 量の値域

**Objective:** As a Cyan を書く開発者, I want shift 量が範囲外のときの意味が決まっていること, so that 結果が C 処理系と最適化設定に左右されない

#### Acceptance Criteria

1. If shift の右オペランドの値が実行時に負であるとき, then the Cyan Compiler shall その実行経路を停止させる（`SHIFT-COUNT-RANGE`）
2. If shift の右オペランドの値が実行時に、左オペランドの Cyan の型の幅以上であるとき, then the Cyan Compiler shall その実行経路を停止させる（`SHIFT-COUNT-RANGE`）
3. The Cyan Compiler shall criterion 2 の幅を、左オペランドの Cyan の型のビット数とし、C の整数拡張後のビット数によって変えない
4. When 右オペランドの値が 0 以上かつ左オペランドの Cyan の型の幅未満であるとき, the Cyan Compiler shall Requirement 3 または Requirement 4 が定める値を結果とする
5. If 右オペランドが整数定数式であり、その値が負または左オペランドの Cyan の型の幅以上であるとき, then the Cyan Compiler shall コンパイル時に診断を報告し、C を出力しない（`SHIFT-COUNT-CONSTANT`）
6. The Cyan Compiler shall 整数定数式でない右オペランドを、値域外になり得ることを理由にコンパイル時に拒否しない
7. The Cyan Compiler shall 値域外の shift 量を、幅で剰余を取った量、0、または飽和させた結果として扱うことをしない（`SHIFT-COUNT-RANGE`）

criterion 3 により、`x: u8` に対する `x << n` は、実行時の `n: u8` が 8 なら
criterion 2 の停止対象となる。`x << 8` のように量が定数なら criterion 5 の診断対象である。
幅を C の整数拡張後の型から取ると、Cyan の狭い型でこの判定を誤る。

criterion 5 は `SHIFT-COUNT-CONSTANT` の承認済み規則である。`core-type-checking-and-inference` が
定数のゼロ除数に対して定めたコンパイル時診断と同じ形になる。
`checked-integer-arithmetic` の Requirement 6 criterion 2 は「桁あふれをコンパイル時に
拒否しない」と定めているが、その理由は「これまで受理していた入力が拒否へ変わる」ことで
あった。shift は現在すべて構文エラーなので、この理由は本仕様へ引き継がれない。

左右同型の採用により、符号なしの左オペランドでは shift 量も符号なしとなる。
criterion 1 の負値による停止へ実行時に到達するのは、符号付きの左オペランドの場合だけである
（レビュー F7）。

criterion 5 は、既存の型付けで整数定数式として受理できた量に適用する。例えば
`1i8 << 8` は shift 量の値域外診断、`1i8 << 200` は `200` が `i8` に収まらないという
既存のリテラル診断になる。`1i8 << -1` と `1i8 << -129` も同じ区別に従う。
診断の種類を統一するために型付け順序や定数式の範囲を変更しない（レビュー F8）。

### Requirement 3: 左 shift の結果

**Objective:** As a Cyan を書く開発者, I want 型の幅を保ってビット列を左へずらせること, so that 上位ビットを捨てる操作を表現できる

#### Acceptance Criteria

1. When shift 量が Requirement 2 の値域内であるとき, the Cyan Compiler shall 左オペランドの Cyan の型の幅 `W` のビット列をその量だけ左へずらし、上位にはみ出したビットを捨て、下位を 0 で埋める（`SHIFT-LEFT-MODEL`）
2. The Cyan Compiler shall 符号付きの左オペランドを、幅 `W` の 2 の補数ビット列として扱う（`SHIFT-LEFT-MODEL`）
3. The Cyan Compiler shall criterion 1 の結果を、左オペランドが符号なし型なら符号なし整数、符号付き型なら幅 `W` の 2 の補数整数として解釈する（`SHIFT-LEFT-MODEL`）
4. The Cyan Compiler shall 上位ビットの消失、左オペランドの負値、または結果の符号の変化を理由に診断や実行時の停止を行わない（`SHIFT-LEFT-MODEL`）
5. The Cyan Compiler shall 左 shift の結果を上下限へ飽和させない（`SHIFT-LEFT-MODEL`）
6. The Cyan Compiler shall criteria 1-5 の結果と振る舞いを、C 処理系と最適化設定によって変えない

criteria 1-5 は、2026-09-16 に採用した A案（レビューの候補 2、ビットモデル）を定める。
shift 量が値域外の場合は Requirement 2 が先に適用される。上位ビットを捨てることは、
shift 量を幅で剰余にすることを意味しない。

数学的には、左の値を `E1`、量を `E2` として、`R = (E1 × 2^E2) mod 2^W`
（`0 <= R < 2^W`）を求める。符号なしでは `R`、符号付きでは `R < 2^(W-1)` なら `R`、
それ以外なら `R - 2^W` が結果となる。この式は値の定義であり、生成 C の計算手順を指定しない。

| 式 | 結果 | 確認する境界 |
|---|---|---|
| `3u8 << 7` | `128` | 上位ビットを捨てる |
| `1i8 << 7` | `-128` | 正から負へ符号が変わる |
| `1i32 << 31` | `-2147483648` | 符号ビットまで移動する |
| `-3i32 << 30` | `1073741824` | 負から正へ符号が変わる |
| `-7i8 << 7` | `-128` | 符号が変わらなくても上位ビットを捨てる |
| `-1i8 << 2` | `-4` | 負値を受理する |
| `-128i8 << 0` | `-128` | 量が 0 なら値を保つ |

`E1 × 2^E2` が型に収まる場合、このビットモデルでも同じ値になる。収まらない場合の
折り返しは左 shift の規則であり、`*` などの既存の桁あふれ検査には適用しない。

### Requirement 4: 右 shift の結果

**Objective:** As a Cyan を書く開発者, I want 負の値を右 shift したときの結果が決まっていること, so that 処理系ごとに違う値を読まずに済む

#### Acceptance Criteria

1. When 左オペランドの値を `E1`、右オペランドの値を `E2` とするとき, the Cyan Compiler shall `E1 / 2^E2` を負の無限大方向へ丸めた値を結果とする（`SHIFT-RIGHT-NEGATIVE`）
2. The Cyan Compiler shall criterion 1 の規則を、左オペランドの値が負である場合にも適用する（`SHIFT-RIGHT-NEGATIVE`）
3. The Cyan Compiler shall 右 shift の結果を、C 処理系と最適化設定によって変えない
4. The Cyan Compiler shall 右 shift で停止させない。ただし Requirement 2 が定める shift 量の検査による停止は除く
5. The Cyan Compiler shall 負の値の右 shift の結果を、符号ビットを 0 で埋めた値として返すことをしない（`SHIFT-RIGHT-NEGATIVE`）

criterion 1 が「整数部」ではなく「負の無限大方向への丸め」と書かれているのは、両者が負の
値で一致しないためである。`-1i32 >> 1` は負の無限大方向へ丸めると `-1`、0 方向へ切り捨てると
`0` になる。criterion 1 の承認済みの結果は `-1` である。

この選択は Cyan の `/` と意図的に食い違う。`-1i32 / 2` は 0 方向へ切り捨てて `0` になる
（C11 6.5.5p6）一方、criterion 1 では `-1i32 >> 1` が `-1` になる。`x >> 1` を `x / 2` の
高速版と考える読み手にとっては驚く挙動なので、承認の対象として `requirements-review.md` の
`SHIFT-RIGHT-NEGATIVE` に明記した。

criterion 5 は対立案（論理右 shift）を除外する形で書いてある。論理右 shift では
`-1i32 >> 1` が `2147483647` になり、値の大きさが符号だけで不連続に変わる。

criterion 3 が必要なのは、C が符号付き負値の右 shift を処理系定義としているためである
（C11 6.5.7p5）。gcc と clang は算術右 shift を選ぶが、それは処理系の選択であって規格の
保証ではない。

### Requirement 5: 停止の観測可能な意味

**Objective:** As a Cyan で書いたプログラムを動かす人, I want shift の検査が失敗したときの振る舞いが環境によらず決まっていること, so that 失敗を見落とさずに済む

#### Acceptance Criteria

1. When shift の検査が失敗するとき, the Cyan Compiler shall 両オペランドを評価した後、shift を行う前に失敗させ、その実行経路で後続の Cyan の文を実行させない
2. When shift の検査が失敗するとき, the Cyan Compiler shall その shift を含む関数から呼び出し元へ復帰させない
3. While hosted 環境で実行するとき, when shift の検査が失敗するとき, the Cyan Compiler shall プログラムを起動した環境が正常終了と区別できる終了状態を観測できるようにする
4. The Cyan Compiler shall shift の検査による停止を、`checked-integer-arithmetic` が定めた停止と同じ観測可能な意味にする（`SHIFT-TRAP-SHARING`）
5. The Cyan Compiler shall 検査に失敗した shift の結果を、後続の計算へ渡さない
6. The Cyan Compiler shall 検査の有無と結果を、C 処理系と最適化設定によって変えない
7. The Cyan Compiler shall Requirement 2 の shift 量の検査を、ビルド profile によらず常に行う

criterion 4 は新しい停止機構を作らないことを意味する。`checked-integer-arithmetic` の
Requirement 4 criterion 7 が「停止をプログラム中のどの定義でも置き換えられない」ことを
既に定めており、本仕様はその入口を共有する。停止の意味を 2 種類持つと、利用者が
「どちらの検査で止まったか」で挙動の違いを想定してしまう。

criterion 7 の対象は Requirement 2 の shift 量の検査だけである。Requirement 3 のビットモデルは
上位ビットの消失を停止させないので、左 shift の結果に対する検査は存在しない。profile によらない
ことは、steering `tech.md` の Build Profile「将来 profile を追加しても bare な整数演算の結果を
変えてはならない」に従う。

### Requirement 6: オペランドの評価回数と評価順序

**Objective:** As a Cyan を書く開発者, I want 検査が入っても式の評価が変わらないこと, so that 副作用のある式を安心して shift のオペランドに書ける

#### Acceptance Criteria

1. When shift を評価するとき, the Cyan Compiler shall 左オペランドを先に評価する
2. When 左オペランドの評価が正常に完了したとき, the Cyan Compiler shall 続けて右オペランドを評価する
3. If オペランドの評価中に検査が失敗したとき, then the Cyan Compiler shall 残りのオペランドを評価せず、外側の演算の検査も行わない
4. When shift そのものの検査へ到達したとき, the Cyan Compiler shall そのオペランドがそれぞれちょうど 1 回だけ評価済みであるようにする
5. The Cyan Compiler shall criteria 1-4 を、shift が他の演算と入れ子になっている場合にも各段について守る
6. The Cyan Compiler shall 評価の回数と順序を、C 処理系と最適化設定によって変えない

評価の順序と回数そのものは、steering `tech.md` の Evaluation Order（`EO-POLICY`）が
言語全体の規則として定めている。本 Requirement の criteria はその規則を shift へ適用した
受入基準であり、shift 独自の順序規則ではない。C は shift 演算子の部分式の評価順序を
順序付けないため、検査を挟む lowering でもこの規則が崩れないことを shift ごとに確かめる
必要がある。shift では右オペランドを 2 回（負の検査と幅の検査）参照する形が素朴に
書けてしまうため、criterion 4 が特に効く。

### Requirement 7: 既存の受理と実行結果の維持

**Objective:** As a Cyan コンパイラを利用する開発者, I want 本仕様の追加が既存の結果を変えないこと, so that 対象外のソースを同じ結果でコンパイルできる

#### Acceptance Criteria

1. When リポジトリに含まれる既存の E2E テスト入力の Cyan ソースをコンパイルするとき, the Cyan Compiler shall それらすべてを診断なしに受理し、同じ終了コードで実行できる C コードを生成する
2. The Cyan Compiler shall shift を含まないプログラムの生成 C を、本仕様の追加によって変えない
3. The Cyan Compiler shall `core-type-checking-and-inference` が定めた型検査の受理と拒否を、shift を含まない式について変えない
4. The Cyan Compiler shall `checked-integer-arithmetic` が定めた `+`、`-`、`*`、単項 `-`、`/`、`%` の検査と停止を変えない

criterion 2 は `checked-integer-arithmetic` の Requirement 6 criterion 1 と違って、生成 C の
文字単位の一致を求めている。同仕様は `+` や `*` を含むほぼすべての fixture を書き換えたが、
shift は現在どの fixture にも現れないため、既存 snapshot が変わる理由が無い。変わった場合は
本仕様が意図しない経路へ触れた徴候である。ただし shift 用のヘルパを prelude へ無条件に
出力する実装を選んだ場合はこの criterion を満たせない。その場合は設計で
「shift を含むプログラムだけがヘルパを持つ」ことを示す必要がある。
`checked-integer-arithmetic` が未使用 trap entry を抑止した判断と同じ形である。
